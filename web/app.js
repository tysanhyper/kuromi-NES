const WIDTH = 256;
const HEIGHT = 240;
const FRAME_BYTES = WIDTH * HEIGHT * 4;
const FRAME_MS = 1000 / 60;

// Matches src/joypad.rs buttons::* bitmasks
const KEY_MAP = {
  KeyZ: 1 << 0,       // A
  KeyX: 1 << 1,       // B
  ShiftRight: 1 << 2, // Select
  ShiftLeft: 1 << 2,
  Enter: 1 << 3,      // Start
  ArrowUp: 1 << 4,    // Up
  KeyW: 1 << 4,
  ArrowDown: 1 << 5,  // Down
  KeyS: 1 << 5,
  ArrowLeft: 1 << 6,  // Left
  KeyA: 1 << 6,
  ArrowRight: 1 << 7, // Right
  KeyD: 1 << 7,
};

const canvas = document.getElementById("nesCanvas");
const ctx = canvas.getContext("2d");
const imageData = ctx.createImageData(WIDTH, HEIGHT);

const romNameEl = document.getElementById("romName");
const mapperBadgeEl = document.getElementById("mapperBadge");
const fpsCounterEl = document.getElementById("fpsCounter");
const romInputEl = document.getElementById("romInput");
const demoBtnEl = document.getElementById("demoBtn");
const dropZoneEl = document.getElementById("dropZone");

let wasm = null;
let frameCount = 0;
let lastFpsTime = performance.now();
let lastFrameTime = performance.now();
let accumulator = 0;

function updateTelemetry(name) {
  romNameEl.textContent = name;
  const mapper = wasm.nes_get_mapper();
  mapperBadgeEl.textContent = mapper >= 0 ? `Mapper ${mapper}` : "No ROM";
}

function loadRomBytes(bytes, name) {
  const ptr = wasm.nes_alloc(bytes.length);
  new Uint8Array(wasm.memory.buffer, ptr, bytes.length).set(bytes);
  const status = wasm.nes_load_rom(ptr, bytes.length);
  wasm.nes_free(ptr, bytes.length);

  if (status === 0) {
    updateTelemetry(name);
  } else if (status === -2) {
    alert("Unsupported mapper (KuroNES currently supports Mapper 0 NROM and Mapper 2 UxROM).");
  } else {
    alert("Invalid or truncated .nes ROM file.");
  }
}

function renderLoop(now) {
  const dt = Math.min(now - lastFrameTime, 100);
  lastFrameTime = now;
  accumulator += dt;

  if (wasm) {
    while (accumulator >= FRAME_MS) {
      const fbPtr = wasm.nes_step_frame();
      if (fbPtr !== 0) {
        const pixels = new Uint8ClampedArray(wasm.memory.buffer, fbPtr, FRAME_BYTES);
        imageData.data.set(pixels);
        ctx.putImageData(imageData, 0, 0);
      }
      frameCount += 1;
      accumulator -= FRAME_MS;
    }

    if (now - lastFpsTime >= 1000) {
      fpsCounterEl.textContent = `${frameCount} FPS`;
      frameCount = 0;
      lastFpsTime = now;
    }
  }
  requestAnimationFrame(renderLoop);
}

window.addEventListener("keydown", (e) => {
  const btn = KEY_MAP[e.code];
  if (btn !== undefined && wasm) {
    e.preventDefault();
    wasm.nes_set_button(btn, 1);
  }
});

window.addEventListener("keyup", (e) => {
  const btn = KEY_MAP[e.code];
  if (btn !== undefined && wasm) {
    e.preventDefault();
    wasm.nes_set_button(btn, 0);
  }
});

romInputEl.addEventListener("change", async (e) => {
  const file = e.target.files?.[0];
  if (!file || !wasm) return;
  const bytes = new Uint8Array(await file.arrayBuffer());
  loadRomBytes(bytes, file.name);
});

demoBtnEl.addEventListener("click", () => {
  if (!wasm) return;
  wasm.nes_load_demo();
  updateTelemetry("Demo ROM (6502)");
});

dropZoneEl.addEventListener("dragover", (e) => {
  e.preventDefault();
  dropZoneEl.classList.add("dragging");
});

dropZoneEl.addEventListener("dragleave", () => {
  dropZoneEl.classList.remove("dragging");
});

dropZoneEl.addEventListener("drop", async (e) => {
  e.preventDefault();
  dropZoneEl.classList.remove("dragging");
  const file = e.dataTransfer?.files?.[0];
  if (!file || !wasm) return;
  const bytes = new Uint8Array(await file.arrayBuffer());
  loadRomBytes(bytes, file.name);
});

async function init() {
  const { instance } = await WebAssembly.instantiateStreaming(fetch("kurones.wasm"));
  wasm = instance.exports;

  try {
    const res = await fetch("game.nes");
    if (res.ok) {
      const bytes = new Uint8Array(await res.arrayBuffer());
      loadRomBytes(bytes, "game.nes");
      requestAnimationFrame(renderLoop);
      return;
    }
  } catch {
    // Fall back to built-in demo ROM if game.nes is absent
  }

  wasm.nes_load_demo();
  updateTelemetry("Demo ROM (6502)");
  requestAnimationFrame(renderLoop);
}

init().catch((err) => {
  console.error("Failed to initialize KuroNES WASM:", err);
  romNameEl.textContent = "WASM Load Error (serve via HTTP)";
});
