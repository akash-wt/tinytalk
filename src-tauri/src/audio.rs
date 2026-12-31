//! Microphone capture, delivered as 16 kHz mono.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::Sender,
};

pub struct Microphone {
    _stream: cpal::Stream,
    lost: Arc<AtomicBool>,
    pub rate: u32,
}

impl Microphone {
    /// Unplugged, or its format changed: no more audio will come, and it has to be opened again.
    pub fn lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
    }
}

/// Starts the default microphone, which stops when dropped. Raw mono blocks go to `tx`.
pub fn open(tx: Sender<Vec<f32>>) -> Result<Microphone, String> {
    let device = cpal::default_host().default_input_device().ok_or("No microphone found.")?;
    let supported = device.default_input_config().map_err(|e| format!("Couldn't use the microphone: {e}"))?;
    let config: cpal::StreamConfig = supported.into();
    let (rate, channels) = (config.sample_rate, config.channels.max(1) as usize);
    let lost = Arc::new(AtomicBool::new(false));
    let flag = lost.clone();
    let stream = device
        .build_input_stream(
            config,
            move |data: &[f32], _: &_| {
                let mono = data.chunks_exact(channels).map(|f| f.iter().sum::<f32>() / channels as f32).collect();
                let _ = tx.send(mono);
            },
            move |e| {
                eprintln!("microphone: {e}");
                if matches!(e.kind(), cpal::ErrorKind::DeviceNotAvailable | cpal::ErrorKind::StreamInvalidated) {
                    flag.store(true, Ordering::Relaxed);
                }
            },
            None,
        )
        .map_err(|e| format!("Couldn't use the microphone: {e}"))?;
    stream.play().map_err(|e| format!("Couldn't start the microphone: {e}"))?;
    Ok(Microphone { _stream: stream, lost, rate })
}

/// Streaming windowed-sinc resampler to 16 kHz.
pub struct Resampler {
    step: f64,
    half: f64,
    cutoff: f64,
    pos: f64,
    buf: Vec<f32>,
}

impl Resampler {
    pub fn new(rate: u32) -> Self {
        let step = rate as f64 / tinyasr::SAMPLE_RATE as f64;
        let half = 16.0 * step.max(1.0);
        // The leading zeros give the first output sample a full window.
        Resampler { step, half, cutoff: 0.94 / step.max(1.0), pos: half, buf: vec![0.0; half as usize] }
    }

    pub fn push(&mut self, x: &[f32]) -> Vec<f32> {
        if self.step == 1.0 {
            return x.to_vec();
        }
        self.buf.extend_from_slice(x);
        let mut out = Vec::with_capacity((x.len() as f64 / self.step) as usize + 1);
        while self.pos + self.half + 1.0 < self.buf.len() as f64 {
            let (a, b) = ((self.pos - self.half).ceil().max(0.0) as usize, (self.pos + self.half).floor() as usize);
            let mut sum = 0.0;
            for (i, &v) in self.buf[a..=b].iter().enumerate() {
                let t = (a + i) as f64 - self.pos;
                let s = std::f64::consts::PI * t * self.cutoff;
                let sinc = if s.abs() < 1e-9 { 1.0 } else { s.sin() / s };
                let window = 0.5 + 0.5 * (std::f64::consts::PI * t / self.half).cos();
                sum += v as f64 * sinc * window * self.cutoff;
            }
            out.push(sum as f32);
            self.pos += self.step;
        }
        let drop = (self.pos - self.half).floor().max(0.0) as usize;
        self.buf.drain(..drop);
        self.pos -= drop as f64;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    fn tone(rate: u32, hz: f32) -> Vec<f32> {
        let x: Vec<f32> = (0..rate).map(|i| (i as f32 / rate as f32 * hz * std::f32::consts::TAU).sin()).collect();
        let mut r = Resampler::new(rate);
        x.chunks(511).flat_map(|c| r.push(c)).collect()
    }

    #[test]
    fn keeps_speech_and_rejects_aliases() {
        for rate in [48_000, 44_100, 24_000, 8_000] {
            let y = tone(rate, 1000.0);
            assert!((15_900..=16_000).contains(&y.len()), "{rate}: {}", y.len());
            assert!((rms(&y[500..]) - 0.707).abs() < 0.01, "{rate}: {}", rms(&y[500..]));
        }
        assert!(rms(&tone(48_000, 12_000.0)[500..]) < 0.01);
    }
}
