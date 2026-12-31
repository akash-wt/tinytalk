//! cargo run --release --example detect -- en,hi a.wav b.wav   (16-bit wav): how early and how well Auto decides
use std::{path::Path, time::Instant};
use tinytalk_lib::{audio::Resampler, speech::Detector};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let res = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources");
    let d = Detector::load(&res.join("tinylid.bin"), &res.join("silero_vad.onnx")).unwrap();
    let candidates: Vec<String> = a[1].split(',').map(String::from).collect();
    for f in &a[2..] {
        let mut wav = hound::WavReader::open(f).unwrap();
        let ch = wav.spec().channels as usize;
        let x: Vec<f32> = wav.samples::<i16>().map(|s| s.unwrap() as f32 / 32768.0).collect();
        let mono: Vec<f32> = x.chunks(ch).map(|c| c.iter().sum::<f32>() / ch as f32).collect();
        let pcm = Resampler::new(wav.spec().sample_rate).push(&mono);
        let (mut early, mut slowest) = (None, 0);
        for end in (4000..pcm.len()).step_by(4000) {
            let t = Instant::now();
            let hit = d.detect_early(&pcm[..end], &candidates);
            slowest = slowest.max(t.elapsed().as_millis());
            if let Some(l) = hit {
                early = Some((l, end as f32 / 16000.0));
                break;
            }
        }
        let t = Instant::now();
        let full = d.detect(&pcm, &candidates);
        println!("{}\tearly {early:?}\tslowest {slowest} ms\tfull {full:?} in {} ms", Path::new(f).file_stem().unwrap().to_string_lossy(), t.elapsed().as_millis());
    }
}
