//! TinyTalk: press a shortcut, speak, and the text is typed where your cursor is.
pub mod audio;
mod dictation;
mod mac;
pub mod packs;
pub mod speech;
mod typer;

use dictation::Control;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
    },
    time::{Duration, Instant},
};
use tauri::{
    AppHandle, Emitter, Manager, State, WindowEvent,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

/// The language setting that lets the app work out what is spoken.
const AUTO: &str = "auto";

const SHORTCUTS: [(&str, &str); 4] = [
    ("Ctrl+Alt+Space", "⌃ ⌥ Space"),
    ("Alt+Space", "⌥ Space"),
    ("Ctrl+Shift+Space", "⌃ ⇧ Space"),
    ("F5", "F5"),
];

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct Settings {
    /// A language code, or [`AUTO`].
    language: String,
    /// What Auto chooses between.
    spoken: Vec<String>,
    shortcut: String,
    welcomed: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { language: "en".into(), spoken: vec!["en".into()], shortcut: SHORTCUTS[0].0.into(), welcomed: false }
    }
}

struct App {
    store: packs::Store,
    settings_file: PathBuf,
    settings: Mutex<Settings>,
    models: Mutex<Vec<(String, Arc<tinyasr::Models>)>>,
    detector: Mutex<Option<Arc<speech::Detector>>>,
    active: Mutex<Option<Sender<Control>>>,
    /// Listening is over and the text is on its way.
    finishing: AtomicBool,
    /// Start again as soon as the current dictation is done.
    restart: AtomicBool,
    downloads: Mutex<HashMap<String, Arc<AtomicBool>>>,
    last_text: Mutex<String>,
    /// What Auto heard last.
    last_language: Mutex<Option<String>>,
    shortcut_error: Mutex<Option<String>>,
    /// The apps we asked permission for since we started (None: for all at once, before macOS 27.3).
    asked: Mutex<HashSet<Option<String>>>,
    /// The app the window explains the permission for.
    wanted: Mutex<Option<String>>,
}

impl App {
    fn save(&self) -> Result<(), String> {
        let text = serde_json::to_string_pretty(&*self.settings.lock()).map_err(|e| e.to_string())?;
        let tmp = self.settings_file.with_extension("tmp");
        std::fs::write(&tmp, text)
            .and_then(|()| std::fs::rename(&tmp, &self.settings_file))
            .map_err(|e| format!("Couldn't save settings: {e}"))
    }
}

// ---- commands for the window ----

#[tauri::command]
fn get_state(app: AppHandle, state: State<App>) -> Value {
    let s = state.settings.lock().clone();
    let downloading = state.downloads.lock();
    let packs: Vec<Value> = packs::all()
        .iter()
        .map(|p| {
            json!({
                "id": p.id, "size": p.size, "languages": p.languages,
                "installed": state.store.installed(&p.id),
                "bundled": p.id == packs::BUNDLED,
                "downloading": downloading.contains_key(&p.id),
            })
        })
        .collect();
    json!({
        "language": s.language,
        "spoken": s.spoken,
        "shortcut": s.shortcut,
        "shortcutError": *state.shortcut_error.lock(),
        "shortcuts": SHORTCUTS.map(|(id, label)| json!({ "id": id, "label": label })),
        "packs": packs,
        "microphone": mac::microphone(),
        // Where macOS asks for each app, there is nothing to set up beforehand.
        "typing": mac::asks_per_app() || mac::trusted(None, false),
        "wanted": *state.wanted.lock(),
        "preferred": mac::preferred_languages(),
        "autostart": app.autolaunch().is_enabled().unwrap_or(false),
    })
}

#[tauri::command]
fn set_language(app: AppHandle, state: State<App>, code: String) -> Result<(), String> {
    if code != AUTO {
        let (pack, _) = packs::for_language(&code).ok_or("Unknown language.")?;
        if !state.store.installed(&pack.id) {
            return Err("Download this language first.".into());
        }
    }
    state.settings.lock().language = code;
    state.save()?;
    preload(&app);
    refresh_tray(&app);
    Ok(())
}

