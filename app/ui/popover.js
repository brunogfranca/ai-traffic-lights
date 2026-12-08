// Popover glue: receives the engine's view, renders it, sizes the window to fit.
import { render } from "./view.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const pop = document.getElementById("pop");
let latest = null;

document.documentElement.dataset.os = navigator.userAgent.includes("Mac") ? "mac" : "win";
invoke("os_style").then((s) => { if (s) document.documentElement.dataset.os = s; });

function draw() {
  if (!latest) return;
  const focused = document.activeElement?.id; // keyboard users keep their place
  pop.innerHTML = render(latest, Date.now());
  if (focused) document.getElementById(focused)?.focus();
  document.getElementById("dismiss")?.addEventListener("click", () => invoke("dismiss_all"));
  document.getElementById("gear")?.addEventListener("click", () => invoke("open_settings"));
  invoke("resize", { height: Math.ceil(pop.getBoundingClientRect().height) });
}

// Focus ring only for keyboard users: macOS WebKit shows it for focus restored by
// code too (it lit "Dismiss all" every time the popover opened).
document.addEventListener("keydown", (e) => { if (e.key === "Tab") document.documentElement.dataset.kbd = "1"; });
document.addEventListener("pointerdown", () => { delete document.documentElement.dataset.kbd; });
// Hidden = closed: nothing should come back focused when it reopens.
window.addEventListener("blur", () => { document.activeElement?.blur(); delete document.documentElement.dataset.kbd; });

// The app pushes a view when sessions change, when the popover opens and when the
// light's status changes, so the page never polls (a redraw would eat clicks).
let pushed = false;
listen("view", (e) => { pushed = true; latest = e.payload; draw(); });
invoke("current_view").then((v) => { if (v && !pushed) { latest = v; draw(); } });
document.fonts.ready.then(draw); // re-measure once Space Grotesk is in
setInterval(draw, 30_000); // keep "12 min" fresh
