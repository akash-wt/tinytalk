//! One dictation from shortcut press to typed text.
use crate::{
    App, audio, mac, packs, speech,
    typer::{self, Mac, Typer},
};
use parking_lot::Mutex;
use serde_json::json;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, LogicalPosition, Manager};
use tinyasr::Models;

const MAX_LENGTH: Duration = Duration::from_secs(10 * 60);

pub enum Control {
    Stop,
    Cancel,
}

pub fn is_active(app: &AppHandle) -> bool {
    app.state::<App>().active.lock().is_some()
}

pub fn send(app: &AppHandle, c: Control) {
    if let Some(tx) = &*app.state::<App>().active.lock() {
        let _ = tx.send(c);
    }
}

/// Counts dictations, so a message from an old one never hides the panel of a newer one.
static LATEST: AtomicU64 = AtomicU64::new(0);

/// Starts listening on its own thread. Does nothing if already active.
pub fn start(app: &AppHandle) {
    let (tx, rx): (Sender<Control>, _) = channel();
    {
        let state = app.state::<App>();
        let mut active = state.active.lock();
        if active.is_some() {
            return;
        }
        *active = Some(tx);
    }
    let number = LATEST.fetch_add(1, Ordering::Relaxed) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        /// Marks the dictation as over however the thread ends.
        struct Done(AppHandle);
        impl Drop for Done {
            fn drop(&mut self) {
                let state = self.0.state::<App>();
                crate::set_escape(&self.0, false);
                state.finishing.store(false, Ordering::Relaxed);
                *state.active.lock() = None;
                crate::refresh_tray(&self.0);
            }
        }
        let (message, hold) = {
            let _done = Done(app.clone());
            crate::set_escape(&app, true);
            crate::refresh_tray(&app);
            match run(&app, rx) {
                Ok(None) => (None, 0),
                Ok(Some(note)) => (Some(("note", note)), 2200),
                Err(e) => (Some(("error", e)), 5000),
            }
        };
        // The shortcut was pressed while this one was finishing.
        if app.state::<App>().restart.swap(false, Ordering::Relaxed) {
            return start(&app);
        }
        match message {
            Some((state, text)) => tell_as(&app, number, state, &text, hold),
            None => {
                let _ = app.emit("dictation", json!({ "state": "idle" }));
                hide(&app, number);
            }
        }
    });
}

/// Shows a message where the meter is, unless a dictation is running.
pub fn tell(app: &AppHandle, state: &str, text: &str, hold: u64) {
    if !is_active(app) {
        tell_as(app, LATEST.fetch_add(1, Ordering::Relaxed) + 1, state, text, hold);
    }
}

fn tell_as(app: &AppHandle, number: u64, state: &str, text: &str, hold: u64) {
    show(app);
    let _ = app.emit("dictation", json!({ "state": state, "text": text }));
    std::thread::sleep(Duration::from_millis(hold));
    if LATEST.load(Ordering::Relaxed) == number {
        let _ = app.emit("dictation", json!({ "state": "idle" }));
        hide(app, number);
    }
}

fn hide(app: &AppHandle, number: u64) {
    std::thread::sleep(Duration::from_millis(220)); // it shrinks away
    if LATEST.load(Ordering::Relaxed) == number {
        if let Some(w) = app.get_webview_window("overlay") {
            let _ = w.hide();
        }
    }
}

/// The languages the next dictation can be in: the chosen one, or in Auto the ones the user speaks.
pub fn candidates(app: &AppHandle) -> Vec<String> {
    let state = app.state::<App>();
    let s = state.settings.lock().clone();
    if s.language != crate::AUTO {
        return vec![s.language];
    }
    let mut c = s.spoken;
    c.retain(|l| packs::for_language(l).is_some_and(|(p, _)| state.store.installed(&p.id)));
    if c.is_empty() { vec!["en".into()] } else { c }
}

/// Loads a language, or reuses it if it is still in memory. The last two stay, so Auto can switch at once.
pub fn models(app: &AppHandle, lang: &str) -> Result<Arc<Models>, String> {
    let state = app.state::<App>();
    let (pack, _) = packs::for_language(lang).ok_or("Choose a language first.")?;
    let mut loaded = state.models.lock();
    if let Some(i) = loaded.iter().position(|(id, _)| *id == pack.id) {
        let hit = loaded.remove(i);
        let m = hit.1.clone();
        loaded.insert(0, hit);
        return Ok(m);
    }
    loaded.truncate(if state.settings.lock().language == crate::AUTO { 1 } else { 0 });
    let m = Arc::new(speech::load(&state.store.path(&pack.id), &state.store.vad())?);
    loaded.insert(0, (pack.id.clone(), m.clone()));
    Ok(m)
}

