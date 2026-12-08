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
  pop.innerHTML = render(latest, Date.now());
  document.getElementById("dismiss")?.addEventListener("click", () => invoke("dismiss_all"));
  document.getElementById("gear")?.addEventListener("click", () => invoke("open_settings"));
  invoke("resize", { height: Math.ceil(pop.getBoundingClientRect().height) });
}

listen("view", (e) => { latest = e.payload; draw(); });
invoke("current_view").then((v) => { if (v) { latest = v; draw(); } });
setInterval(draw, 30_000); // keep "12 min" fresh
