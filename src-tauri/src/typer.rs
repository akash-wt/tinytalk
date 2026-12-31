//! Types text at the cursor while it is still being spoken, and fixes the newest words when they change.
use crate::mac::{self, Front, Place};
use tauri::{AppHandle, Emitter};

/// Corrections longer than this are left alone where the app can't tell us what is on screen.
const MAX_UNCHECKED: usize = 200;

/// Where the text goes: the real keyboard, or a fake one in the tests.
pub trait Keyboard {
    type Spot: PartialEq;
    /// Whether the app with the cursor may be typed into.
    fn allowed(&self) -> bool;
    /// The app and field with the cursor, and how often the mouse was clicked.
    fn spot(&self) -> Self::Spot;
    /// The last `n` UTF-16 units before the cursor, if the app tells.
    fn before_cursor(&self, n: usize) -> Option<String>;
    /// False if the app didn't take it.
    fn write(&self, text: &str) -> Result<bool, String>;
    /// Deletes this many characters, which are `units` UTF-16 units long.
    fn erase(&self, characters: usize, units: usize) -> Result<(), String>;
    /// Selects the last `n` UTF-16 units before the cursor, so that writing replaces them. False if the app can't.
    fn select(&self, n: usize) -> bool;
}

pub struct Mac(pub AppHandle);

/// Our own window needs no permission: it is told what to do.
fn us() -> bool {
    Front::now().is_some_and(|f| f.is_us())
}

impl Keyboard for Mac {
    type Spot = Place;
    fn allowed(&self) -> bool {
        Front::now().is_some_and(|f| f.is_us() || f.allowed(false))
    }
    fn spot(&self) -> Place {
        Place::now(Front::now())
    }
    fn before_cursor(&self, n: usize) -> Option<String> {
        if us() { None } else { mac::before_cursor(n) }
    }
    fn write(&self, text: &str) -> Result<bool, String> {
        if us() { self.0.emit_to("main", "type", (0, text)).map(|()| true).map_err(|e| e.to_string()) } else { mac::write(text) }
    }
    fn erase(&self, characters: usize, units: usize) -> Result<(), String> {
        if us() { self.0.emit_to("main", "type", (characters, "")).map_err(|e| e.to_string()) } else { mac::delete(characters, units) }
    }
    fn select(&self, n: usize) -> bool {
        !us() && mac::select_before_cursor(n)
    }
}

pub struct Typer<K: Keyboard> {
    keyboard: K,
    /// What we have typed so far.
    typed: String,
    /// Text before this byte is no longer ours to change: the user moved on, or the app didn't take it as typed.
    floor: usize,
    spot: Option<K::Spot>,
    /// Goes before the first word when the cursor stood right behind another one.
    lead: &'static str,
    /// The app doesn't take text from us.
    refused: bool,
}

impl<K: Keyboard> Typer<K> {
    pub fn new(keyboard: K) -> Self {
        Typer { keyboard, typed: String::new(), floor: 0, spot: None, lead: "", refused: false }
    }

    /// Makes the text on screen read `text`, changing as little as possible. False if the app now in front may not be
    /// typed into.
    pub fn set(&mut self, text: &str) -> Result<bool, String> {
        // Fewer words for a moment only means that the newest ones are being thought over.
        if text.is_empty() || self.typed.strip_prefix(self.lead).is_some_and(|t| t.starts_with(text)) {
            return Ok(true);
        }
        if self.refused || !self.keyboard.allowed() {
            return Ok(false);
        }
        let spot = self.keyboard.spot();
        if self.spot.as_ref() != Some(&spot) {
            self.floor = self.typed.len();
            if self.typed.is_empty() && self.keyboard.before_cursor(1).is_some_and(|c| needs_space(&c, text)) {
                self.lead = " ";
            }
            self.spot = Some(spot);
        }
        let text = format!("{}{text}", self.lead);
        let keep = common(&self.typed, &text);
        let old = &self.typed[keep..];
        let new = &text[keep..];
        if old.is_empty() || (keep >= self.floor && self.remove(old, !new.is_empty())?) {
            self.refused = !self.keyboard.write(new)?;
        } else {
            // What is there stays there; go on after it.
            let rest = rest(&self.typed, &text);
            self.refused = !rest.is_empty() && !self.keyboard.write(rest)?;
            self.floor = text.len();
        }
        if !self.refused {
            self.typed = text;
        }
        Ok(!self.refused)
    }

