"""Speaks every line of script.json with Kokoro-82M (Apache-2.0) and writes timeline.json.
usage: voice.py script.json|viral.json OUT_DIR"""
import hashlib, json, re, sys
from pathlib import Path
import numpy as np, soundfile as sf

SR = 24000
script, out = json.loads(Path(sys.argv[1]).read_text()), Path(sys.argv[2])
cache = out / "lines"
cache.mkdir(parents=True, exist_ok=True)
name = script.get("name") or json.loads((Path(sys.argv[1]).parent / "script.json").read_text())["name"]
spoken = re.sub(r"(?<=[a-z])(?=[A-Z])", " ", name)  # "TinyDictate" is read as "Tiny Dictate"
pipes = {}


def pipeline(voice):
    from kokoro import KPipeline
    lang = voice[0]
    if lang not in pipes:
        model = next(iter(pipes.values())).model if pipes else True
        pipes[lang] = KPipeline(lang_code=lang, repo_id="hexgrad/Kokoro-82M", model=model)
    return pipes[lang]


def speak(text, voice, speed):
    key = hashlib.sha1(f"v2|{text}|{voice}|{speed}".encode()).hexdigest()[:16]
    wav, meta = cache / f"{key}.wav", cache / f"{key}.json"
    if wav.exists() and meta.exists():
        return sf.read(wav)[0], json.loads(meta.read_text())
    chunks, words, at = [], [], 0.0
    for r in pipeline(voice)(text, voice=voice, speed=speed):
        a = r.audio.numpy()
        for t in r.tokens or []:
            if t.start_ts is not None and re.search(r"\w", t.text):
                words.append([t.text, at + t.start_ts, at + (t.end_ts or t.start_ts)])
        chunks.append(a)
        at += len(a) / SR
    x = np.concatenate(chunks)
    env = np.convolve(np.abs(x), np.ones(240) / 240, "same")
    loud = np.flatnonzero(env > 0.006 * 1.0)
    a, b = max(0, loud[0] - 480), min(len(x), loud[-1] + 1900)
    x = x[a:b].copy()
    x[:240] *= np.linspace(0, 1, 240)
    x[-900:] *= np.linspace(1, 0, 900)
    dur = len(x) / SR
    words = [[w, max(0, s - a / SR), min(dur, e - a / SR)] for w, s, e in words]
    if not words:  # no timings outside English: share the time out by word length
        parts = [p for p in text.split() if re.search(r"\w", p)]
        total, acc = sum(len(p) + 1 for p in parts), 0
        for p in parts:
            n = len(p) + 1
            words.append([p, acc / total * dur, (acc + n) / total * dur])
            acc += n
    sf.write(wav, x, SR, subtype="PCM_16")
    meta.write_text(json.dumps(words))
    return x, words


t, lines = 0.0, {}
step = 60 / script["bpm"] / 4 if "bpm" in script else 0  # lines may start on a sixteenth note
for l in script["lines"]:
    x, words = speak(l["text"].replace("{name}", spoken), script["voices"][l["voice"]], l.get("speed", 1.0))
    x = x * (10 ** (-20 / 20) / np.sqrt(np.mean(x[np.abs(x) > 0.01] ** 2)))  # same loudness for every line
    sf.write(out / f"{l['id']}.wav", np.clip(x, -1, 1), SR, subtype="PCM_16")
    t = l["at"] if "at" in l else t + l["gap"]
    if step and "at" not in l: t = np.ceil(t / step - 0.1) * step
    lines[l["id"]] = dict(start=round(t, 3), end=round(t + len(x) / SR, 3), text=l["text"].replace("{name}", name),
                          words=[[w, round(t + s, 3), round(t + e, 3)] for w, s, e in words])
    t += len(x) / SR
total = np.ceil((t + script.get("tail", 0)) * 30) / 30
if step: total = np.ceil(t / (step * 8)) * step * 8  # end on a half bar

(out / "timeline.json").write_text(json.dumps(dict(name=name, duration=float(total), **({"bpm": script["bpm"]} if step else {}), lines=lines), ensure_ascii=False, indent=1))
print(f"{name}: {total:.2f}s")
