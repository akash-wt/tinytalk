//! macOS permissions and typing into the frontmost app.
use block2::RcBlock;
use core_foundation::{
    base::{CFRange, CFType, CFTypeRef, TCFType},
    boolean::CFBoolean,
    dictionary::CFDictionary,
    string::{CFString, CFStringRef},
};
use core_graphics::{
    event::{CGEvent, CGEventFlags, CGEventTapLocation},
    event_source::{CGEventSource, CGEventSourceStateID},
};
use objc2::runtime::Bool;
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
use std::{ffi::c_void, sync::mpsc::channel, time::Duration};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> u8;
    fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
    fn AXUIElementSetMessagingTimeout(element: CFTypeRef, seconds: f32) -> i32;
    fn AXUIElementCopyAttributeValue(element: CFTypeRef, name: CFStringRef, value: *mut CFTypeRef) -> i32;
    fn AXUIElementSetAttributeValue(element: CFTypeRef, name: CFStringRef, value: CFTypeRef) -> i32;
    fn AXUIElementCopyParameterizedAttributeValue(element: CFTypeRef, name: CFStringRef, parameter: CFTypeRef, value: *mut CFTypeRef) -> i32;
    fn AXValueCreate(kind: u32, value: *const c_void) -> CFTypeRef;
    fn AXValueGetValue(value: CFTypeRef, kind: u32, out: *mut c_void) -> u8;
    fn CGPreflightPostEventAccess() -> bool;
    fn CGEventSourceCounterForEventType(state: i32, event: u32) -> u32;
}

const RANGE: u32 = 4; // kAXValueTypeCFRange

/// The text field (or whatever else) in this app that has the keyboard. None if the app doesn't tell.
pub fn focused(pid: i32) -> Option<CFType> {
    unsafe {
        let app = CFType::wrap_under_create_rule(AXUIElementCreateApplication(pid));
        // A hanging app must not hang us.
        AXUIElementSetMessagingTimeout(app.as_CFTypeRef(), 0.15);
        attribute(&app, "AXFocusedUIElement")
    }
}

fn attribute(element: &CFType, name: &str) -> Option<CFType> {
    let mut out: CFTypeRef = std::ptr::null();
    unsafe {
        let status = AXUIElementCopyAttributeValue(element.as_CFTypeRef(), CFString::new(name).as_concrete_TypeRef(), &mut out);
        (status == 0 && !out.is_null()).then(|| CFType::wrap_under_create_rule(out))
    }
}

/// Where the cursor is. Two equal places mean that the user didn't go elsewhere in between.
#[derive(PartialEq)]
pub struct Place {
    front: Option<Front>,
    field: Option<CFType>,
    clicks: u32,
}

// Core Foundation objects may be used from any thread, and this one is only ever compared.
unsafe impl Send for Place {}

impl Place {
    /// `front` must be an app we may type into.
    pub fn now(front: Option<Front>) -> Place {
        let field = front.as_ref().and_then(|f| focused(f.pid));
        // left mouse button, counted by the hardware
        Place { front, field, clicks: unsafe { CGEventSourceCounterForEventType(1, 1) } }
    }
}

fn selection(field: &CFType) -> Option<CFRange> {
    let value = attribute(field, "AXSelectedTextRange")?;
    let mut range = CFRange { location: 0, length: 0 };
    let ok = unsafe { AXValueGetValue(value.as_CFTypeRef(), RANGE, &mut range as *mut _ as *mut c_void) != 0 };
    (ok && range.location >= 0).then_some(range)
}

fn range_value(range: CFRange) -> Option<CFType> {
    unsafe {
        let v = AXValueCreate(RANGE, &range as *const _ as *const c_void);
        (!v.is_null()).then(|| CFType::wrap_under_create_rule(v))
    }
}

/// Selects the last `n` UTF-16 units before the cursor. False if the app didn't do it.
pub fn select_before_cursor(n: usize) -> bool {
    let Some(field) = Front::now().and_then(|f| focused(f.pid)) else { return false };
    let Some(now) = selection(&field).filter(|r| r.length == 0 && r.location >= n as isize) else { return false };
    let (location, length) = (now.location - n as isize, n as isize);
    let Some(wanted) = range_value(CFRange { location, length }) else { return false };
    unsafe { AXUIElementSetAttributeValue(field.as_CFTypeRef(), CFString::new("AXSelectedTextRange").as_concrete_TypeRef(), wanted.as_CFTypeRef()) };
    selection(&field).is_some_and(|r| r.location == location && r.length == length)
}

