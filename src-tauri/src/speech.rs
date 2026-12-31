//! Turning audio into text with the tinyasr engine.
use tinyasr::{Event, Models, Options, Session, Transcription, Word};

pub fn load(pack: &std::path::Path, vad: &std::path::Path) -> Result<Models, String> {
    let mut m = Models::load_file(pack, vad).map_err(|e| format!("Couldn't load the language: {e}"))?;
    // The engine is fastest on a few performance cores.
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    m.set_threads((cores / 2).clamp(1, 4));
    Ok(m)
}

/// Tells which of several languages is spoken.
pub struct Detector(tinyasr::lid::Model);

impl Detector {
    pub fn load(path: &std::path::Path, vad: &std::path::Path) -> Result<Self, String> {
        let fail = |e: String| format!("Couldn't load the language detector: {e}");
        let mut m = tinyasr::lid::Model::from_file(path).map_err(|e| fail(e.into()))?;
        m.set_vad(&std::fs::read(vad).map_err(|e| fail(e.to_string()))?).map_err(|e| fail(e.into()))?;
        m.set_threads(4);
        Ok(Detector(m))
    }

    /// The likeliest candidate, how sure that is against the other candidates (0 to 1), and the seconds of speech
    /// heard. None without speech. Ten seconds of speech are enough, and keep this quick.
    pub fn detect(&self, samples: &[f32], candidates: &[String]) -> Option<(String, f32, f32)> {
        let rate = tinyasr::SAMPLE_RATE as usize;
        let mut speech = self.0.speech(&samples[..samples.len().min(15 * rate)])?;
        if speech.is_empty() {
            speech = self.0.speech(&samples[..samples.len().min(60 * rate)])?;
        }
        if speech.is_empty() {
            return None;
        }
        speech.truncate(10 * rate);
        let codes: Vec<&str> = candidates.iter().map(String::as_str).collect();
        let all = self.0.predict_parallel(&speech, tinyasr::lid::Mode::Fast);
        let probs = self.0.restrict(&all, &codes);
        let base = |c: &str| c.split(['-', '_']).next().unwrap_or(c).to_lowercase();
        let known = self.0.languages();
        let score = |code: &str| {
            let exact = known.iter().position(|k| k.eq_ignore_ascii_case(code));
            exact.or_else(|| known.iter().position(|k| base(k) == base(code))).map_or(0.0, |i| probs[i])
        };
        // Of spellings that sound the same, the first listed wins and the others don't count as rivals.
        let mut scores: Vec<(&str, f32)> = vec![];
        for c in codes {
            let p = score(c);
            if !scores.iter().any(|(d, q)| base(d) == base(c) && *q == p) {
                scores.push((c, p));
            }
        }
        let total: f32 = scores.iter().map(|(_, p)| p).sum();
        let best = scores.into_iter().reduce(|a, b| if b.1 > a.1 { b } else { a })?;
        Some((best.0.to_string(), if total > 0.0 { best.1 / total } else { 0.0 }, speech.len() as f32 / rate as f32))
    }

    /// An answer while the user is still speaking, once it is safe enough to act on.
    pub fn detect_early(&self, samples: &[f32], candidates: &[String]) -> Option<String> {
        let (lang, sure, seconds) = self.detect(samples, candidates)?;
        (seconds >= 0.8 && (sure > 0.9 || seconds > 2.0)).then_some(lang)
    }

    /// The answer for a whole recording. A word or two can be too little to tell: then stay with `last`.
    pub fn decide(&self, samples: &[f32], candidates: &[String], last: Option<&String>) -> Option<String> {
        let (lang, sure, seconds) = self.detect(samples, candidates)?;
        match last {
            Some(last) if seconds < 1.5 && sure < 0.9 && candidates.contains(last) => Some(last.clone()),
            _ => Some(lang),
        }
    }
}

/// Chinese and Japanese are written without spaces, also between the pieces the engine returns.
fn unspaced(c: char) -> bool {
    matches!(c, '\u{2E80}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{FF00}'..='\u{FFEF}')
}

fn append(out: &mut String, words: &[Word]) {
    for w in words {
        let glued = w.join || (out.ends_with(unspaced) && w.text.starts_with(unspaced));
        if !glued && !out.is_empty() && !out.ends_with(char::is_whitespace) {
            out.push(' ');
        }
        out.push_str(&w.text);
    }
}

pub fn text(words: &[Word]) -> String {
    let mut out = String::new();
    append(&mut out, words);
    out.trim().to_string()
}

/// Accurate full-context pass over a finished recording.
pub fn transcribe(m: &Models, lang: &str, samples: &[f32]) -> Result<Vec<Word>, String> {
    let mut t = Transcription::new(m, lang, tinyasr::DEFAULT_BEAM)?;
    t.push(samples);
    t.finish();
    Ok(t.flatten().collect())
}

/// The text while the user is still speaking.
pub struct Live<'m> {
    session: Session<'m>,
    done: Vec<Word>,
    /// The open sentence as last decoded, and how many of its first words the decode before it wrote too.
    open: Vec<Word>,
    agreed: usize,
}

impl<'m> Live<'m> {
    pub fn new(m: &'m Models, lang: &str) -> Result<Self, String> {
        let t0 = std::time::Instant::now();
        let opt = Options { clock: Some(Box::new(move || t0.elapsed().as_secs_f64())), ..Default::default() };
        Ok(Live { session: Session::new(m, lang, opt)?, done: vec![], open: vec![], agreed: 0 })
    }

    /// The text that is settled enough to type, when there is news. With `only_final`, just what never changes again.
    pub fn push(&mut self, samples: &[f32], only_final: bool) -> Option<String> {
        let events = self.session.push(samples);
        if events.is_empty() {
            return None;
        }
        self.apply(events);
        if only_final || self.agreed == 0 {
            return Some(text(&self.done));
        }
        let mut t = text(&[&self.done, &self.open[..self.agreed]].concat());
        // A full stop often turns out to be a comma, or nothing, when the next word comes.
        t.truncate(t.trim_end_matches(|c: char| c.is_ascii_punctuation() || "।。、，؟".contains(c)).len());
        Some(t)
    }

    /// Everything heard, once the recording is over.
    pub fn finish(mut self) -> Vec<Word> {
        let events = self.session.finish();
        self.apply(events);
        self.done
    }

    fn apply(&mut self, events: Vec<Event>) {
        for e in events {
            match e {
                Event::Commit(w) => {
                    self.open.drain(..w.len().min(self.open.len()));
                    self.agreed = self.agreed.saturating_sub(w.len());
                    self.done.extend(w);
                }
                Event::Replace(w) => (self.done, self.open, self.agreed) = (w, vec![], 0),
                Event::Partial { open, .. } => {
                    self.agreed = open.iter().zip(&self.open).take_while(|(a, b)| a.text == b.text).count();
                    self.open = open;
                }
                Event::Eou { .. } => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(s: &str) -> Vec<Word> {
        s.split_whitespace().map(|t| Word { text: t.into(), start: 0.0, end: 0.0, join: false }).collect()
    }

    #[test]
    fn no_spaces_between_chinese_pieces() {
        assert_eq!(text(&words("作者19岁。 的时候 hello world")), "作者19岁。的时候 hello world");
    }
}
