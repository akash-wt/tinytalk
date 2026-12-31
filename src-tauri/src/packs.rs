//! Language packs: what exists, what is installed, download and removal.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        LazyLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

/// The pack that ships inside the app.
pub const BUNDLED: &str = "en-ru-uk";

#[derive(Deserialize)]
struct Catalog {
    base_url: String,
    packs: Vec<Pack>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Pack {
    pub id: String,
    pub size: u64,
    #[serde(skip_serializing)]
    sha256: String,
    pub languages: Vec<Language>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Language {
    pub code: String,
    pub name: String,
    pub native: String,
}

static CATALOG: LazyLock<Catalog> =
    LazyLock::new(|| serde_json::from_str(include_str!("../packs.json")).expect("packs.json"));

pub fn all() -> &'static [Pack] {
    &CATALOG.packs
}

pub fn find(id: &str) -> Option<&'static Pack> {
    all().iter().find(|p| p.id == id)
}

pub fn for_language(code: &str) -> Option<(&'static Pack, &'static Language)> {
    all().iter().find_map(|p| p.languages.iter().find(|l| l.code == code).map(|l| (p, l)))
}

/// Where packs live: the read-only app bundle and the user's data folder.
#[derive(Clone)]
pub struct Store {
    pub bundled: PathBuf,
    pub models: PathBuf,
}

impl Store {
    pub fn path(&self, id: &str) -> PathBuf {
        let dir = if id == BUNDLED { &self.bundled } else { &self.models };
        dir.join(format!("{id}.tzf"))
    }

    pub fn vad(&self) -> PathBuf {
        self.bundled.join("silero_vad.onnx")
    }

    pub fn detector(&self) -> PathBuf {
        self.bundled.join("tinylid.bin")
    }

    pub fn installed(&self, id: &str) -> bool {
        self.path(id).is_file()
    }

    pub fn remove(&self, id: &str) -> Result<(), String> {
        if id == BUNDLED || find(id).is_none() {
            return Err("This language can't be removed.".into());
        }
        fs::remove_file(self.path(id)).map_err(|e| format!("Couldn't remove the language: {e}"))
    }

    /// Removes what a crash left behind. Call before any download starts.
    pub fn clean(&self) {
        for f in fs::read_dir(&self.models).into_iter().flatten().flatten() {
            if f.path().extension().is_some_and(|e| e == "download" || e == "unpack") {
                let _ = fs::remove_file(f.path());
            }
        }
    }

    /// Downloads, verifies, and unpacks a pack. It only appears under its final name once complete.
    pub fn download(&self, id: &str, cancel: &AtomicBool, mut progress: impl FnMut(f32)) -> Result<(), String> {
        let pack = find(id).ok_or("Unknown language.")?;
        fs::create_dir_all(&self.models).map_err(|e| format!("Couldn't create the languages folder: {e}"))?;
        // Each attempt has its own files: a cancelled one may still be waiting on the network.
        static ATTEMPT: AtomicU64 = AtomicU64::new(0);
        let n = ATTEMPT.fetch_add(1, Ordering::Relaxed);
        let gz = self.models.join(format!("{id}.{n}.download"));
        let tmp = self.models.join(format!("{id}.{n}.unpack"));
        let result = fetch(pack, &gz, cancel, &mut progress).and_then(|()| {
            unpack(&gz, &tmp).map_err(|e| format!("Couldn't unpack the language: {e}"))?;
            if cancel.load(Ordering::Relaxed) {
                return Err("cancelled".into());
            }
            fs::rename(&tmp, self.path(id)).map_err(|e| format!("Couldn't save the language: {e}"))
        });
        let _ = fs::remove_file(&gz);
        let _ = fs::remove_file(&tmp);
        result
    }
}

fn fetch(pack: &Pack, to: &Path, cancel: &AtomicBool, progress: &mut impl FnMut(f32)) -> Result<(), String> {
    let url = format!("{}/{}.tzf.gz", CATALOG.base_url, pack.id);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_connect(Some(std::time::Duration::from_secs(20)))
        .timeout_recv_response(Some(std::time::Duration::from_secs(30)))
        .timeout_recv_body(Some(std::time::Duration::from_secs(1800)))
        .build()
        .into();
    let mut res = agent.get(&url).call().map_err(|e| format!("Download failed. Check your connection. ({e})"))?;
    // One byte over the expected size is enough to fail the check below.
    let mut body = res.body_mut().as_reader().take(pack.size + 1);
    let mut file = File::create(to).map_err(|e| format!("Couldn't save the download: {e}"))?;
    let (mut hash, mut done, mut shown, mut buf) = (Sha256::new(), 0u64, 0u64, vec![0u8; 64 * 1024]);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        let n = body.read(&mut buf).map_err(|e| format!("Download interrupted. Try again. ({e})"))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| format!("Couldn't save the download: {e}"))?;
        done += n as u64;
        if done - shown > pack.size / 100 {
            shown = done;
            progress(done as f32 / pack.size as f32);
        }
    }
    let hex: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if done != pack.size || hex != pack.sha256 {
        return Err("The download was incomplete or damaged. Try again.".into());
    }
    file.sync_all().map_err(|e| e.to_string())
}

fn unpack(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut out = File::create(to)?;
    std::io::copy(&mut flate2::read::GzDecoder::new(File::open(from)?), &mut out)?;
    out.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_consistent() {
        let mut codes: Vec<_> = all().iter().flat_map(|p| p.languages.iter().map(|l| &l.code)).collect();
        let n = codes.len();
        codes.sort();
        codes.dedup();
        assert_eq!(n, codes.len(), "a language is listed twice");
        assert_eq!(for_language("en").unwrap().0.id, BUNDLED);
        assert!(all().iter().all(|p| p.sha256.len() == 64 && p.size > 1_000_000));
    }

    #[test]
    fn bundled_pack_cannot_be_removed() {
        let s = Store { bundled: "/nope".into(), models: "/nope".into() };
        assert!(s.remove(BUNDLED).is_err());
        assert!(s.remove("../../etc/passwd").is_err());
    }

    /// Network test: `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn downloads_hindi() {
        let dir = std::env::temp_dir().join(format!("tinytalk-test-{}", std::process::id()));
        let res = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources");
        let s = Store { bundled: res, models: dir.clone() };
        let mut last = 0.0;
        s.download("hi-mr-ur", &AtomicBool::new(false), |p| last = p).unwrap();
        assert!(last > 0.9);
        let m = tinyasr::Models::load_file(s.path("hi-mr-ur"), s.vad()).unwrap();
        for l in &find("hi-mr-ur").unwrap().languages {
            assert!(m.langs().contains(&l.code.as_str()), "{} missing in {:?}", l.code, m.langs());
        }
        assert!(s.download("fr-de", &AtomicBool::new(true), |_| ()).is_err());
        assert!(!s.installed("fr-de"));
        s.remove("hi-mr-ur").unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "temporary files left behind");
        fs::remove_dir(&dir).unwrap();
    }
}