    /// Takes everything back that can be taken back.
    pub fn undo(&mut self) -> Result<(), String> {
        if self.keyboard.allowed() && self.spot.as_ref() == Some(&self.keyboard.spot()) {
            self.remove(&self.typed[self.floor..], false)?;
        }
        Ok(())
    }

    /// Deletes `old`, the last thing typed, if it is certain that nothing else gets deleted. With `replaced`, selecting
    /// it is enough: new text follows.
    fn remove(&self, old: &str, replaced: bool) -> Result<bool, String> {
        if old.is_empty() {
            return Ok(true);
        }
        let n = old.chars().count();
        // Apps disagree on how much of a combined character one press of the delete key removes.
        let countable = !old.chars().any(combines);
        let (mut sure, mut checked) = (countable && n <= MAX_UNCHECKED, false);
        // The app may still be busy with what we typed last.
        for wait in [0, 20, 40, 80, 160] {
            std::thread::sleep(std::time::Duration::from_millis(wait));
            match self.keyboard.before_cursor(old.encode_utf16().count()) {
                None => break,
                Some(t) => (sure, checked) = (plain(&t) == plain(old), true),
            }
            if sure {
                break;
            }
        }
        if !sure {
            return Ok(false);
        }
        if checked && !countable {
            if !self.keyboard.select(old.encode_utf16().count()) {
                return Ok(false);
            }
            if !replaced {
                self.keyboard.erase(1, old.encode_utf16().count())?;
            }
        } else {
            self.keyboard.erase(n, old.encode_utf16().count())?;
        }
        Ok(true)
    }
}

/// Length in bytes of the common start.
fn common(a: &str, b: &str) -> usize {
    a.char_indices().zip(b.chars()).find(|((_, x), y)| x != y).map_or(a.len().min(b.len()), |((i, _), _)| i)
}

/// The part of `text` after as many words (or characters, in languages without spaces) as `typed` has.
fn rest<'a>(typed: &str, text: &'a str) -> &'a str {
    let words = typed.split_whitespace().count();
    let chars = typed.chars().count();
    let spaced = words * 12 > chars;
    let at = if spaced {
        // where the word after them starts, with the space before it
        let mut seen = 0;
        let mut inside = false;
        text.char_indices().find(|(_, c)| {
            if c.is_whitespace() {
                let end = inside && seen == words;
                inside = false;
                return end;
            }
            if !inside {
                seen += 1;
                inside = true;
            }
            false
        })
    } else {
        text.char_indices().nth(chars)
    };
    at.map_or("", |(i, _)| &text[i..])
}

fn needs_space(before: &str, text: &str) -> bool {
    let wide = |c: char| ('\u{2E80}'..='\u{9FFF}').contains(&c) || ('\u{F900}'..='\u{FFEF}').contains(&c);
    before.chars().last().is_some_and(|c| (c.is_alphanumeric() || ".,!?:;।؟".contains(c)) && !wide(c)) && !text.starts_with(wide)
}

/// Marks that join the letter before them, scripts built from them, and emoji.
fn combines(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36F}' | '\u{591}'..='\u{5C7}' | '\u{610}'..='\u{61A}' | '\u{64B}'..='\u{65F}' | '\u{670}'
        | '\u{900}'..='\u{109F}' | '\u{1780}'..='\u{17FF}' | '\u{200C}'..='\u{200F}' | '\u{FE00}'..='\u{FE0F}')
        || c > '\u{FFFF}'
}

/// Whether the delete key removes exactly one character at a time in this language.
pub fn one_key_per_character(lang: &str) -> bool {
    let base = lang.split(['-', '_']).next().unwrap_or(lang);
    !["hi", "bn", "ta", "te", "mr", "gu", "kn", "ml", "pa", "or", "as", "ne", "sa", "si", "ur", "th", "lo", "km", "my", "bo", "vi"].contains(&base)
}

