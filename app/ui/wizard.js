// Wizard glue: walks the steps, then saves settings and installs hooks.
import { initialState, steps, renderStep, setChoice, finish, glow, progress } from "./wizard-steps.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const stepEl = document.getElementById("step");
const back = document.getElementById("back");
const next = document.getElementById("next");
let env = null, state = null, index = 0, done = false, drawSeq = 0, shownLight = null;

// Focus ring only after Tab (see signal.css); nothing stays focused once the window hides.
document.addEventListener("keydown", (e) => { if (e.key === "Tab") document.documentElement.dataset.kbd = "1"; });
document.addEventListener("pointerdown", () => { delete document.documentElement.dataset.kbd; });
window.addEventListener("blur", () => { document.activeElement?.blur(); delete document.documentElement.dataset.kbd; });
invoke("os_style").then((s) => { if (s) document.documentElement.dataset.os = s; });

async function draw() {
  const list = steps(env, state);
  index = Math.min(index, list.length - 1);
  const id = list[index];
  const seq = ++drawSeq;
  const light = id === "light" ? await invoke("light_status") : "NotConnected";
  if (seq !== drawSeq) return; // a newer step was drawn meanwhile
  shownLight = id === "light" ? light : null;
  stepEl.innerHTML = renderStep(id, state, env, light);
  const p = progress(env, state, index);
  document.getElementById("bar").style.width = `${p.pct}%`;
  document.getElementById("count").textContent = p.label;
  document.getElementById("wiz").dataset.glow = glow(id);
  back.style.visibility = index === 0 ? "hidden" : "visible";
  next.textContent = index === list.length - 1 ? "Finish" : "Next";
}

// finishing: Finish pressed (hooks confirmed) or the window closed (only if past the Claude Code step).
async function complete(finishing) {
  if (done || !state) return invoke("hide_wizard");
  const confirmed = finishing || index > steps(env, state).indexOf("claude");
  try {
    const out = finish(state, await invoke("get_settings"), confirmed);
    await invoke("set_settings", { settings: out.settings });
    done = true;
    for (const id of out.installs) await invoke("hook_action", { id, action: "install" });
  } finally {
    await invoke("hide_wizard");
  }
}

stepEl.addEventListener("click", async (e) => {
  const b = e.target.closest("button");
  if (!b || b.disabled) return;
  if (b.dataset.choice) {
    state = setChoice(state, b.dataset.choice, b.getAttribute("aria-checked") !== "true");
    draw();
  } else if (b.dataset.copy) {
    try { await navigator.clipboard.writeText(b.dataset.copy); b.textContent = "Copied"; } catch { b.textContent = "Select and copy"; }
  } else if (b.id === "test-light") {
    invoke("test_light");
  }
});
back.addEventListener("click", () => { index -= 1; draw(); });
next.addEventListener("click", () => {
  if (index === steps(env, state).length - 1) complete(true);
  else { index += 1; draw(); }
});
// On the Light step, notice a light being plugged in (or out).
setInterval(async () => {
  if (shownLight === null) return;
  if ((await invoke("light_status")) !== shownLight) draw();
}, 1500);
// Closing early keeps what was chosen so far.
listen("wizard-closing", () => complete(false));

env = await invoke("detect_env");
state = initialState(env);
draw();