#[tauri::command]
fn set_spoken(app: AppHandle, state: State<App>, code: String, on: bool) -> Result<(), String> {
    packs::for_language(&code).ok_or("Unknown language.")?;
    {
        let mut s = state.settings.lock();
        s.spoken.retain(|l| *l != code);
        if on {
            s.spoken.push(code);
        }
        if s.spoken.is_empty() {
            s.spoken.push("en".into());
        }
    }
    state.save()?;
    preload(&app);
    Ok(())
}

#[tauri::command]
fn set_shortcut(app: AppHandle, state: State<App>, id: String) -> Result<(), String> {
    if !SHORTCUTS.iter().any(|(s, _)| *s == id) {
        return Err("Unknown shortcut.".into());
    }
    let old = std::mem::replace(&mut state.settings.lock().shortcut, id);
    let _ = app.global_shortcut().unregister(old.as_str());
    if let Err(e) = register_shortcut(&app) {
        state.settings.lock().shortcut = old;
        let _ = register_shortcut(&app);
        return Err(e);
    }
    state.save()?;
    refresh_tray(&app);
    Ok(())
}

#[tauri::command]
fn set_autostart(app: AppHandle, on: bool) -> Result<(), String> {
    let a = app.autolaunch();
    if on { a.enable() } else { a.disable() }.map_err(|e| format!("Couldn't change login setting: {e}"))
}

#[tauri::command]
fn download(app: AppHandle, state: State<App>, code: String) -> Result<(), String> {
    let id = packs::for_language(&code).map(|(p, _)| p.id.clone()).ok_or("Unknown language.")?;
    if state.store.installed(&id) {
        return Ok(());
    }
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut d = state.downloads.lock();
        if d.contains_key(&id) {
            return Ok(());
        }
        d.insert(id.clone(), cancel.clone());
    }
    let store = state.store.clone();
    std::thread::spawn(move || {
        let result = store.download(&id, &cancel, |p| {
            let _ = app.emit_to("main", "download", json!({ "id": id, "progress": p }));
        });
        {
            // Cancelled ones are already off the list, perhaps with a new attempt in their place.
            let state = app.state::<App>();
            let mut d = state.downloads.lock();
            if !d.get(&id).is_some_and(|c| Arc::ptr_eq(c, &cancel)) {
                return;
            }
            d.remove(&id);
        }
        if result.is_ok() {
            // The one they asked for is one they speak; the others just share its download.
            let state = app.state::<App>();
            {
                let mut s = state.settings.lock();
                if !s.spoken.contains(&code) {
                    s.spoken.push(code);
                }
            }
            let _ = state.save();
        }
        let error = result.err().filter(|e| e != "cancelled");
        let _ = app.emit_to("main", "download", json!({ "id": id, "done": true, "error": error }));
    });
    Ok(())
}

#[tauri::command]
fn cancel_download(app: AppHandle, state: State<App>, id: String) {
    let removed = state.downloads.lock().remove(&id);
    if let Some(c) = removed {
        c.store(true, Ordering::Relaxed);
        let _ = app.emit_to("main", "download", json!({ "id": id, "done": true }));
    }
}

#[tauri::command]
fn remove_pack(app: AppHandle, state: State<App>, id: String) -> Result<(), String> {
    state.store.remove(&id)?;
    let in_pack = |code: &str| packs::for_language(code).is_some_and(|(p, _)| p.id == id);
    {
        let mut s = state.settings.lock();
        if in_pack(&s.language) {
            s.language = "en".into();
        }
        s.spoken.retain(|l| !in_pack(l));
        if s.spoken.is_empty() {
            s.spoken.push("en".into());
        }
    }
    state.models.lock().retain(|(p, _)| *p != id);
    state.save()?;
    preload(&app);
    refresh_tray(&app);
    Ok(())
}

#[tauri::command(async)]
fn allow_microphone() {
    if mac::microphone() == "unknown" {
        mac::ask_microphone();
    } else {
        open_settings("Privacy_Microphone");
    }
}

#[tauri::command]
fn allow_typing() {
    if mac::asks_per_app() || !mac::trusted(None, true) {
        open_settings("Privacy_Accessibility");
    }
}

#[tauri::command]
fn dismiss_wanted(state: State<App>) {
    *state.wanted.lock() = None;
}

