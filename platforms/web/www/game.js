// VARM のページ。画面、キーとマウス、音、マップの読み込みを wasm につなぐ
const PIXELS = 1280 * 800; // canvas の画素の数の上限。広い窓には、ブラウザが広げて出す
const RATE = 48000;
// src/lib.rs のキーの番号の順
const KEYS = ["KeyW", "KeyS", "KeyD", "KeyA", "ArrowUp", "ArrowDown", "ArrowRight", "ArrowLeft", "Space", "KeyR", "KeyE", "KeyQ", "KeyF", "ShiftLeft", "Enter", "Escape", "Tab", "KeyZ", "KeyX",
  "Digit1", "Digit2", "Digit3", "Digit4", "Digit5", "Digit6", "Digit7", "Digit8", "Digit9", "BracketLeft", "BracketRight", "F3", "KeyG"];

const canvas = document.querySelector("canvas");
const context = canvas.getContext("2d", { alpha: false });
const [{ instance: { exports: wasm } }, maps] = await Promise.all([
  fetch("fps.wasm").then((response) => response.arrayBuffer()).then((bytes) => WebAssembly.instantiate(bytes)),
  fetch("maps.txt").then((response) => response.text()).then((text) => text.trim().split("\n")),
]);

// wasm のメモリに写す。受け取った関数が片付ける
function give(bytes) {
  const at = wasm.reserve(bytes.length);
  new Uint8Array(wasm.memory.buffer, at, bytes.length).set(bytes);
  return [at, bytes.length];
}

function fit() {
  const { clientWidth, clientHeight } = canvas;
  const scale = Math.min(devicePixelRatio, Math.sqrt(PIXELS / Math.max(clientWidth * clientHeight, 1)));
  return [clientWidth, clientHeight].map((size) => Math.max(Math.floor(size * scale / 4) * 4, 64));
}

let [width, height] = fit();
[canvas.width, canvas.height] = [width, height];
const web = wasm.open(...give(new TextEncoder().encode(maps.join("\n"))), navigator.language.startsWith("ja"), width, height);

// キー
let held = 0, pressed = 0, unlocked = -Infinity;
const locked = () => document.pointerLockElement === canvas;
addEventListener("keydown", (event) => {
  if (event.metaKey || event.ctrlKey || event.altKey) return;
  // チャットに打つ字。Backspace は 8
  if (event.key.length === 1 && event.key < "\x7f") wasm.typed(web, event.key.charCodeAt(0));
  if (event.key === "Backspace") {
    event.preventDefault();
    wasm.typed(web, 8);
  }
  const key = KEYS.indexOf(event.code);
  if (key < 0) return;
  event.preventDefault();
  // 固定を解く Esc は、解けたことの方で一時停止になる
  if (event.repeat || event.code === "Escape" && (locked() || event.timeStamp - unlocked < 300)) return;
  held |= 1 << key;
  pressed |= 1 << key;
});
addEventListener("keyup", (event) => {
  const key = KEYS.indexOf(event.code);
  if (key >= 0) held &= ~(1 << key);
  if (event.key === "Meta") held = 0; // macOS では、Command を押している間に離したキーが届かない
});
addEventListener("blur", () => { held = 0; down = aim = false; });

// マウス
let down = false, aim = false, ready = false, click = false, asking = false;
let moved = [0, 0], wheel = 0, pointer = [-1, -1];
const place = (event) => { pointer = [event.offsetX / canvas.clientWidth * width, event.offsetY / canvas.clientHeight * height]; };
canvas.addEventListener("pointermove", (event) => {
  if (locked()) {
    moved[0] += event.movementX;
    moved[1] += event.movementY;
  } else {
    place(event);
  }
});
canvas.addEventListener("pointerleave", () => { pointer = [-1, -1]; });
// 2 つ目からのボタンは pointerdown にならないので、mouse のイベントを使う
canvas.addEventListener("mousedown", (event) => {
  if (event.button === 2) aim = true;
  if (event.button !== 0) return;
  if (!locked()) place(event);
  down = click = true;
});
addEventListener("mouseup", (event) => {
  if (event.button === 0) down = false;
  if (event.button === 2) aim = false;
});
canvas.addEventListener("wheel", (event) => {
  event.preventDefault();
  if (locked()) wheel += Math.sign(event.deltaY);
}, { passive: false });
canvas.addEventListener("contextmenu", (event) => event.preventDefault());
document.addEventListener("pointerlockchange", () => {
  ready = false; // 固定したクリックを離すまでは撃たない
  moved = [0, 0];
  if (!locked()) unlocked = performance.now();
});

