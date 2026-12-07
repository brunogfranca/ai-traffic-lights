// Setup wizard steps (pure; tested by wizard.test.mjs).
// env: { os, herdr_app, herdr_cli, wsl: [{ name, running, python3 }] } from the app.
// state: { herdr_app, herdr_cli, choices: { "native": bool, "wsl:<name>": bool } }

const esc = (s) =>
  String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

const runningDistros = (env) => env.wsl.filter((d) => d.running);
const selectedDistros = (env, state) => runningDistros(env).filter((d) => state.choices[`wsl:${d.name}`]);

/** Detected sources pre-selected; this computer and every running distro checked. */
export function initialState(env) {
  const choices = { native: true };
  for (const d of runningDistros(env)) choices[`wsl:${d.name}`] = true;
  return { herdr_app: env.herdr_app, herdr_cli: env.herdr_cli, choices };
}

export function setChoice(state, key, value) {
  if (key === "herdr_app" || key === "herdr_cli") return { ...state, [key]: value };
  return { ...state, choices: { ...state.choices, [key]: value } };
}

/** The steps this machine sees, in order. */
export function steps(env, state) {
  const out = ["welcome", "herdr", "claude"];
  if (env.os === "windows" && selectedDistros(env, state).length) out.push("wsl");
  out.push("light");
  if (env.os === "windows") out.push("pin");
  out.push("done");
  return out;
}

const check = (key, label, on, note = "") =>
  `<label class="wrow"><input data-choice="${esc(key)}" type="checkbox"${on ? " checked" : ""}><span>${label}${note ? `<small>${note}</small>` : ""}</span></label>`;

const nativeLabel = (env) => (env.os === "windows" ? "Windows" : env.os === "macos" ? "This Mac" : "This computer");
const trayWord = (env) => (env.os === "macos" ? "menu bar" : "tray");

export function renderStep(id, state, env) {
  switch (id) {
    case "welcome":
      return `<h1>AI Traffic Lights</h1><p class="lede">See at a glance whether your AI coding agents are working, waiting for you, or done: in the ${trayWord(env)}, and on a Luxafor light if you have one.</p><p>This takes about a minute.</p>`;
    case "herdr":
      return `<h2>Do you use Herdr?</h2>` +
        check("herdr_app", "Herdr app", state.herdr_app, env.herdr_app ? "Found on this computer" : "Not found") +
        check("herdr_cli", "Herdr (command-line workspace)", state.herdr_cli, env.herdr_cli ? "Found on this computer" : "Not found") +
        `<p class="note">Claude Code hooks stay installed as a backup for sessions outside Herdr.</p>`;
    case "claude":
      return `<h2>Claude Code</h2><p>Add our hooks where you run Claude Code:</p>` +
        check("native", nativeLabel(env), state.choices.native) +
        runningDistros(env).map((d) => check(`wsl:${d.name}`, `WSL: ${esc(d.name)}`, state.choices[`wsl:${d.name}`])).join("") +
        `<p class="note">Nothing else in your settings changes.</p>`;
    case "wsl":
      return `<h2>WSL checks</h2>` +
        selectedDistros(env, state).map((d) => d.python3
          ? `<div class="wrow"><span>${esc(d.name)}<small>Ready</small></span></div>`
          : `<div class="wrow"><span>${esc(d.name)}<small>Install Python 3 in ${esc(d.name)}: sudo apt install python3</small></span></div>`).join("");
    case "light":
      return `<h2>Light</h2><p>Plug in your Luxafor now (optional).</p><button type="button" class="sbtn" id="test-light">Test the light</button><p class="note">No light? That's fine: the ${trayWord(env)} icon shows everything.</p>`;
    case "pin":
      return `<h2>Keep the icon visible</h2><p>Windows hides new tray icons. To keep this one on the taskbar:</p><ol><li>Open Settings → Personalization → Taskbar.</li><li>Open <b>Other system tray icons</b>.</li><li>Turn on <b>AI Traffic Lights</b>.</li></ol><p class="note">Or drag the dot from the ^ overflow onto the taskbar.</p>`;
    default:
      return `<h2>You're all set</h2><p>Look for the dot in your ${trayWord(env)}. Click it to see your sessions; right-click for the menu and Settings.</p>`;
  }
}

/** Settings to save (wizard marked done) and the hook locations to install.
 *  hooksConfirmed: the person got past the Claude Code step (closing earlier installs nothing). */
export function finish(state, settings, hooksConfirmed = true) {
  const next = structuredClone(settings);
  next.sources.herdr_app = state.herdr_app;
  next.sources.herdr_cli = state.herdr_cli;
  const wsl = Object.entries(state.choices).filter(([k, v]) => v && k.startsWith("wsl:")).map(([k]) => k.slice(4));
  next.sources.wsl_distros = wsl;
  next.wizard_done = true;
  const installs = hooksConfirmed ? Object.entries(state.choices).filter(([, v]) => v).map(([k]) => k) : [];
  return { settings: next, installs };
}