/// Notes what happened in ~/Library/Logs/TinyTalk.log, to find out why typing fails somewhere. Never what was said.
fn log(line: &str) {
    use std::io::Write;
    static FILE: std::sync::LazyLock<Option<Mutex<std::fs::File>>> = std::sync::LazyLock::new(|| {
        let path = PathBuf::from(std::env::var_os("HOME")?).join("Library/Logs/TinyTalk.log");
        std::fs::File::create(path).ok().map(Mutex::new)
    });
    if let Some(f) = &*FILE {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = writeln!(f.lock(), "{secs} {line}");
    }
}

/// Has macOS ask whether we may type into this app, and says when the answer is yes.
fn ask_to_type(app: &AppHandle, front: mac::Front) {
    let app = app.clone();
    std::thread::spawn(move || {
        // macOS 27.3 shows no question, but this puts us in the list of apps that can be added.
        front.allowed(true);
        if mac::asks_per_app() {
            *app.state::<App>().wanted.lock() = Some(front.name.clone());
            show_main(&app);
        } else {
            open_settings("Privacy_Accessibility");
        }
        let asked = Instant::now();
        while asked.elapsed() < Duration::from_secs(600) {
            std::thread::sleep(Duration::from_millis(700));
            if front.allowed(false) {
                *app.state::<App>().wanted.lock() = None;
                dictation::tell(&app, "note", &format!("Ready to type in {}. Hold your keys and talk.", front.name), 3500);
                return;
            }
        }
    });
}

fn open_settings(pane: &str) {
    let url = format!("x-apple.systempreferences:com.apple.preference.security?{pane}");
    let _ = std::process::Command::new("/usr/bin/open").arg(url).spawn();
}

// ---- shortcut, tray, windows ----

fn register_shortcut(app: &AppHandle) -> Result<(), String> {
    let key = app.state::<App>().settings.lock().shortcut.clone();
    // Tap to start and tap to stop, or hold while speaking.
    let pressed: Mutex<Option<Instant>> = Mutex::new(None);
    let result = app
        .global_shortcut()
        .on_shortcut(key.as_str(), move |app, _, event| match event.state {
            ShortcutState::Pressed => {
                let state = app.state::<App>();
                if state.finishing.load(Ordering::Relaxed) {
                    state.restart.store(true, Ordering::Relaxed);
                    *pressed.lock() = Some(Instant::now());
                } else if dictation::is_active(app) {
                    dictation::send(app, Control::Stop);
                } else {
                    *pressed.lock() = Some(Instant::now());
                    dictation::start(app);
                }
            }
            ShortcutState::Released => {
                let held = pressed.lock().take().is_some_and(|t| t.elapsed() > Duration::from_millis(400));
                // Released before the waiting dictation could start: there is nothing left to record.
                if held && !app.state::<App>().restart.swap(false, Ordering::Relaxed) {
                    dictation::send(app, Control::Stop);
                }
            }
        })
        .map_err(|e| format!("That shortcut is used by another app. ({e})"));
    *app.state::<App>().shortcut_error.lock() = result.as_ref().err().cloned();
    result
}

/// Escape cancels, but is only captured while listening.
fn set_escape(app: &AppHandle, on: bool) {
    let g = app.global_shortcut();
    let _ = if on {
        g.on_shortcut("Escape", |app, _, e| {
            if e.state == ShortcutState::Pressed {
                app.state::<App>().restart.store(false, Ordering::Relaxed);
                dictation::send(app, Control::Cancel);
            }
        })
    } else {
        g.unregister("Escape")
    };
}

/// Loads the chosen language in the background so the first dictation starts instantly.
fn preload(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let candidates = dictation::candidates(&app);
        let mut result = Ok(());
        if candidates.len() > 1 {
            result = dictation::detector(&app).map(|_| ());
        }
        // Two languages fit in memory; the first one ends up most recent.
        for lang in candidates.iter().take(2).rev() {
            result = result.and(dictation::models(&app, lang).map(|_| ()));
        }
        if let Err(e) = result {
            eprintln!("preload: {e}");
        }
    });
}

