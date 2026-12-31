const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
const progress = new Map();
const byName = (a, b) => a.name.localeCompare(b.name);
let state, view, shownError, later = false;

function el(tag, props = {}, ...children) {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...children);
  return e;
}

function fail(message) {
  $("error").textContent = message || "";
  $("error").hidden = !message;
  if (message && message !== shownError) scrollTo(0, 0);
  shownError = message;
}

async function act(command, args) {
  fail();
  try { await invoke(command, args); } catch (e) { fail(String(e)); }
  await refresh();
}

async function refresh() {
  state = await invoke("get_state");
  render();
}

function show(next) {
  if (view !== next) scrollTo(0, 0);
  view = next;
  for (const id of ["setup", "home", "languages", "permit"]) $(id).hidden = id !== view;
}

function render() {
  const mic = state.microphone === "granted";
  const left = !mic + !state.typing;
  document.querySelectorAll(".app").forEach((e) => { e.textContent = state.wanted ?? ""; });
  if (state.wanted) show("permit");
  else if (view !== "languages") show(left && !later && !state.shortcutError ? "setup" : "home");
  renderKeys();
  if (state.shortcutError) fail(`${state.shortcutError} Choose a different shortcut below.`);

  // Setup: one step is active at a time.
  const step = (id, done, now) => { $(id).className = `step ${done ? "done" : now ? "now" : "next"}`; };
  step("mic-step", mic, true);
  step("type-step", state.typing, mic);
  $("mic").textContent = state.microphone === "denied" ? "Open Settings" : "Allow";
  $("count").textContent = `${3 - left} of 3 done`;
  document.querySelectorAll(".steps i").forEach((bar, i) => bar.classList.toggle("on", i < 3 - left));

  $("resume").hidden = !left;
  $("resume").textContent = mic ? "Text will be copied, not typed. Finish setup" : "The microphone isn't allowed yet. Finish setup";

  const ready = state.packs.filter((p) => p.installed).flatMap((p) => p.languages).sort(byName);
  options($("language"), [["auto", "Auto"], ...ready.map((l) => [l.code, l.name])], state.language);
  $("auto").hidden = state.language !== "auto";
  const focusedChip = document.activeElement.dataset?.code;
  $("spoken").replaceChildren(...ready.map((l) => {
    const on = state.spoken.includes(l.code);
    const chip = el("button", { className: "chip", textContent: l.name, ariaPressed: String(on), onclick: () => act("set_spoken", { code: l.code, on: !on }) });
    chip.dataset.code = l.code;
    return chip;
  }));
  if (focusedChip) [...$("spoken").children].find((c) => c.dataset.code === focusedChip)?.focus();
  options($("shortcut"), state.shortcuts.map((s) => [s.id, s.label]), state.shortcut);
  $("autostart").checked = state.autostart;
  renderLanguages();
}

function options(select, items, value) {
  if (select === document.activeElement && select.options.length === items.length) { // don't close an open menu
    if (select.value !== value) select.value = value;
    return;
  }
  select.replaceChildren(...items.map(([v, label]) => el("option", { value: v, textContent: label })));
  select.value = value;
}

const KEYS = { Ctrl: ["⌃", "control"], Alt: ["⌥", "option"], Shift: ["⇧", "shift"], Space: ["", "space"] };
function renderKeys() {
  for (const box of document.querySelectorAll(".keys")) {
    if (box.dataset.id === state.shortcut) continue;
    box.dataset.id = state.shortcut;
    const names = state.shortcut.split("+");
    box.ariaLabel = `Shortcut: ${names.map((k) => KEYS[k]?.[1] ?? k).join(", ")}`;
    box.replaceChildren(...names.map((k) => {
      const [symbol, label] = KEYS[k] ?? ["", k];
      return el("div", { className: k === "Space" ? "key wide" : "key" }, el("b", { textContent: symbol }), label);
    }));
  }
}