pub fn detector(app: &AppHandle) -> Result<Arc<speech::Detector>, String> {
    let state = app.state::<App>();
    let mut slot = state.detector.lock();
    if slot.is_none() {
        *slot = Some(Arc::new(speech::Detector::load(&state.store.detector(), &state.store.vad())?));
    }
    Ok(slot.clone().expect("just set"))
}

/// Ok(None): text was typed or the user cancelled. Ok(Some): something worth telling.
fn run(app: &AppHandle, control: Receiver<Control>) -> Result<Option<String>, String> {
    match mac::microphone() {
        "granted" => {}
        "unknown" if mac::ask_microphone() => return Ok(Some("Microphone is ready. Try again.".into())),
        _ => return Err("Allow the microphone in System Settings.".into()),
    }
    // Ask once, before anything is said. Whoever doesn't want it gets the text on the clipboard from then on.
    let front = mac::Front::now();
    if let Some(f) = &front {
        crate::log(&format!("start: {}", mac::describe(f)));
    }
    if let Some(f) = front.as_ref().filter(|f| !f.is_us() && !f.allowed(false)) {
        let key = if mac::asks_per_app() { f.id.clone() } else { None };
        if app.state::<App>().asked.lock().insert(key) {
            crate::ask_to_type(app, f.clone());
            return Err(format!("TinyTalk needs your OK to type in {}.", f.name));
        }
    }
    // The microphone opens before the model loads, so the first words are never lost.
    let (tx, rx) = channel();
    let emit = |state: &str, text: &str, level: f32| {
        let _ = app.emit("dictation", json!({ "state": state, "text": text, "level": level }));
    };
    emit("starting", "", 0.0);
    show(app); // before the microphone, which can take a moment to open
    let mut microphone = Some(audio::open(tx.clone())?);
    emit("listening", "", 0.0);

    let mut resampler = audio::Resampler::new(microphone.as_ref().map_or(48_000, |m| m.rate));
    let (mut samples, mut peak, mut unplugged) = (Vec::<f32>::new(), 0f32, false);
    // Without the permission to type, the text is collected and copied at the end.
    let typer = front.is_some_and(|f| f.is_us() || f.allowed(false)).then(|| Mutex::new(Typer::new(Mac(app.clone()))));
    let cancelled = AtomicBool::new(false);
    let candidates = candidates(app);
    let detector = if candidates.len() > 1 { Some(detector(app)?) } else { None };
    // Recognition runs beside the capture loop, so the meter stays smooth however long a sentence takes to decode.
    let heard = std::thread::scope(|scope| {
        let (pcm_tx, pcm_rx) = channel::<Vec<f32>>();
        let recognizer = scope.spawn(|| -> Result<Option<(String, Vec<tinyasr::Word>)>, String> {
            let pcm_rx = pcm_rx;
            // Auto: hold the audio back until the language is clear.
            let (mut held, mut tried) = (Vec::<f32>::new(), 0);
            let mut lang = detector.is_none().then(|| candidates[0].clone());
            while lang.is_none() {
                let Ok(block) = pcm_rx.recv() else { return Ok(None) };
                held.extend(block);
                pcm_rx.try_iter().for_each(|b| held.extend(b));
                // Look again after every quarter of a second.
                if held.len() - tried >= 4000 {
                    tried = held.len();
                    lang = detector.as_ref().and_then(|d| d.detect_early(&held, &candidates));
                }
            }
            let lang = lang.expect("set above");
            let models = models(app, &lang)?;
            let mut live = speech::Live::new(&models, &lang)?;
            // Where corrections won't work, wait for finished sentences.
            let only_final = !typer::one_key_per_character(&lang) && mac::before_cursor(1).is_none();
            let mut push = |block: &[f32]| {
                match (live.push(block, only_final), &typer) {
                    (Some(text), Some(typer)) if !cancelled.load(Ordering::Relaxed) => typer.lock().set(&text).map(|_| ()),
                    _ => Ok(()),
                }
            };
            push(&held)?;
            while let Ok(mut block) = pcm_rx.recv() {
                pcm_rx.try_iter().for_each(|b| block.extend(b));
                if cancelled.load(Ordering::Relaxed) {
                    break;
                }
                push(&block)?;
            }
            Ok(Some((lang, live.finish())))
        });
        let (started, mut stop_at) = (Instant::now(), None::<Instant>);
        loop {
            let mut block = rx.recv_timeout(Duration::from_millis(33)).unwrap_or_default();
            rx.try_iter().for_each(|b| block.extend(b));
            let level = block.iter().fold(0f32, |a, v| a.max(v.abs()));
            peak = peak.max(level);
            let new = resampler.push(&block);
            samples.extend_from_slice(&new);
            if pcm_tx.send(new).is_err() {
                break; // recognition failed; its error is reported below
            }
            match control.try_recv() {
                // Keep listening a moment: people let go of the key on their last syllable.
                Ok(Control::Stop) => stop_at = stop_at.or(Some(Instant::now() + Duration::from_millis(200))),
                Ok(Control::Cancel) => {
                    cancelled.store(true, Ordering::Relaxed);
                    break;
                }
                Err(_) => {}
            }
            if started.elapsed() > MAX_LENGTH || stop_at.is_some_and(|t| Instant::now() >= t) {
                break;
            }
            // A headset connecting or disconnecting ends the stream: carry on with whatever microphone there is now.
            if microphone.as_ref().is_some_and(|m| m.lost()) {
                microphone = None;
                for _ in 0..5 {
                    std::thread::sleep(Duration::from_millis(150));
                    if let Ok(m) = audio::open(tx.clone()) {
                        resampler = audio::Resampler::new(m.rate);
                        microphone = Some(m);
                        break;
                    }
                }
                if microphone.is_none() {
                    unplugged = true;
                    break;
                }
            }
            emit("listening", "", level);
        }
        microphone = None;
        app.state::<App>().finishing.store(true, Ordering::Relaxed);
        drop(pcm_tx);
        if !cancelled.load(Ordering::Relaxed) {
            emit("working", "", 0.0);
        }
        recognizer.join()
    });
    drop(microphone);
    let undo = || typer.as_ref().map_or(Ok(()), |t| t.lock().undo()).map(|()| None);
    if cancelled.load(Ordering::Relaxed) {
        return undo();
    }
    let live = match heard {
        Ok(result) => result?,
        Err(_) => None, // it crashed; the recording is still good
    };

    if peak < 1e-4 {
        return Err("The microphone is silent. Check your input device.".into());
    }
    // With the whole recording the detector is surer than it was after the first words.
    let lang = match &detector {
        Some(d) => {
            let state = app.state::<App>();
            let mut last = state.last_language.lock();
            match d.decide(&samples, &candidates, last.as_ref()) {
                Some(lang) => last.insert(lang).clone(),
                None => return Ok(Some("Didn't catch any speech.".into())),
            }
        }
        None => candidates[0].clone(),
    };
    let words = match live {
        Some((heard_as, words)) if heard_as == lang => words,
        _ => speech::transcribe(&*models(app, &lang)?, &lang, &samples)?,
    };
    let text = speech::text(&words);
    if control.try_iter().any(|c| matches!(c, Control::Cancel)) {
        return undo();
    }
    if text.is_empty() {
        return Ok(Some("Didn't catch any speech.".into()));
    }
    *app.state::<App>().last_text.lock() = text.clone();
    let typed = match &typer {
        Some(t) => t.lock().set(&text)?,
        None => false,
    };
    crate::log(&format!("end: {}", if typed { "typed" } else { "copied" }));
    if typed {
        Ok(unplugged.then(|| "The microphone was disconnected.".into()))
    } else {
        copy(&text)?;
        Ok(Some("TinyTalk can't type here. Copied: press ⌘V.".into()))
    }
}

pub fn copy(text: &str) -> Result<(), String> {
    arboard::Clipboard::new().and_then(|mut c| c.set_text(text)).map_err(|e| format!("Couldn't copy the text: {e}"))
}

/// Shows the small floating meter at the bottom of the screen the pointer is on.
fn show(app: &AppHandle) {
    let Some(w) = app.get_webview_window("overlay") else { return };
    let monitor = app
        .cursor_position()
        .ok()
        .and_then(|p| {
            // The pointer comes multiplied by the main display's scale; the lookup expects plain points.
            let k = w.primary_monitor().ok().flatten().map_or(1.0, |m| m.scale_factor());
            app.monitor_from_point(p.x / k, p.y / k).ok().flatten()
        })
        .or_else(|| w.primary_monitor().ok().flatten());
    if let Some(m) = monitor {
        let k = m.scale_factor();
        let (pos, size) = (m.position().to_logical::<f64>(k), m.size().to_logical::<f64>(k));
        let _ = w.set_position(LogicalPosition::new(pos.x + (size.width - 520.0) / 2.0, pos.y + size.height - 180.0));
    }
    let _ = w.show();
}
