const $ = (id) => document.getElementById(id);
const pill = $("pill"), key = $("key"), cap = $("cap"), tongue = $("tongue"), canvas = $("waves");
const mouths = document.querySelectorAll(".mouth"), ctx = canvas.getContext("2d");
const spoken = { starting: "Starting", listening: "Listening", working: "Finishing" };
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const W = 96, H = 40;
// Ribbons from back to front: colours, waves across, speed, height.
const ribbons = [
  { from: "#ffd23f", to: "#ff9a2e", waves: 1.15, speed: 2.1, height: 1 },
  { from: "#ff9a2e", to: "#ff3f6c", waves: 1.6, speed: -2.9, height: .82 },
  { from: "#ff5a3d", to: "#d62bd0", waves: 2.1, speed: 3.8, height: .6 },
];
let state = "", heard = 0, loudest = 0.05, level = 0, mouth = 0, busy = 0, phase = 0, last = 0, frame = 0;

function setMouth(open) {
  const bottom = 455 + 165 * open, corner = 412 + 122 * open;
  const d = `M330 392C330 362 352 350 380 357 466 376 558 376 644 357 672 350 694 362 694 392 694 ${corner} 618 ${bottom} 512 ${bottom} 406 ${bottom} 330 ${corner} 330 392Z`;
  mouths.forEach((m) => m.setAttribute("d", d));
  tongue.setAttribute("cy", 500 + 125 * open);
}

function drawWaves(t) {
  const k = devicePixelRatio || 1;
  if (canvas.width !== W * k) [canvas.width, canvas.height] = [W * k, H * k];
  ctx.setTransform(k, 0, 0, k, 0, 0);
  ctx.clearRect(0, 0, W, H);
  ctx.globalCompositeOperation = "multiply";
  ribbons.forEach((r, n) => {
    const fill = ctx.createLinearGradient(0, 0, W, 0);
    fill.addColorStop(0, r.from);
    fill.addColorStop(1, r.to);
    ctx.fillStyle = fill;
    ctx.globalAlpha = .8;
    ctx.beginPath();
    for (const side of [1, -1]) {
      for (let i = 0; i <= W; i += 2) {
        const x = side > 0 ? i : W - i, u = x / W;
        const ends = Math.sin(Math.PI * u) ** 1.6;
        const talk = level * r.height * 13 * Math.sin(2 * Math.PI * r.waves * u + phase * r.speed + n);
        // Finishing: a bump runs through a thin line, over and over.
        const run = busy * 9 * Math.exp(-(((u - ((t / 900 + n * .06) % 1.4) + .2) / .11) ** 2));
        const thick = 1.1 + ends * (level * 5 * (1.2 - r.height * .5) + .5) + run;
        ctx.lineTo(x, H / 2 + ends * talk * (1 - busy) + side * thick * Math.min(1, ends * 4));
      }
    }
    ctx.fill();
  });
}

function draw(t) {
  const dt = Math.min(.05, (t - last) / 1000 || 0);
  last = t;
  const ease = (from, to, speed) => from + (to - from) * (1 - Math.exp(-dt * speed));
  const live = state === "listening";
  // Quiet microphones move it as much as loud ones; room noise alone doesn't.
  loudest = Math.max(.05, heard, loudest * (1 - dt * .12));
  const voice = live && heard > .006 ? Math.min(1, (heard / loudest) ** .6) : 0;
  const breath = live ? .1 + .05 * Math.sin(t / 520) : .04;
  level = ease(level, Math.max(voice, breath), voice > level ? 22 : 7);
  mouth = ease(mouth, state === "working" ? .25 : live ? Math.max(voice, .22) : .35, voice > mouth ? 34 : 15);
  busy = ease(busy, state === "working" ? 1 : 0, 10);
  phase += dt * (1.1 + level * 1.7);
  setMouth(mouth);
  if (!calm.matches) {
    // The key is pressed down by each syllable and sways a little.
    cap.style.transform = `translateY(${(mouth * 30).toFixed(1)}px)`;
    key.style.transform = `rotate(${(Math.sin(t / 340) * (1.5 + level * 5)).toFixed(2)}deg) scale(${(1 + level * .07).toFixed(3)})`;
  }
  drawWaves(t);
  frame = state ? requestAnimationFrame(draw) : 0;
}

window.__TAURI__.event.listen("dictation", ({ payload: d }) => {
  heard = d.level || 0;
  if (d.state === "idle") {
    pill.className = "out";
    setTimeout(() => { if (pill.className === "out") state = ""; }, 250);
    return;
  }
  if (d.state !== state || d.text) {
    if (!state || pill.className === "out" || d.state === "starting") {
      pill.className = "";
      void pill.offsetWidth; // so that the entrance plays again
      pill.className = "in";
      level = 0;
    }
    state = pill.dataset.state = d.state;
    pill.ariaLabel = spoken[d.state] ?? "";
    $("text").textContent = d.text || "";
  }
  if (!frame) frame = requestAnimationFrame(draw);
});
setMouth(.3);