function renderLanguages() {
  const all = state.packs.flatMap((pack) => pack.languages.map((l) => ({ ...l, pack }))).sort(byName);
  $("search").placeholder = `Search ${all.length} languages`;
  const plain = (s) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  const q = plain($("search").value.trim());
  const groups = [];
  if (q) {
    groups.push(["Results", all.filter((l) => plain(`${l.name} ${l.native}`).includes(q))]);
  } else {
    const here = all.filter((l) => l.pack.installed);
    const rest = all.filter((l) => !l.pack.installed);
    const base = (code) => code.split(/[-_]/)[0];
    const mine = state.preferred.map(base);
    const suggested = rest.filter((l) => l.pack.downloading || mine.includes(base(l.code)));
    groups.push(["On this Mac", here], ["Suggested for you", suggested], ["All languages", rest.filter((l) => !suggested.includes(l))]);
  }
  const nodes = groups.filter(([, langs]) => langs.length || q).flatMap(([title, langs]) => [
    el("div", { className: "group" }, el("h2", { textContent: title }),
      el("span", { textContent: !langs.length ? "No language matches" : title === "On this Mac" ? "" : "About 35 MB each" })),
    ...langs.map(languageRow),
  ]);
  const focused = $("list").contains(document.activeElement) && document.activeElement.ariaLabel;
  $("list").replaceChildren(...nodes);
  if (focused) [...$("list").querySelectorAll("button")].find((b) => b.ariaLabel === focused)?.focus();
}

function languageRow(l) {
  const { pack } = l;
  const others = pack.languages.filter((o) => o.code !== l.code).map((o) => o.name);
  const end = el("div", { className: "end" });
  const button = (text, run) => el("button", { className: "small", textContent: text, ariaLabel: `${text} ${l.name}`, onclick: run });
  if (pack.downloading) {
    const bar = el("progress", { max: 1, value: progress.get(pack.id) ?? 0, ariaLabel: `Downloading ${l.name}` });
    bar.dataset.pack = pack.id;
    end.append(bar, button("Cancel", () => invoke("cancel_download", { id: pack.id })));
  } else if (pack.bundled) {
    end.append("Included");
  } else if (pack.installed) {
    end.append(button("Remove", () => act("remove_pack", { id: pack.id })));
  } else {
    end.append(button("Download", () => act("download", { code: l.code })));
  }
  const note = others.length ? `${l.native} · with ${others.join(", ")}` : l.native;
  return el("div", { className: "lang" }, el("div", {}, l.name, el("small", { textContent: note })), end);
}

$("mic").onclick = () => act("allow_microphone");
$("type").onclick = () => act("allow_typing");
$("open-permit").onclick = () => act("allow_typing");
$("skip-permit").onclick = () => act("dismiss_wanted");
$("later").onclick = () => { later = true; render(); };
$("resume").onclick = () => { later = false; render(); };
$("add").onclick = () => { fail(); show("languages"); $("search").focus(); };
$("back").onclick = () => { fail(); $("search").value = ""; view = "home"; render(); };
$("search").oninput = renderLanguages;
$("language").onchange = (e) => act("set_language", { code: e.target.value });
$("shortcut").onchange = (e) => act("set_shortcut", { id: e.target.value });
$("autostart").onchange = (e) => act("set_autostart", { on: e.target.checked });

listen("dictation", ({ payload: d }) => {
  document.body.classList.toggle("live", d.state === "starting" || d.state === "listening");
});
// Dictating into our own window: delete some characters, then insert text.
listen("type", ({ payload: [erase, text] }) => {
  const box = $("try");
  if (document.activeElement !== box) return;
  const before = [...box.value.slice(0, box.selectionStart)];
  const start = before.slice(0, before.length - erase).join("").length;
  box.setRangeText(text, start, box.selectionEnd, "end");
});
listen("download", async ({ payload: d }) => {
  if (!d.done) {
    progress.set(d.id, d.progress);
    document.querySelectorAll("progress").forEach((b) => { if (b.dataset.pack === d.id) b.value = d.progress; });
    return;
  }
  progress.delete(d.id);
  await refresh();
  if (d.error) fail(d.error);
});

// Permissions are changed in System Settings, so look again when the user comes back.
window.addEventListener("focus", refresh);
setInterval(() => { if (state && (state.microphone !== "granted" || !state.typing || state.wanted) && view !== "languages") refresh(); }, 1500);
refresh();
