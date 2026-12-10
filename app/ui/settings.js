// Settings glue: loads settings, renders the chosen pane, saves every change at once.
import { renderGeneral, renderSources, renderLight, applyChange, lightPreview, lightKey, focusKey } from "./settings-view.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const pane = document.getElementById("pane");
let settings = null;
let current = "general";
let version = "";
let update = null;
let shownLight = null;
// Hook rows and distros take a moment (they ask WSL): show the last ones at once, then refresh.
let hookCache = null, distroCache = null;
let drawSeq = 0;

// Focus ring only after Tab (see signal.css); nothing stays focused once the window hides.
document.addEventListener("keydown", (e) => { if (e.key === "Tab") document.documentElement.dataset.kbd = "1"; });
document.addEventListener("pointerdown", () => { delete document.documentElement.dataset.kbd; });
window.addEventListener("blur", () => { document.activeElement?.blur(); delete document.documentElement.dataset.kbd; });
invoke("os_style").then((s) => { if (s) document.documentElement.dataset.os = s; });

async function draw() {
  if (!settings) return;
  const seq = ++drawSeq;
  const focus = focusKey(document.activeElement); // keyboard users keep their place
  const show = (h) => { pane.innerHTML = h; if (focus) pane.querySelector(focus)?.focus(); fit(); };
  let html = "";
  if (current === "general") html = renderGeneral(settings, version, update);
  if (current === "sources") {
    show(renderSources(settings, hookCache, distroCache)); // at once: cached or loading rows
    const [rows, distros] = await Promise.all([invoke("hook_rows"), invoke("wsl_distros")]);
    hookCache = rows; distroCache = distros;
    if (seq !== drawSeq) return;
    html = renderSources(settings, rows, distros);
  }
  if (current === "light") {
    const preview = lightPreview(await invoke("current_view"));
    const status = await invoke("light_status");
    if (seq !== drawSeq) return;
    shownLight = lightKey(preview, status);
    html = renderLight(settings, status, preview);
  }
  if (seq !== drawSeq) return; // a newer draw (another tab) wins
  show(html);
}

// The window takes the height this pane needs (the app stops once the person resizes it).
function fit() {
  const last = pane.lastElementChild;
  if (!last) return;
  const content = last.getBoundingClientRect().bottom - pane.getBoundingClientRect().top + pane.scrollTop;
  invoke("fit_settings", { height: Math.ceil(innerHeight - pane.clientHeight + content) });
}
document.fonts.ready.then(fit); // re-measure once Space Grotesk is in

async function save(field, value) {
  settings = applyChange(settings, field, value);
  await invoke("set_settings", { settings });
}

pane.addEventListener("change", async (e) => {
  const field = e.target.dataset.field;
  if (!field || e.target.tagName === "BUTTON") return;
  await save(field, e.target.value);
  if (e.target.tagName === "SELECT" && field.startsWith("sound.")) draw(); // None greys the row
});

pane.addEventListener("input", (e) => {
  if (e.target.type !== "range") return;
  const { min, max, value } = e.target;
  e.target.style.setProperty("--p", `${Math.round(((value - min) / (max - min)) * 100)}%`);
  // Light sliders show their % above; a sound volume shows it to the right.
  const label = e.target.closest(".sndrow") ? e.target.nextElementSibling : e.target.previousElementSibling.querySelector("b");
  label.textContent = `${value}%`;
});

pane.addEventListener("click", async (e) => {
  const b = e.target.closest("button");
  if (!b || b.disabled) return;
  if (b.classList.contains("sw") && b.dataset.field) {
    const on = b.getAttribute("aria-checked") !== "true";
    b.setAttribute("aria-checked", on);
    await save(b.dataset.field, on);
    if (current === "sources") draw(); // rows depend on the selected distros
  } else if (b.classList.contains("mute")) {
    await save(b.dataset.field, b.getAttribute("aria-pressed") !== "true");
    draw();
  } else if (b.dataset.play) {
    const cue = settings.sound[b.dataset.play];
    invoke("preview_sound", { sound: cue.sound, volume: cue.volume });
  } else if (b.classList.contains("mode")) {
    await save(b.dataset.field, b.dataset.value);
    draw();
  } else if (b.dataset.hook) {
    b.disabled = true;
    await invoke("hook_action", { id: b.dataset.hook, action: b.dataset.action });
    draw();
  } else if (b.id === "test-light") {
    invoke("test_light");
  } else if (b.id === "check-updates") {
    invoke("check_updates");
  } else if (b.id === "install-update") {
    invoke("install_update");
  } else if (b.id === "release-notes") {
    invoke("open_release_notes");
  }
});

for (const tab of document.querySelectorAll(".tabs button")) {
  tab.addEventListener("click", () => {
    for (const t of document.querySelectorAll(".tabs button")) t.setAttribute("aria-selected", t === tab);
    current = tab.dataset.pane;
    draw();
  });
}

// The Light pane follows what the light shows and whether it's plugged in (not mid-drag).
setInterval(async () => {
  if (current !== "light" || document.hidden || !document.hasFocus() || document.activeElement?.type === "range" || document.activeElement?.tagName === "SELECT") return; // not mid-drag or with a menu open
  const key = lightKey(lightPreview(await invoke("current_view")), await invoke("light_status"));
  if (key !== shownLight) draw();
}, 2000);

async function reload() {
  settings = await invoke("get_settings");
  version = await invoke("get_version");
  update = await invoke("update_status");
  document.getElementById("ver").textContent = `v${version}`;
  draw();
}
listen("update-status", (e) => {
  update = e.payload;
  if (current === "general") draw();
});
listen("settings-opened", (e) => {
  const pane = e.payload?.pane;
  if (pane) {
    current = pane;
    for (const t of document.querySelectorAll(".tabs button")) t.setAttribute("aria-selected", t.dataset.pane === pane);
  }
  reload();
});
reload();
