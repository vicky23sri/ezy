// Makes site/public/hero.mp4 from film.html.  Needs chromium and ffmpeg.
//   node render.mjs                 the whole film
//   node render.mjs stills 2 5 8    only pictures at those seconds, to check the design
import { spawn, execFileSync } from "node:child_process";
import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
const dir = mkdtempSync(tmpdir() + "/film-");
const chrome = spawn("chromium", ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${dir}/profile`, "about:blank"]);
const port = await new Promise((res, rej) => {
  chrome.stderr.on("data", d => { const m = /127\.0\.0\.1:(\d+)/.exec(d); if (m) res(m[1]); });
  setTimeout(() => rej(new Error("chromium did not start")), 15000);
});
const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const ws = new WebSocket(targets.find(t => t.type === "page").webSocketDebuggerUrl);
await new Promise(r => ws.onopen = r);
let id = 0; const wait = new Map();
ws.onmessage = e => { const m = JSON.parse(e.data); wait.get(m.id)?.(m.result); };
const send = (method, params = {}) => new Promise(r => { wait.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
await send("Emulation.setDeviceMetricsOverride", { width: 1920, height: 1080, deviceScaleFactor: 1, mobile: false });
await send("Page.enable");
await send("Page.navigate", { url: new URL("film.html", import.meta.url).href });
await new Promise(r => setTimeout(r, 1500));
const frame = async (t, file) => {
  await send("Runtime.evaluate", { expression: `render(${t})` });
  writeFileSync(file, Buffer.from((await send("Page.captureScreenshot")).data, "base64"));
};
const [mode, ...times] = process.argv.slice(2);
if (mode === "stills") {
  for (const t of times) await frame(+t, `still-${t}.png`);
} else {
  for (let i = 0; i < 16 * 30; i++) await frame(i / 30, `${dir}/${String(i).padStart(4, "0")}.png`);
  const out = new URL("../public/", import.meta.url).pathname;
  execFileSync("ffmpeg", ["-v", "error", "-y", "-framerate", "30", "-i", `${dir}/%04d.png`, "-c:v", "libx264", "-preset", "slow", "-crf", "26", "-pix_fmt", "yuv420p", "-movflags", "+faststart", out + "hero.mp4"]);
  // The picture shown while the video loads.
  execFileSync("ffmpeg", ["-v", "error", "-y", "-i", `${dir}/0372.png`, "-q:v", "4", out + "hero.jpg"]);
}
ws.close(); chrome.kill();
await new Promise(r => chrome.on("exit", r));
rmSync(dir, { recursive: true, force: true });
