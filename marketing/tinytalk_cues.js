// Every moment of the TinyTalk film, worked out from the measured voice timings.
globalThis.makeCues = ({ lines: L, duration: D }) => {
  const w = (id, word) => (L[id].words.find(([x]) => x.toLowerCase().startsWith(word)) ?? [0, L[id].start])[1];
  const c = { end: D };
  c.burst = w("hook", "three") + 0.03; c.trio = w("hook", "keys") + 0.12;
  c.press = L.press.start + 0.08; c.pill = c.press + 0.3;
  // Each dictation: the window arrives, words land as they are spoken, the keys are let go.
  const talk = (id, lead, stay) => ({ id, from: L[id].start - lead, down: L[id].start - 0.12, up: L[id].end + 0.12, to: L[id].end + stay, words: L[id].words.map(([, a]) => a + 0.1) });
  c.mail = { ...talk("mail", 0.72, 0), down: c.press, up: L.live.end, to: L.live.end + 0.12 };
  c.redo = [L.live.start + 0.05, L.live.start + 0.3, w("live", "right"), L.live.end - 0.15]; // rub out the last sentence, then say it again up close
  c.notes = talk("notes", 0.38, 0.16); c.chat = talk("chat", 0.38, 0.16); c.code = talk("code", 0.38, 0.2);
  c.wall = c.code.to; // all four apps at once
  c.auto = L.auto.start - 0.12; c.select = w("auto", "languages"); c.tick = w("auto", "tick") + 0.02; c.guess = w("auto", "works");
  c.es = talk("es", 0.42, 0.18); c.hi = talk("hi", 0.4, 0.16);
  c.wall = L.any.start - 0.1; c.code.to = c.wall; c.auto = L.auto.start - 0.1; c.es.from = Math.max(c.es.from, L.auto.end + 0.02);
  c.many = L.many.start - 0.12; c.hi.to = c.many;
  c.wifi = L.wifi.start - 0.2; c.off = w("wifi", "wi") + 0.12;
  c.mac = L.mac.start - 0.1;
  c.name = L.name.start - 0.22; c.icon = c.name + 0.2; c.called = w("name", "tiny");
  c.tags = [w("free", "free"), w("free", "open"), w("free", "source")]; c.github = w("free", "github");
  c.loop = L.loop.start - 0.1;
  c.shakes = [[c.burst, 20], [c.trio, 16], [c.press, 9], [c.icon, 18], ...c.tags.map((t) => [t, 7]), [c.github, 9]];
  const seg = [c.notes, c.chat, c.code, c.es, c.hi];
  c.sfx = [
    [0.0, "tap"], [0.16, "tap"], [0.3, "tap"], [0.42, "tap"], [c.burst - 0.4, "rise", 0.4], [c.burst, "burst"], [c.trio, "thump"],
    [c.press, "down"], [c.pill, "on"], [c.mail.from, "swish"], [c.redo[0], "swish"], [c.mail.up, "up"],
    ...seg.flatMap((s) => [[s.from, "swish"], [s.from + 0.42, "land"], [s.down, "down"], [s.up, "up"]]),
    [c.wall, "swish"], [c.auto, "swish"], [c.select, "tap"], ...[0, 0.16, 0.32].map((d) => [c.tick + d, "tap"]), [c.guess, "roll", 0.5],
    [c.many, "roll", 0.45], [c.wifi, "swish"], [c.off, "off"], [c.mac, "swish"],
    [c.icon - 0.22, "rise", 0.22], [c.icon, "thump"], ...[...c.tags, c.github].map((t) => [t, "down"]),
    ...Array.from({ length: 14 }, (_, i) => [c.loop + 0.12 + i * ((D - c.loop - 0.3) / 14), "tap"]),
  ].map(([t, ...r]) => [((t % D) + D) % D, ...r]);
  c.quiet = [c.wifi, c.mac]; // the music goes muffled up in the air
  return c;
};