/// The last `n` UTF-16 units before the cursor. None if the app doesn't tell.
pub fn before_cursor(n: usize) -> Option<String> {
    let field = focused(Front::now()?.pid)?;
    let range = selection(&field)?;
    unsafe {
        let length = range.location.min(n as isize);
        if length == 0 {
            return Some(String::new());
        }
        let wanted = range_value(CFRange { location: range.location - length, length })?;
        let mut out: CFTypeRef = std::ptr::null();
        let name = CFString::new("AXStringForRange");
        let status = AXUIElementCopyParameterizedAttributeValue(field.as_CFTypeRef(), name.as_concrete_TypeRef(), wanted.as_CFTypeRef(), &mut out);
        if status != 0 || out.is_null() {
            return None;
        }
        CFType::wrap_under_create_rule(out).downcast::<CFString>().map(|s| s.to_string())
    }
}

/// The app that has the keyboard.
#[derive(Clone, PartialEq)]
pub struct Front {
    pub pid: i32,
    /// Its bundle identifier; some tools have none.
    pub id: Option<String>,
    pub name: String,
}

impl Front {
    pub fn now() -> Option<Front> {
        let a = objc2_app_kit::NSWorkspace::sharedWorkspace().frontmostApplication()?;
        Some(Front {
            pid: a.processIdentifier(),
            id: a.bundleIdentifier().map(|s| s.to_string()),
            name: a.localizedName().map_or("this app".into(), |s| s.to_string()),
        })
    }

    pub fn is_us(&self) -> bool {
        self.pid == std::process::id() as i32
    }

    /// Whether we may type into this app. With `ask`, macOS asks the user if not.
    pub fn allowed(&self, ask: bool) -> bool {
        trusted(self.id.as_deref(), ask)
    }
}

/// Since macOS 27.3 the user allows each app separately. The key for that, None on older systems.
fn target_key() -> Option<CFString> {
    unsafe {
        let p = libc::dlsym(libc::RTLD_DEFAULT, c"kAXTrustedCheckOptionTargetBundleIdentifier".as_ptr()) as *const CFStringRef;
        (!p.is_null()).then(|| CFString::wrap_under_get_rule(*p))
    }
}

/// Whether permission is given app by app, at the moment it is needed.
pub fn asks_per_app() -> bool {
    target_key().is_some()
}

/// Whether we may type into the app with this bundle identifier, or into apps at all.
pub fn trusted(app: Option<&str>, ask: bool) -> bool {
    let mut options = vec![(CFString::new("AXTrustedCheckOptionPrompt").as_CFType(), CFBoolean::from(ask).as_CFType())];
    if let (Some(key), Some(app)) = (target_key(), app) {
        options.push((key.as_CFType(), CFString::new(app).as_CFType()));
    }
    let options = CFDictionary::from_CFType_pairs(&options);
    unsafe { AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef() as *const _) != 0 }
}

/// "granted", "denied", or "unknown" (not asked yet).
pub fn microphone() -> &'static str {
    let Some(audio) = (unsafe { AVMediaTypeAudio }) else { return "denied" };
    match unsafe { AVCaptureDevice::authorizationStatusForMediaType(audio) } {
        AVAuthorizationStatus::Authorized => "granted",
        AVAuthorizationStatus::NotDetermined => "unknown",
        _ => "denied",
    }
}

/// Shows the system microphone question and waits for the answer. Don't call on the main thread.
pub fn ask_microphone() -> bool {
    let Some(audio) = (unsafe { AVMediaTypeAudio }) else { return false };
    let (tx, rx) = channel();
    let done = RcBlock::new(move |ok: Bool| {
        let _ = tx.send(ok.as_bool());
    });
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(audio, &done) };
    rx.recv().unwrap_or(false)
}

/// The user's system languages, such as "hi-IN", most preferred first.
pub fn preferred_languages() -> Vec<String> {
    objc2_foundation::NSLocale::preferredLanguages().iter().map(|l| l.to_string()).collect()
}

/// Puts text at the cursor. Key presses need permission for the whole Mac; with permission for single apps, the app is
/// asked to insert the text itself. False if it didn't arrive.
pub fn write(text: &str) -> Result<bool, String> {
    if unsafe { CGPreflightPostEventAccess() } {
        return type_text(text).map(|()| true);
    }
    let inserted = insert(text);
    let mut done = inserted == 0 && arrived(text);
    if !done && inserted != 0 {
        type_text(text)?;
        done = arrived(text);
    }
    if !done {
        crate::log(&format!("text did not arrive (insert: {inserted})"));
    }
    Ok(done)
}

