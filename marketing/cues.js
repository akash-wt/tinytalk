// Every moment in the film, worked out from the real length of the voice lines.
globalThis.makeCues = ({ lines: L, duration }) => {
  const w = (id, word) => (L[id].words.find(([x]) => x.toLowerCase().startsWith(word)) ?? [0, L[id].start])[1];
  const c = { end: duration };
  c.type = [0.12, 0.27, 0.39, 0.55, 0.72, 0.84, 1.02, 1.3, 1.52, 1.68, 1.9]; // "Hi Sam," then "Sorr"
  c.press = L.sayit.start - 0.02;
  c.release = w("letgo", "go");
  c.land = w("letgo", "typed") - 0.05;
  c.name = L.name.start - 0.5;
  c.hold = L.how.start + 0.05;
  c.holdEnd = w("how", "or") - 0.18;
  c.tap1 = w("how", "tap") + 0.08;
  c.tap2 = L.how.words.filter(([x]) => x === "tap")[1][1] + 0.08;
  c.apps = L.apps.start - 0.45;
  c.appLand = [w("app1", "email") + 0.05, w("app2", "notes") + 0.05, w("app3", "chats") + 0.05];
  c.langs = L.langs.start - 0.5;
  c.three = [w("langs", "english"), w("langs", "russian"), w("langs", "ukrainian")];
  c.count = w("langs", "seventy");
  c.click = L.hindi.start - 1.3;
  c.hindi = L.hindi.start - 0.5;
  c.mac = L.mac.start - 0.5;
  c.offline = w("mac", "even") + 0.1;
  c.never = L.never.start;
  c.free = L.free.start - 0.5;
  c.open = w("free", "free");
  c.github = L.github.start;
  // [time, sound]
  c.sfx = [
    ...c.type.map((t) => [t, "type"]),
    [c.press, "down"], [c.release, "up"], [c.land, "land"],
    [c.hold, "down"], [c.holdEnd, "up"], [c.tap1, "down"], [c.tap1 + 0.11, "up"], [c.tap2, "down"], [c.tap2 + 0.11, "up"],
    ...c.appLand.map((t) => [t, "land"]),
    [c.click, "type"], [c.offline, "type"], [c.github + 0.1, "land"],
  ];
  return c;
};
