//! cargo run --release --example transcribe -- audio.wav en [pack.tzf]
use std::path::{Path, PathBuf};
use tinytalk_lib::{audio::Resampler, packs, speech};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let res = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources");
    let pack = a.get(3).map_or(res.join(format!("{}.tzf", packs::BUNDLED)), PathBuf::from);
    let mut wav = hound::WavReader::open(&a[1]).expect("wav file");
    let spec = wav.spec();
    let x: Vec<f32> = wav.samples::<i16>().map(|s| s.unwrap() as f32 / 32768.0).collect();
    let mono: Vec<f32> = x.chunks(spec.channels as usize).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect();
    let mut r = Resampler::new(spec.sample_rate);
    let pcm: Vec<f32> = mono.chunks(480).flat_map(|c| r.push(c)).collect();

    let t = std::time::Instant::now();
    let m = speech::load(&pack, &res.join("silero_vad.onnx")).unwrap();
    println!("load     {:?}", t.elapsed());
    let mut live = speech::Live::new(&m, &a[2]).unwrap();
    let mut preview = String::new();
    pcm.chunks(640).for_each(|c| if let Some(p) = live.push(c, false) { preview = p });
    println!("preview  {preview}");
    let t = std::time::Instant::now();
    let finals = speech::transcribe(&m, &a[2], &pcm).unwrap();
    println!("whole    {}", speech::text(&finals));
    let text = speech::text(&live.finish());
    println!("final    {text}\n{:.1}s of audio in {:?}", pcm.len() as f32 / 16000.0, t.elapsed());
}