/// Replaces the selection. 0, or the system's error number.
fn insert(text: &str) -> i32 {
    let Some(field) = Front::now().and_then(|f| focused(f.pid)) else { return -1 };
    let (name, value) = (CFString::new("AXSelectedText"), CFString::new(text));
    unsafe { AXUIElementSetAttributeValue(field.as_CFTypeRef(), name.as_concrete_TypeRef(), value.as_CFTypeRef()) }
}

/// Whether `text` now stands before the cursor. Apps take a moment.
fn arrived(text: &str) -> bool {
    let n = text.encode_utf16().count();
    [0, 20, 40, 80, 160].into_iter().any(|wait| {
        std::thread::sleep(Duration::from_millis(wait));
        // The end is enough: some apps change quotes or spaces.
        before_cursor(n).is_some_and(|t| t.chars().last().is_some_and(|c| c.is_whitespace() || text.ends_with(c)))
    })
}

/// Deletes the last `characters` before the cursor, which are `units` UTF-16 units long.
pub fn delete(characters: usize, units: usize) -> Result<(), String> {
    if unsafe { CGPreflightPostEventAccess() } {
        return erase(characters);
    }
    if select_before_cursor(units) { insert(""); }
    Ok(())
}

/// Types text as keyboard input, leaving the clipboard alone.
fn type_text(text: &str) -> Result<(), String> {
    let source = CGEventSource::new(CGEventSourceStateID::Private).map_err(|_| "Couldn't type the text.")?;
    for part in chunks(text, 16) {
        for down in [true, false] {
            let e = CGEvent::new_keyboard_event(source.clone(), 0, down).map_err(|_| "Couldn't type the text.")?;
            // The shortcut's modifier keys may still be held down.
            e.set_flags(CGEventFlags::CGEventFlagNull);
            e.set_string(part);
            e.post(CGEventTapLocation::HID);
        }
        std::thread::sleep(Duration::from_millis(6));
    }
    Ok(())
}

/// Presses the delete key `n` times.
fn erase(n: usize) -> Result<(), String> {
    const DELETE: u16 = 51;
    let source = CGEventSource::new(CGEventSourceStateID::Private).map_err(|_| "Couldn't type the text.")?;
    for i in 1..=n {
        for down in [true, false] {
            let e = CGEvent::new_keyboard_event(source.clone(), DELETE, down).map_err(|_| "Couldn't type the text.")?;
            // With Option still held from the shortcut, this would delete whole words.
            e.set_flags(CGEventFlags::CGEventFlagNull);
            e.post(CGEventTapLocation::HID);
        }
        if i % 8 == 0 || i == n {
            std::thread::sleep(Duration::from_millis(6));
        }
    }
    Ok(())
}

/// Splits into pieces of at most `max` UTF-16 units (the system truncates long keyboard events).
fn chunks(text: &str, max: usize) -> Vec<&str> {
    let (mut out, mut start, mut units) = (vec![], 0, 0);
    for (i, c) in text.char_indices() {
        if units + c.len_utf16() > max {
            out.push(&text[start..i]);
            (start, units) = (i, 0);
        }
        units += c.len_utf16();
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn chunks_lose_nothing() {
        for s in ["", "short", "A longer sentence, with punctuation.", "नमस्ते दुनिया, कैसे हैं आप?", "😀😀😀😀😀😀😀😀😀😀"] {
            let c = super::chunks(s, 16);
            assert_eq!(c.concat(), s);
            assert!(c.iter().all(|p| p.encode_utf16().count() <= 16));
        }
    }
}

/// Lets the meter float above everything, also above apps in full screen.
pub fn float(window: &tauri::WebviewWindow) {
    use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior as B};
    let Ok(w) = window.ns_window() else { return };
    // Safe: the pointer is this window's, and setup runs on the main thread.
    let w = unsafe { &*(w as *const NSWindow) };
    w.setCollectionBehavior(B::CanJoinAllSpaces | B::FullScreenAuxiliary | B::Stationary | B::IgnoresCycle);
    w.setLevel(25); // like the menu bar's own items
}

/// For the log: how typing into this app would work.
pub fn describe(front: &Front) -> String {
    format!(
        "{} allowed={} whole-mac={} field={} text={}",
        front.id.as_deref().unwrap_or("?"),
        front.allowed(false),
        unsafe { CGPreflightPostEventAccess() },
        focused(front.pid).is_some(),
        before_cursor(1).is_some()
    )
}
