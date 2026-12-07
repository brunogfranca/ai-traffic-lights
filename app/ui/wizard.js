// Wizard glue: walks the steps, then saves settings and installs hooks.
import { initialState, steps, renderStep, setChoice, finish } from "./wizard-steps.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const stepEl = document.getElementById("step");
const back = document.getElementById("back");
const next = document.getElementById("next");
let env = null, state = null, index = 0, done = false;

function draw() {
  const list = steps(env, state);
  index = Math.min(index, list.length - 1);
  stepEl.innerHTML = renderStep(list[index], state, env);
  document.getElementById("dots").innerHTML = list.map((_, i) => `<i class="${i === index ? "on" : ""}"></i>`).join("");
  back.style.visibility = index === 0 ? "hidden" : "visible";
  next.textContent = index === list.length - 1 ? "Finish" : "Next";
}

async function complete() {
  if (done) return invoke("hide_wizard");
  done = true;
  const out = finish(state, await invoke("get_settings"));
  await invoke("set_settings", { settings: out.settings });
  for (const id of out.installs) await invoke("hook_action", { id, action: "install" });
  await invoke("hide_wizard");
}

stepEl.addEventListener("change", (e) => {
  const key = e.target.dataset.choice;
  if (key) { state = setChoice(state, key, e.target.checked); draw(); }
});
stepEl.addEventListener("click", (e) => { if (e.target.id === "test-light") invoke("test_light"); });
back.addEventListener("click", () => { index -= 1; draw(); });
next.addEventListener("click", () => {
  if (index === steps(env, state).length - 1) complete();
  else { index += 1; draw(); }
});
// Closing early keeps what was chosen so far.
listen("wizard-closing", complete);

env = await invoke("detect_env");
state = initialState(env);
draw();
