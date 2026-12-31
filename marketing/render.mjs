// Captures a page frame by frame. usage: node render.mjs BUILD_DIR [seconds,seconds,... for test stills]
// PAGE, WIDTH, HEIGHT, SCALE pick the page and size; BLUR=n captures n moments per frame, to be averaged into motion blur.
import { spawn } from "node:child_process";
import { mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url)), build = process.argv[2], stills = process.argv[3]?.split(",").map(Number);
const { PAGE = "stage.html", WIDTH = 1920, HEIGHT = 1080, SCALE = 2, BLUR = 1, WORKERS = 5 } = process.env;
const FPS = 30;
const read = (...p) => readFileSync(join(...p), "utf8");
const TL = JSON.parse(read(build, "timeline.json"));
const ENV = JSON.parse(read(build, "levels.json"));
const PACKS = JSON.parse(read(here, "../src-tauri/packs.json")).packs;
const ICON = "data:image/svg+xml;base64," + readFileSync(join(here, "../design/icon.svg")).toString("base64");
const ICONSVG = read(here, "../design/icon.svg");
const times = stills ?? Array.from({ length: Math.round(TL.duration * FPS) * BLUR }, (_, i) => (Math.floor(i / BLUR) + (i % BLUR) / BLUR * 0.6) / FPS);
const dir = join(build, stills ? "stills" : "frames");
rmSync(dir, { recursive: true, force: true }); mkdirSync(dir, { recursive: true });

const chrome = spawn(process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  ["--headless=new", "--renderer-process-limit=4", `--user-data-dir=${join(build, "chrome")}`, "--remote-debugging-port=0", "--hide-scrollbars", "--no-first-run", "--allow-file-access-from-files", "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
const url = await new Promise((ok, no) => { let s = ""; chrome.stderr.on("data", (d) => { s += d; const m = s.match(/ws:\/\/\S+/); if (m) ok(m[0]); }); chrome.on("exit", () => no(new Error("Chrome did not start: " + s))); });
const ws = new WebSocket(url); await new Promise((ok) => (ws.onopen = ok));
let id = 0; const wait = new Map();
ws.onmessage = ({ data }) => { const m = JSON.parse(data), w = wait.get(m.id); if (w) { wait.delete(m.id); m.error ? w[1](new Error(m.error.message)) : w[0](m.result); } };
const send = (method, params = {}, sessionId) => new Promise((ok, no) => { wait.set(++id, [ok, no]); ws.send(JSON.stringify({ id, method, params, sessionId })); });

let next = 0, failed;
async function worker() {
  const { targetId } = await send("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
  const call = (m, p) => send(m, p, sessionId);
  const run = async (expression) => { const r = await call("Runtime.evaluate", { expression, awaitPromise: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text); };
  // Captured at twice the size and scaled down, so slow moves have no pixel steps.
  await call("Emulation.setDeviceMetricsOverride", { width: +WIDTH, height: +HEIGHT, deviceScaleFactor: +SCALE, mobile: false });
  await call("Page.enable");
  await call("Page.navigate", { url: pathToFileURL(join(here, PAGE)).href });
  await run(`new Promise((r) => { const f = () => window.init && document.readyState === "complete" ? r() : setTimeout(f, 20); f(); })`);
  await run(`Object.assign(window, ${JSON.stringify({ TL, ENV, PACKS, ICON, ICONSVG, STEP: stills ? 0 : 0.6 / FPS / BLUR })}); init().then(() => 1)`);
  const chunk = stills ? 1 : +BLUR; // a worker draws all moments of a frame, in order
  while (next < times.length) { const first = next; next += chunk; for (let i = first; i < Math.min(first + chunk, times.length); i++) {
    await run(`seek(${times[i]})`);
    const { data } = await call("Page.captureScreenshot", { format: "jpeg", quality: 98 });
    writeFileSync(join(dir, stills ? `${times[i].toFixed(2).padStart(5, "0")}.jpg` : `${String(i).padStart(5, "0")}.jpg`), Buffer.from(data, "base64"));
    if (!stills && i % (150 * BLUR) === 0) console.log(`frame ${i / BLUR} of ${times.length / BLUR}`);
  } }
}
try { await Promise.all(Array.from({ length: Math.min(+WORKERS, times.length) }, worker)); } catch (e) { failed = e; }
ws.close(); chrome.removeAllListeners("exit"); chrome.kill();
if (failed) { console.error(failed); process.exit(1); }
