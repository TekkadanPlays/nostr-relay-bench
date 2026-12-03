// Boots the pure-Rust Anthos WebGPU/WebGL benchmark dashboard onto a fullscreen canvas.

function hasGpu() {
  if (navigator.gpu) return true;
  try {
    return Boolean(document.createElement("canvas").getContext("webgl2"));
  } catch (_) {
    return false;
  }
}

function fail(title, detail) {
  const s = document.getElementById("splash");
  if (!s) return;
  s.innerHTML = "";
  const box = document.createElement("div");
  box.style.cssText =
    "max-width:440px;padding:24px;border-radius:10px;border:1px solid #27272a;background:#111114;" +
    "display:flex;flex-direction:column;gap:8px;font-size:13px;line-height:1.5;color:#a1a1aa;";
  const h = document.createElement("div");
  h.style.cssText = "font-size:15px;font-weight:600;color:#fafafa;";
  h.textContent = title;
  const p = document.createElement("div");
  p.textContent = detail;
  box.append(h, p);
  s.appendChild(box);
}

function installCanvasObserver() {
  let adopted = false;
  const adopt = () => {
    if (adopted) return;
    const canvas = document.querySelector("canvas");
    if (!canvas) return;
    Object.assign(canvas.style, {
      position: "fixed",
      inset: "0",
      width: "100%",
      height: "100%",
      display: "block",
      zIndex: "1",
      outline: "none",
      touchAction: "none",
    });
    canvas.setAttribute("aria-label", "Nostr relay bench scoreboard rendered with Anthos on GPUI");
    adopted = true;
    observer.disconnect();
    const s = document.getElementById("splash");
    if (s) {
      s.style.opacity = "0";
      setTimeout(() => s.remove(), 350);
    }
  };
  const observer = new MutationObserver(adopt);
  observer.observe(document.body, { childList: true, subtree: true });
  return adopt;
}

async function fetchText(url, fallback) {
  try {
    const resp = await fetch(url, { cache: "no-cache" });
    if (!resp.ok) return fallback;
    return await resp.text();
  } catch (_) {
    return fallback;
  }
}

async function start() {
  if (!hasGpu()) {
    fail(
      "WebGPU or WebGL2 required",
      "Enable hardware acceleration or use a modern browser with WebGPU or WebGL2 support."
    );
    return;
  }

  const adopt = installCanvasObserver();
  try {
    const [mod, wasmBuf, resultsJson, changesJson, metaJson] = await Promise.all([
      import("./pkg/relay_bench_ui.js"),
      fetch("./pkg/relay_bench_ui_bg.wasm", { cache: "no-cache" }).then((r) => {
        if (!r.ok) throw new Error(`wasm: HTTP ${r.status}`);
        return r.arrayBuffer();
      }),
      fetchText("./data/results.json", '{"runs":[]}'),
      fetchText("./data/changes.json", '{"runs":[]}'),
      fetchText("./data/meta.json", '{"benched":{},"catalog":[]}'),
    ]);
    await mod.default({ module_or_path: wasmBuf });
    mod.boot_bench_ui(resultsJson, changesJson, metaJson, window.location.hash || "");
    adopt();
  } catch (err) {
    console.error("Failed booting Anthos bench UI:", err);
    fail("Failed to initialize WebGPU UI", String(err));
  }
}

start();
