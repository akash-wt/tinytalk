"""Mixes the voice, key clicks and a quiet music bed, all made here. usage: sound.py BUILD_DIR"""
import json, sys
from pathlib import Path
import numpy as np, soundfile as sf
from scipy.signal import butter, fftconvolve, resample_poly, sosfilt

SR = 48000
out = Path(sys.argv[1])
tl, cues = json.loads((out / "timeline.json").read_text()), json.loads((out / "cues.json").read_text())
N = int(tl["duration"] * SR)
rng = np.random.default_rng(7)
filt = lambda x, kind, f, order=2: sosfilt(butter(order, f, kind, fs=SR, output="sos"), x, axis=0)


def add(bus, x, t, gain=1.0, pan=0.0):
    i = int(t * SR)
    if i >= N: return
    x = x[: N - i] * gain
    bus[i : i + len(x), 0] += x * np.cos((pan + 1) * np.pi / 4) * 1.414
    bus[i : i + len(x), 1] += x * np.sin((pan + 1) * np.pi / 4) * 1.414


# --- voice, plus the loudness curves the on-screen meter follows ---
voice, levels = np.zeros((N, 2)), {}
for k, l in tl["lines"].items():
    x, sr = sf.read(out / f"{k}.wav")
    hop = sr // 30
    levels[k] = [round(float(np.sqrt(np.mean(x[i : i + hop] ** 2))), 4) for i in range(0, len(x), hop)]
    x = filt(resample_poly(x, SR // sr, 1), "highpass", 70)
    add(voice, x, l["start"])
(out / "levels.json").write_text(json.dumps(levels))


# --- clicks: a short tick on top of a soft thud ---
def click(tick, thud, ms):
    n = int(SR * 0.12); t = np.arange(n) / SR
    noise = filt(rng.standard_normal(n), "bandpass", [1500, 6500]) * np.exp(-t / (ms / 1000))
    return noise * tick + np.sin(2 * np.pi * (thud * t + 2.5 * (1 - np.exp(-t / 0.01)))) * np.exp(-t / 0.022) * 0.5


def land():
    n = int(SR * 0.5); t = np.arange(n) / SR
    return sum(np.sin(2 * np.pi * f * t) * a * np.exp(-t / d) for f, a, d in [(880, .5, .09), (1318.5, .32, .14), (1760, .12, .06)]) * np.minimum(1, t / .003)


fx = np.zeros((N, 2))
for t, kind in cues["sfx"]:
    if kind == "type": add(fx, click(.5, 190, 3), t, .10 * rng.uniform(.75, 1.1), rng.uniform(-.3, .3))
    if kind == "down": add(fx, click(.6, 120, 5), t, .30)
    if kind == "up": add(fx, click(.5, 170, 3.5), t, .18)
    if kind == "land": add(fx, land(), t, .055)

# --- music: warm chords and a slow plucked line, D major, 88 bpm ---
beat = 60 / 88
hz = lambda m: 440 * 2 ** ((m - 69) / 12)
music = np.zeros((N, 2))
chords = [(38, [57, 61, 64, 66]), (35, [54, 57, 62, 66]), (31, [55, 59, 62, 66]), (33, [57, 59, 64, 69])]
bar = 4 * beat


def pad(m, dur):
    n = int(SR * dur); t = np.arange(n) / SR
    env = np.minimum(1, t / 0.9) * np.minimum(1, (dur - t) / 1.1)
    return sum(np.sin(2 * np.pi * hz(m) * d * t + p) + .28 * np.sin(4 * np.pi * hz(m) * d * t + p) for d, p in [(1, 0), (1.0035, 1.3), (.9968, 2.1)]) * env


def pluck(m, dur=1.6):
    n = int(SR * dur); t = np.arange(n) / SR; f = hz(m)
    return (np.sin(2 * np.pi * f * t) * np.exp(-t / .42) + .3 * np.sin(4 * np.pi * f * t) * np.exp(-t / .16) + .1 * np.sin(8 * np.pi * f * t) * np.exp(-t / .05)) * np.minimum(1, t / .004)


b, t = 0, 0.0
while t < tl["duration"]:
    root, notes = chords[b % 4]
    for i, m in enumerate(notes): add(music, pad(m, bar + 1.0), t, .030, (i - 1.5) * .4)
    add(music, pad(root, bar + .6), t, .045)
    if b >= 1:
        for s, i in [(0, 0), (1.5, 2), (2, 3), (3, 1), (3.5, 2)] if b % 2 else [(0, 1), (1, 2), (2.5, 3), (3, 2)]:
            add(music, pluck(notes[i] + 12), t + s * beat + rng.uniform(0, .008), .07 * rng.uniform(.8, 1), rng.uniform(-.5, .5))
    b += 1; t += bar
music = filt(music, "lowpass", 3200)
rt = np.arange(int(SR * 1.8)) / SR
for c in range(2):
    ir = filt(rng.standard_normal(len(rt)), "lowpass", 4000) * np.exp(-rt / .45)
    music[:, c] += fftconvolve(music[:, c], ir / np.sqrt(np.sum(ir ** 2)))[:N] * .35
fade = np.minimum(1, np.arange(N) / (SR * 1.2)) * np.minimum(1, np.arange(N)[::-1] / (SR * 1.8))
# dip under the voice
env = np.abs(voice).max(axis=1)[::480]
env = np.minimum(1, np.convolve(env, np.ones(50) / 50, "same") / .04)
music *= (fade * (1 - .45 * np.interp(np.arange(N), np.arange(len(env)) * 480, env)))[:, None]
speech = np.sqrt(np.mean(voice[np.abs(voice).max(axis=1) > .02] ** 2))
music *= speech * 10 ** (-19 / 20) / np.sqrt(np.mean(music ** 2))
for n, x in [("voice", voice), ("music", music), ("fx", fx)]: print(f"{n}: rms {20 * np.log10(np.sqrt(np.mean(x ** 2))):.1f} dB, peak {np.abs(x).max():.2f}")
sf.write(out / "mix.wav", (voice + music + fx) * .6, SR, subtype="FLOAT")
