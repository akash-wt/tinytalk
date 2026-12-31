"""Mixes the TinyTalk film: voices, key sounds and a bouncy marimba tune, all synthesised here.
Everything that rings past the end wraps round to the start, so the sound loops too. usage: tinytalk_sound.py BUILD_DIR"""
import json, sys
from pathlib import Path
import numpy as np, soundfile as sf
from scipy.signal import butter, resample_poly, sosfilt

SR = 48000
out = Path(sys.argv[1])
tl, cues = json.loads((out / "timeline.json").read_text()), json.loads((out / "cues.json").read_text())
N, beat = round(tl["duration"] * SR), 60 / tl["bpm"]
rng = np.random.default_rng(5)
filt = lambda x, kind, f, order=2: sosfilt(butter(order, f, kind, fs=SR, output="sos"), x, axis=0)
secs = lambda d: np.arange(int(SR * d)) / SR
hz = lambda m: 440 * 2 ** ((m - 69) / 12)
tone = lambda t, f: np.sin(2 * np.pi * f * t)
hiss = lambda t, band, fade: filt(rng.standard_normal(len(t)), "bandpass", band) * np.exp(-t / fade)
sweep = lambda t, a, b, k: np.sin(2 * np.pi * (b * t + (a - b) * (1 - np.exp(-k * t)) / k))


def add(bus, x, t, gain=1.0, pan=0.0):
    i = (int(t * SR) + np.arange(len(x))) % N
    np.add.at(bus[:, 0], i, x * gain * np.cos((pan + 1) * np.pi / 4) * 1.414)
    np.add.at(bus[:, 1], i, x * gain * np.sin((pan + 1) * np.pi / 4) * 1.414)