fn tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let state = app.state::<App>();
    let s = state.settings.lock().clone();
    let key = SHORTCUTS.iter().find(|(id, _)| *id == s.shortcut).map_or("", |(_, l)| l);
    let lang = packs::for_language(&s.language).map_or("Auto", |(_, l)| &l.name);
    let toggle = if dictation::is_active(app) { "Stop Dictation".into() } else { format!("Start Dictation ({key})") };
    let has_text = !state.last_text.lock().is_empty();
    Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "toggle", toggle, true, None::<&str>)?,
            &MenuItem::with_id(app, "copy", "Copy Last Dictation", has_text, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "lang", format!("Language: {lang}"), true, None::<&str>)?,
            &MenuItem::with_id(app, "open", "Settings…", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "quit", "Quit TinyTalk", true, None::<&str>)?,
        ],
    )
}

fn refresh_tray(app: &AppHandle) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let (Some(tray), Ok(menu)) = (a.tray_by_id("main"), tray_menu(&a)) {
            let _ = tray.set_menu(Some(menu));
        }
    });
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let data = app.path().app_data_dir()?;
    std::fs::create_dir_all(&data)?;
    let settings_file = data.join("settings.json");
    let mut settings: Settings =
        std::fs::read_to_string(&settings_file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let store = packs::Store { bundled: app.path().resource_dir()?, models: data.join("languages") };
    store.clean();
    if settings.language != AUTO && !packs::for_language(&settings.language).is_some_and(|(p, _)| store.installed(&p.id)) {
        settings.language = "en".into();
    }
    // Downloaded before Auto existed: assume the pack's first language.
    for p in packs::all().iter().filter(|p| store.installed(&p.id)) {
        if !p.languages.iter().any(|l| settings.spoken.contains(&l.code)) {
            settings.spoken.push(p.languages[0].code.clone());
        }
    }
    let first_run = !std::mem::replace(&mut settings.welcomed, true);
    app.manage(App {
        store,
        settings_file,
        settings: Mutex::new(settings),
        models: Mutex::default(),
        detector: Mutex::default(),
        active: Mutex::default(),
        finishing: AtomicBool::default(),
        restart: AtomicBool::default(),
        downloads: Mutex::default(),
        last_text: Mutex::default(),
        last_language: Mutex::default(),
        shortcut_error: Mutex::default(),
        asked: Mutex::default(),
        wanted: Mutex::default(),
    });
    let _ = app.state::<App>().save();

    let handle = app.handle().clone();
    TrayIconBuilder::with_id("main")
        .icon_templated(tauri::include_image!("icons/tray.png"))
        .tooltip("TinyTalk")
        .menu(&tray_menu(&handle)?)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "toggle" if dictation::is_active(app) => dictation::send(app, Control::Stop),
            "toggle" => dictation::start(app),
            "copy" => {
                let text = app.state::<App>().last_text.lock().clone();
                let _ = dictation::copy(&text);
            }
            "lang" | "open" => show_main(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    if let Some(w) = app.get_webview_window("overlay") {
        let _ = w.set_ignore_cursor_events(true);
        mac::float(&w);
    }
    let shortcut_ok = register_shortcut(&handle).is_ok();
    preload(&handle);
    #[cfg(feature = "selftest")]
    {
        let h = handle.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(2));
            dictation::tell(&h, "note", "Self-test", 4000);
        });
    }
    if !cfg!(feature = "selftest") && (first_run || !shortcut_ok || mac::microphone() != "granted" || !(mac::asks_per_app() || mac::trusted(None, false))) {
        show_main(&handle);
    }
    Ok(())
}

pub fn run() {
    let mut app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show_main(app)))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, None))
        .invoke_handler(tauri::generate_handler![
            get_state,
            set_language,
            set_spoken,
            set_shortcut,
            set_autostart,
            download,
            cancel_download,
            remove_pack,
            allow_microphone,
            allow_typing,
            dismiss_wanted
        ])
        .setup(setup)
        .on_window_event(|w, e| {
            // Closing the window keeps the app in the menu bar.
            if let WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                let _ = w.hide();
            }
        })
        .build(tauri::generate_context!())
        .expect("TinyTalk failed to start");
    // Before it runs: windows of an app that turns into a menu bar app later never show above apps in full screen.
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    app.run(|app, e| {
        if let tauri::RunEvent::Reopen { .. } = e {
            show_main(app);
        }
    });
}