/// Apps turn quotes curly and capitalise sentences by themselves; the length stays the same.
fn plain(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201C}' | '\u{201D}' => '"',
            '\u{A0}' => ' ',
            c => c.to_lowercase().next().unwrap_or(c),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct Fake {
        screen: RefCell<String>,
        spot: Cell<u32>,
        silent: bool,
        selected: Cell<usize>,
        forbidden: Cell<bool>,
    }

    impl Keyboard for &Fake {
        type Spot = u32;
        fn allowed(&self) -> bool {
            !self.forbidden.get()
        }
        fn spot(&self) -> u32 {
            self.spot.get()
        }
        fn before_cursor(&self, n: usize) -> Option<String> {
            let s = self.screen.borrow();
            let count = s.chars().count();
            (!self.silent).then(|| s.chars().skip(count.saturating_sub(n)).collect())
        }
        fn write(&self, text: &str) -> Result<bool, String> {
            self.erase(self.selected.take(), 0)?;
            self.screen.borrow_mut().push_str(text);
            Ok(true)
        }
        fn erase(&self, n: usize, _: usize) -> Result<(), String> {
            let n = self.selected.take().max(n);
            (0..n).for_each(|_| assert!(self.screen.borrow_mut().pop().is_some(), "erased too much"));
            Ok(())
        }
        fn select(&self, n: usize) -> bool {
            self.selected.set(n);
            true
        }
    }

    fn after(start: &str, silent: bool, steps: &[&str]) -> String {
        let f = Fake { screen: RefCell::new(start.into()), silent, ..Default::default() };
        let mut t = Typer::new(&f);
        steps.iter().for_each(|s| assert!(t.set(s).unwrap()));
        f.screen.take()
    }

    #[test]
    fn grows_and_corrects() {
        for silent in [false, true] {
            assert_eq!(after("", silent, &["Hello", "Hello word", "Hello", "Hello world, how", "Hello world. How are you?"]), "Hello world. How are you?");
        }
        assert_eq!(after("Dear Sam.", false, &["Hello"]), "Dear Sam. Hello");
        assert_eq!(after("Dear Sam. ", false, &["Hello"]), "Dear Sam. Hello");
        assert_eq!(after("你好。", false, &["作者"]), "你好。作者");
    }

    #[test]
    fn leaves_what_it_cannot_safely_change() {
        // Hindi is corrected by selecting, and only where the app says what it shows
        let hindi = ["नमस्ते दुनिया", "नमस्ते दोस्त कैसे हो"];
        assert_eq!(after("", false, &hindi), "नमस्ते दोस्त कैसे हो");
        assert_eq!(after("", true, &hindi), "नमस्ते दुनिया कैसे हो");
        // the user clicked elsewhere, or typed something themselves
        for own_typing in [false, true] {
            let f = Fake::default();
            let mut t = Typer::new(&f);
            t.set("one too").unwrap();
            if own_typing { f.screen.borrow_mut().push_str(" (mine)") } else { f.spot.set(1) }
            t.set("one two three").unwrap();
            t.set("one two three for").unwrap();
            t.set("one two three four").unwrap();
            t.undo().unwrap();
            let s = f.screen.take();
            assert!(s.starts_with(if own_typing { "one too (mine)" } else { "one too" }), "{s}");
        }
    }

    #[test]
    fn waits_while_the_app_in_front_is_off_limits() {
        let f = Fake::default();
        let mut t = Typer::new(&f);
        assert_eq!(t.set("one"), Ok(true));
        f.forbidden.set(true);
        assert_eq!(t.set("one two"), Ok(false));
        t.undo().unwrap();
        f.forbidden.set(false);
        assert_eq!(t.set("one two three"), Ok(true));
        assert_eq!(f.screen.take(), "one two three");
    }

    #[test]
    fn undo_removes_only_ours() {
        let f = Fake { screen: RefCell::new("Mine.".into()), ..Default::default() };
        let mut t = Typer::new(&f);
        t.set("not this").unwrap();
        t.undo().unwrap();
        assert_eq!(f.screen.take(), "Mine.");
    }
}
