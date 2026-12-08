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

/** The soft glow behind each step: welcome red, checks and light amber, pin blue, done green. */
export function glow(id) {
  return { welcome: "red", wsl: "amber", light: "amber", pin: "blue", done: "green" }[id] ?? "none";
}

/** Progress for step index i (0-based) of the steps this machine sees. */
export function progress(env, state, i) {
  const n = steps(env, state).length;
  return { n, label: `${i + 1} / ${n}`, pct: Math.round(((i + 1) / n) * 100) };
}

const check = (key, label, on, note = "") =>
  `<div class="row"><div><b>${label}</b>${note ? `<small>${note}</small>` : ""}</div>` +
  `<button type="button" class="sw" role="switch" data-choice="${esc(key)}" aria-checked="${on ? "true" : "false"}" aria-label="${esc(label)}"><i></i></button></div>`;

const nativeLabel = (env) => (env.os === "windows" ? "Windows" : env.os === "macos" ? "This Mac" : "This computer");
const trayWord = (env) => (env.os === "macos" ? "menu bar" : "tray");
const head = (title, sub = "") => `<h1>${title}</h1>${sub ? `<p class="lede">${sub}</p>` : ""}`;

export function renderStep(id, state, env, lightStatus = "NotConnected") {
  switch (id) {
    case "welcome":
      return `<div class="center"><div class="lamps"><span class="orb red"></span><span class="orb off"></span><span class="orb off"></span></div>` +
        `<h1 class="big">Your agents, one glance away</h1>` +
        `<p class="lede">Red when a Claude Code or Herdr session needs you, amber while it works, green when it's done. In your ${trayWord(env)}, and on your Luxafor if you have one.</p></div>`;
    case "herdr":
      return head("Do you use Herdr?", "We found what's on this computer and switched it on.") +
        `<section class="card">` +
        check("herdr_app", "Herdr app", state.herdr_app, env.herdr_app ? "Found on this computer" : "Not found") +
        check("herdr_cli", "Herdr (command-line workspace)", state.herdr_cli,
          env.herdr_cli ? (env.herdr_cli_where ? `Found in ${esc(env.herdr_cli_where)}` : "Found on this computer") : "Not found") +
        `</section><p class="note">Claude Code hooks stay installed as a backup for sessions outside Herdr.</p>`;
    case "claude":
      return head("Claude Code", "Add our hooks where you run Claude Code:") +
        `<section class="card">` +
        check("native", nativeLabel(env), state.choices.native) +
        runningDistros(env).map((d) => check(`wsl:${d.name}`, `WSL: ${esc(d.name)}`, state.choices[`wsl:${d.name}`])).join("") +
        `</section><p class="note">Nothing else in your settings changes.</p>`;
    case "wsl":
      return head("WSL checks", "Hooks in WSL need Python 3.") +
        `<section class="card">` +
        selectedDistros(env, state).map((d) => d.python3
          ? `<div class="row"><b>${esc(d.name)}</b><span class="ok">Ready</span></div>`
          : `<div class="row stack"><div class="row bare"><b>${esc(d.name)}</b><span class="warn">Needs Python 3</span></div>` +
            `<small>Install Python 3 in ${esc(d.name)}:</small>` +
            `<div class="cmd"><code>sudo apt install python3</code><button type="button" class="btn" data-copy="sudo apt install python3">Copy</button></div></div>`).join("") +
        `</section>`;
    case "light": {
      const on = lightStatus === "Connected" || lightStatus === "AlsoControlledByLuxaforApp";
      return `<div class="side"><div class="orbwrap"><span class="orb ${on ? "amber" : "grey"} lg"></span></div><div>` +
        head("Light", "Plug in your Luxafor now. It's optional.") +
        `<div class="inline"><button type="button" class="btn primary" id="test-light"${on ? "" : " disabled"}>Test the light</button>` +
        `<small><i class="sd ${on ? "green" : "grey"}"></i>${on ? "Luxafor Flag connected" : "No light found yet"}</small></div>` +
        `<p class="note">No light? That's fine: the ${trayWord(env)} icon shows everything.</p></div></div>`;
    }
    case "pin":
      return head("Keep the icon visible", "Windows hides new tray icons. To keep this one on the taskbar:") +
        `<section class="card"><ol class="steps"><li><span>Open Settings → Personalization → Taskbar.</span></li><li><span>Open <b>Other system tray icons</b>.</span></li><li><span>Turn on <b>AI Traffic Lights</b>.</span></li></ol></section>` +
        `<p class="note">Or drag the dot from the ^ overflow onto the taskbar.</p>`;
    default:
      return `<div class="center"><span class="orb green xl"></span><h1 class="big">You're all set</h1>` +
        `<p class="lede">Look for the dot in your ${trayWord(env)}. Click it to see your sessions; right-click for the menu and Settings.</p></div>`;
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
