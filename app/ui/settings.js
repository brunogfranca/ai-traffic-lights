// Settings glue: loads settings, renders the chosen pane, saves every change at once.
import { renderGeneral, renderSources, renderLight, applyChange } from "./settings-view.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const pane = document.getElementById("pane");
let settings = null;
let current = "general";

async function draw() {
  if (!settings) return;
  if (current === "general") pane.innerHTML = renderGeneral(settings, await invoke("get_version"));
  if (current === "sources") pane.innerHTML = renderSources(settings, await invoke("hook_rows"), await invoke("wsl_distros"));
  if (current === "light") pane.innerHTML = renderLight(settings, await invoke("light_status"));
}

pane.addEventListener("change", async (e) => {
  const field = e.target.dataset.field;
  if (!field) return;
  const value = e.target.type === "checkbox" ? e.target.checked : e.target.value;
  settings = applyChange(settings, field, value);
  await invoke("set_settings", { settings });
  if (current === "sources") draw(); // rows depend on the selected distros
});

pane.addEventListener("input", (e) => {
  if (e.target.type === "range") e.target.nextElementSibling.value = `${e.target.value}%`;
});

pane.addEventListener("click", async (e) => {
  const b = e.target.closest("button");
  if (!b) return;
  if (b.dataset.hook) {
    b.disabled = true;
    await invoke("hook_action", { id: b.dataset.hook, action: b.dataset.action });
    draw();
  } else if (b.id === "test-light") {
    invoke("test_light");
  }
});

for (const tab of document.querySelectorAll(".snav button")) {
  tab.addEventListener("click", () => {
    for (const t of document.querySelectorAll(".snav button")) t.setAttribute("aria-selected", t === tab);
    current = tab.dataset.pane;
    draw();
  });
}

async function reload() {
  settings = await invoke("get_settings");
  draw();
}
listen("settings-opened", reload);
reload();