// 撃つ場面では、マウスを固定する
async function hold() {
  if (!wasm.aiming(web)) {
    if (locked()) document.exitPointerLock();
  } else if (!locked() && !asking && navigator.userActivation.isActive) {
    // Esc で解いた直後は断られるので、操作が有効な間は頼み直す
    asking = true;
    try {
      await canvas.requestPointerLock();
    } catch {}
    asking = false;
  }
}

// 音。次の枚までに途切れない分を、先に渡しておく
const audio = new AudioContext({ sampleRate: RATE });
let queued = 0; // ここまでの音を渡した
for (const name of ["keydown", "mousedown"]) addEventListener(name, () => { if (audio.state === "suspended") audio.resume(); });
function play(seconds) {
  if (audio.state !== "running") return;
  const now = Math.ceil(audio.currentTime * RATE);
  queued = Math.max(queued, now + 256);
  const frames = now + Math.round((seconds * 2 + 0.03) * RATE) - queued;
  if (frames <= 0) return;
  const at = wasm.sound(web, frames);
  if (at) {
    const samples = new Int16Array(wasm.memory.buffer, at, frames * 2);
    const buffer = audio.createBuffer(2, frames, RATE);
    for (const side of [0, 1]) {
      const out = buffer.getChannelData(side);
      for (let i = 0; i < frames; i++) out[i] = samples[i * 2 + side] / 32768;
    }
    const source = new AudioBufferSourceNode(audio, { buffer });
    source.connect(audio.destination);
    source.start(queued / RATE);
  }
  queued += frames;
}

// マップ。別のマップを頼まれたら、途中のものはやめる
let loading = new AbortController();
async function load(index) {
  loading.abort();
  const { signal } = loading = new AbortController();
  wasm.loading(web, 0);
  try {
    const response = await fetch(`maps/${maps[index]}.pack`, { signal });
    if (!response.ok) throw new Error(response.statusText);
    const size = Number(response.headers.get("Content-Length"));
    let done = 0;
    const count = new TransformStream({
      transform(chunk, controller) {
        done += chunk.length;
        if (size && !signal.aborted) wasm.loading(web, Math.min(Math.floor(done / size * 100), 100));
        controller.enqueue(chunk);
      },
    });
    const data = await new Response(response.body.pipeThrough(count).pipeThrough(new DecompressionStream("gzip"))).bytes();
    if (!signal.aborted) wasm.loaded(web, index, ...give(data));
  } catch (error) {
    if (signal.aborted) return;
    console.error(error);
    wasm.failed(web, index);
  }
}

let last = performance.now();
function frame(now) {
  requestAnimationFrame(frame);
  const seconds = Math.min(Math.max(now - last, 0) / 1000, 0.1);
  last = now;
  const size = fit();
  if (size[0] !== width || size[1] !== height) {
    [width, height] = size;
    [canvas.width, canvas.height] = [width, height];
    wasm.resize(web, width, height);
  }
  ready ||= locked() && !down;
  const start = performance.now();
  const ask = wasm.step(web, held, pressed, ready && locked() && (down || click), aim && locked(), click, locked(), ...moved, wheel, ...pointer, seconds);
  [pressed, click, moved, wheel] = [0, false, [0, 0], 0];
  if (ask >= 0) load(ask);
  hold(); // 固定が解けて一時停止になってから調べる
  canvas.style.cursor = wasm.aiming(web) ? "none" : "";
  play(seconds);
  const at = wasm.draw(web);
  if (!at) return;
  context.putImageData(new ImageData(new Uint8ClampedArray(wasm.memory.buffer, at, width * height * 4), width, height), 0, 0);
  wasm.spent(web, performance.now() - start);
}
requestAnimationFrame(frame);
