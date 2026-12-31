const $ = (id) => document.getElementById(id);
const pill = $("pill"), bars = [...document.querySelectorAll("#meter i")];
const shape = [0.5, 0.85, 1, 0.75, 0.45];
const spoken = { starting: "Starting", listening: "Listening", working: "Finishing" };
let target = 0, level = 0, frame = 0;

// The bars rise quickly and fall gently, at the screen's own frame rate.
function draw(t) {
  level += (target - level) * (target > level ? 0.45 : 0.12);
  bars.forEach((b, i) => {
    const sway = 0.8 + 0.2 * Math.sin(t / 110 + i * 1.7);
    b.style.transform = `scaleY(${Math.max(0.17, level * shape[i] * sway)})`;
  });
  frame = target > 0 || level > 0.01 ? requestAnimationFrame(draw) : 0;
}

window.__TAURI__.event.listen("dictation", ({ payload: d }) => {
  if (d.state === "idle") { target = 0; return; }
  if (pill.dataset.state !== d.state || d.text) {
    pill.dataset.state = d.state;
    pill.ariaLabel = spoken[d.state] ?? "";
    $("text").textContent = d.text || "";
  }
  target = Math.min(1, Math.sqrt(d.level || 0) * 1.4);
  if (!frame) frame = requestAnimationFrame(draw);
});