# --- voices, and the loudness curves the pictures follow ---
voice, levels = np.zeros((N, 2)), {}
for k, l in tl["lines"].items():
    x, sr = sf.read(out / f"{k}.wav")
    hop = sr // 30
    levels[k] = [round(float(np.sqrt(np.mean(x[i : i + hop] ** 2))), 4) for i in range(0, len(x), hop)]
    x = filt(resample_poly(x, SR // sr, 1), "highpass", 80)
    x *= .11 / np.sqrt(np.mean(x[np.abs(x) > .02] ** 2))  # every speaker equally loud
    add(voice, np.tanh(x * 1.5) / 1.5 + .1 * filt(x, "highpass", 4000), l["start"])
(out / "levels.json").write_text(json.dumps(levels))

# --- keys and movement ---
key = lambda thud, ms: (lambda t: .5 * hiss(t, [1400, 6000], ms / 1000) + .7 * tone(t, thud) * np.exp(-t / .024))(secs(.14))
thump = lambda d, a, b: (lambda t: np.tanh(1.6 * sweep(t, a, b, 24) * np.exp(-t / (d * .3))) + .4 * hiss(t, [200, 2600], .04))(secs(d))
def swish(d=.3):
    t = secs(d); p = t / d
    return (hiss(t, [350, 1400], 9) * (1 - p) + hiss(t, [1500, 6000], 9) * p) * np.sin(np.pi * p ** 1.4) ** 2
def rise(d):
    t = secs(d); p = t / d
    return hiss(t, [1500, 9000], 9) * p ** 2.5 * np.minimum(1, (d - t) / .01)
fx = np.zeros((N, 2))
for t, kind, *d in cues["sfx"]:
    side = rng.uniform(-.4, .4)
    if kind == "tap": add(fx, key(rng.uniform(190, 280), 4), t, .17, side)
    if kind == "down": add(fx, key(120, 7), t, .30)
    if kind == "up": add(fx, key(210, 4), t, .20)
    if kind == "land": add(fx, (lambda t: tone(t, hz(84)) * np.exp(-t / .06))(secs(.3)), t, .035)
    if kind == "on": add(fx, (lambda t: (tone(t, hz(77)) + tone(t, hz(84)) * (t > .07)) * np.exp(-t / .1))(secs(.5)), t, .04)
    if kind == "swish": add(fx, swish(), t, .16, side)
    if kind == "rise": add(fx, rise(d[0]), t, .13)
    if kind == "thump": add(fx, thump(.7, 180, 48), t, .30)
    if kind == "burst":
        add(fx, thump(.9, 220, 42), t, .30)
        for i in range(22): add(fx, key(rng.uniform(170, 420), 4), t + .02 + .5 * rng.random() ** 1.6, .10, rng.uniform(-.9, .9))
    if kind == "off": add(fx, (lambda t: sweep(t, 700, 180, 14) * np.exp(-t / .1))(secs(.5)), t, .10)
    if kind == "roll":
        for i in range(9): add(fx, (lambda t, f: tone(t, f) * np.exp(-t / .05))(secs(.25), hz([77, 79, 81, 84, 86, 89, 91, 93, 96][i])), t + i * d[0] / 9, .022, (i - 4) / 6)

# --- music: marimba, round bass, soft kick, finger snaps and a shaker (F, Dm, Bb, C) ---
tune = np.zeros((N, 2))
def bar(m):  # a marimba bar: the note, plus the overtones two octaves and a bit above
    t = secs(.7); f = hz(m)
    return (tone(t, f) * np.exp(-t / .16) + .28 * tone(t, 3.95 * f) * np.exp(-t / .035) + .08 * tone(t, 9.2 * f) * np.exp(-t / .012)) * np.minimum(1, t / .002)
bass = lambda m, d: (lambda t: np.tanh(1.5 * (tone(t, hz(m)) + .35 * tone(t, 2 * hz(m)))) * np.exp(-t / .22) * np.minimum(1, t / .004) * np.minimum(1, (d - t) / .02))(secs(d))
kick, snap, shake = thump(.3, 130, 48), (lambda t: hiss(t, [1500, 4200], .03) + .5 * hiss(t, [2000, 3000], .07))(secs(.25)), (lambda t: hiss(t, [6500, 14000], .02))(secs(.08))
chords = [(41, [65, 69, 72, 77]), (38, [65, 69, 74, 77]), (34, [65, 70, 74, 77]), (36, [64, 67, 72, 76])]
riff = [(0, 0), (.5, 2), (.75, 3), (1.25, 1), (1.75, 2), (2, 3), (2.5, 1), (3, 2), (3.25, 3), (3.75, 0)]
for b in range(round(tl["duration"] / beat)):
    root, notes = chords[(b // 4) % 4]
    if b % 2 == 0: add(tune, kick, b * beat, .42)
    else: add(tune, snap, b * beat, .30, .15)
    for q in range(4): add(tune, shake, (b + q / 4) * beat, [.03, .02, .07, .03][q], .4)
    for q, n in {0: [(0, 0), (.75, 0)], 1: [(.5, 12)], 2: [(0, 7)], 3: [(0, 0), (.5, 7)]}[b % 4]: add(tune, bass(root + n - (12 if root + n > 48 else 0), beat * .6), (b + q) * beat, .26)
    for q, i in riff:
        if int(q) == b % 4: add(tune, bar(notes[i]), (b + q % 1) * beat, .15, (i - 1.5) * .35); add(tune, bar(notes[i] + 12), (b + q % 1) * beat, .04, (1.5 - i) * .5)
at = np.arange(N) / SR
a, b = cues["quiet"]  # up in the air the tune goes muffled
under = np.clip(np.minimum((at - a) / .15, (b - at) / .15), 0, 1)[:, None]
tune = tune * (1 - under) + 1.3 * filt(np.vstack([tune, tune]), "lowpass", 420)[N:] * under
env = np.abs(voice).max(axis=1)[::480]
env = np.minimum(1, np.convolve(env, np.ones(16) / 16, "same") / .06)
tune *= (1 - .45 * np.interp(np.arange(N), np.arange(len(env)) * 480, env))[:, None]
speech = np.sqrt(np.mean(voice[np.abs(voice).max(axis=1) > .02] ** 2))
tune *= speech * 10 ** (-11.5 / 20) / np.sqrt(np.mean(tune ** 2))
fx *= .7
for n, x in [("voice", voice), ("music", tune), ("fx", fx)]: print(f"{n}: rms {20 * np.log10(np.sqrt(np.mean(x ** 2))):.1f} dB, peak {np.abs(x).max():.2f}")
sf.write(out / "mix.wav", (voice + tune + fx) * .5, SR, subtype="FLOAT")
