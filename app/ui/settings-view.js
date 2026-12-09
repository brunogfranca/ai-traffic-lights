// Settings window rendering (pure; tested by settings.test.mjs). Styles: signal.css.
// Every control carries data-field="<path>"; applyChange() turns a control
// change into a new settings object, which settings.js saves at once.

import { logo } from "./logo.js";

export const esc = (s) =>
  String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

const opt = (value, label, current) =>
  `<option value="${esc(value)}"${value === current ? " selected" : ""}>${esc(label)}</option>`;

/** An on/off switch bound to a settings field. */
const sw = (field, on, disabled = false) =>
  `<button type="button" class="sw" role="switch" data-field="${esc(field)}" aria-checked="${on ? "true" : "false"}"${disabled ? " disabled" : ""}><i></i></button>`;

const row = (label, control, note = "") =>
  `<div class="row"><div><b>${label}</b>${note ? `<small>${note}</small>` : ""}</div>${control}</div>`;

const card = (title, inner) => `<section class="card"><h3>${title}</h3>${inner}</section>`;

/** The update line and its button, from the app's UpdateStatus. */
function updateRow(u) {
  const st = u?.state ?? "Idle";
  const check = (dis = false) => `<button type="button" class="btn" id="check-updates"${dis ? " disabled" : ""}>Check now</button>`;
  const install = (label) => `<button type="button" class="btn primary" id="install-update">${label}</button>`;
  switch (st) {
    case "Checking": return row("Checking…", check(true));
    case "Available": return row(`Version ${esc(u.version)} is available`, install("Install and restart"));
    case "Downloading": return row(`Downloading… ${Number(u.pct) || 0}%`, check(true));
    case "Ready": return row(`Version ${esc(u.version)} is ready`, install("Restart now"), "Restarts by itself when no session needs you");
    case "Error": return row("Couldn't check for updates", check(), esc(u.message ?? ""));
    case "UpToDate": return row("You're up to date", check());
    default: return row("Updates", check(), "Checks every few hours");
  }
}

export function renderGeneral(s, version, update) {
  return (
    `<section class="hero"><div class="appicon">${logo("red")}</div>` +
    `<div class="grow"><h2>Tally Light</h2><small>Version ${esc(version)}</small></div></section>` +
    `<div class="cols">` +
    card("Behaviour",
      row("Clicking the icon",
        `<select data-field="left_click">${opt("ShowSessions", "Show sessions", s.left_click)}${opt("DismissAll", "Dismiss all", s.left_click)}</select>`,
        "Right-click always opens the menu") +
      row("Start at login", sw("start_at_login", s.start_at_login), "Opens Tally Light when you sign in")) +
    card("Updates",
      updateRow(update) +
      row("Install updates automatically", sw("auto_update", s.auto_update), "Installs when no session needs you") +
      row("Release notes", `<button type="button" class="btn" id="release-notes">View</button>`, `What changed in ${esc(version)}`)) +
    `</div>`
  );
}

const STATUS = { Installed: "Installed", NotInstalled: "Not installed", NeedsRepair: "Needs repair", NotRunning: "Not running" };
const STATUS_DOT = { Installed: "green", NotInstalled: "grey", NeedsRepair: "amber", NotRunning: "grey" };
const BUTTON = { Installed: ["remove", "Remove", ""], NotInstalled: ["install", "Install", " primary"], NeedsRepair: ["repair", "Repair", " primary"] };

function hookRow(r) {
  const err = typeof r.status !== "string";
  const text = err ? `Error: ${r.status.Error}` : STATUS[r.status] ?? r.status;
  const dot = err ? "red" : STATUS_DOT[r.status] ?? "grey";
  const btn = err ? ["install", "Retry", " primary"] : BUTTON[r.status];
  const control = btn
    ? `<button type="button" class="btn${btn[2]}" data-hook="${esc(r.id)}" data-action="${btn[0]}">${btn[1]}</button>`
    : "";
  return `<div class="row"><div><b>${esc(r.label)}</b><small><i class="sd ${dot}"></i>${esc(text)}</small></div>${control}</div>`;
}

const LOADING_ROW = `<div class="row loading" aria-busy="true"><div><span class="skel w40"></span><small>Checking…</small></div><span class="skel btnw"></span></div>`;

/** hookRows / distros are null while they're still being checked (shown as loading rows). */
export function renderSources(s, hookRows, distros) {
  const src = s.sources;
  const watch = distros?.length
    ? `<section class="card"><h3>WSL distros to watch</h3><div class="chips">` +
      distros.map((d) => `<div class="chip"><div><b>${esc(d.name)}</b><small>${d.running ? "Running" : "Not running"}</small></div>` +
        `${sw(`sources.wsl_distros:${d.name}`, src.wsl_distros.includes(d.name))}</div>`).join("") +
      `</div></section>`
    : "";
  return (
    `<div class="cols">` +
    card("Herdr",
      row("Herdr app", sw("sources.herdr_app", src.herdr_app)) +
      `<div class="row stack"><div><b>Show Herdr sessions from</b><small>Works only for sessions running in the Herdr app. Sessions on other machines that aren't in the Herdr app aren't included.</small></div>` +
        `<select data-field="sources.herdr_app_machines"${src.herdr_app ? "" : " disabled"}>` +
        `${opt("All", "All my Herdr machines", src.herdr_app_machines)}${opt("ThisComputer", "This computer only", src.herdr_app_machines)}</select></div>` +
      row("Herdr (command-line workspace)", sw("sources.herdr_cli", src.herdr_cli))) +
    card("Claude Code hooks", hookRows === null ? LOADING_ROW + LOADING_ROW
      : hookRows.length ? hookRows.map(hookRow).join("") : `<p class="note">Looking for Claude Code…</p>`) +
    `</div>` + watch
  );
}

const MODES = [["BlinkThenDim", "Blink, then dim"], ["BlinkThenOff", "Blink, then off"], ["Dim", "Dim"], ["Off", "Off"]];
const STATES = [["blocked", "Needs you", "red"], ["done", "Done", "green"], ["working", "Working", "amber"]];

/** SVG polyline points (200×56 box) sketching what a light mode does over time. */
export function wavePoints(mode) {
  const y = (l) => +(52 - l * 46).toFixed(1);
  const blink = (end) => {
    const p = [];
    for (let k = 0; k < 3; k++) { const x = k * 36; p.push([x, 1], [x + 18, 1], [x + 27, 0.15], [x + 36, 1]); }
    return [...p, [108, 1], [118, end], [200, end]];
  };
  const pts = { BlinkThenDim: blink(0.15), BlinkThenOff: blink(0), Dim: [[0, 0.15], [200, 0.15]], Off: [[0, 0], [200, 0]] }[mode]
    ?? [[0, 0], [200, 0]];
  return pts.map(([x, l]) => `${x},${y(l)}`).join(" ");
}

/** Changes when the light's colour or its connection changes (the Light pane redraws then). */
export const lightKey = (preview, status) => `${preview.colour}|${status}`;

/** A selector for the same control after a redraw, so keyboard focus can return to it. */
export function focusKey(el) {
  const q = (v) => `"${String(v).replace(/["\\]/g, (c) => "\\" + c)}"`;
  const d = el?.dataset ?? {};
  if (d.hook) return `[data-hook=${q(d.hook)}]`;
  if (d.field && d.value !== undefined) return `[data-field=${q(d.field)}][data-value=${q(d.value)}]`;
  if (d.field) return `[data-field=${q(d.field)}]`;
  return null;
}

/** What the light shows now, from the popover's last payload. */
export function lightPreview(payload) {
  const h = payload?.view?.headline;
  if (h?.NeedsYou) return { colour: "red", label: "Needs you" };
  if (h?.YourMove) return { colour: "green", label: "Done" };
  if (h?.AllWorking) return { colour: "amber", label: "Working" };
  return { colour: "grey", label: "All quiet" };
}

// [value as the app stores it, name in the menu]; None first.
const SOUNDS = [["None", "None"], ["Pulse", "Pulse"], ["Knock", "Knock"], ["Bell", "Bell"], ["Chime", "Chime"], ["Ping", "Ping"],
  ["Blocked", "Blocked"], ["Ding", "Ding"], ["SoftChime", "Soft chime"]];
const soundLabel = (v) => (SOUNDS.find(([x]) => x === v) ?? [v, v])[1];
const PLAY = '<svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><path d="M3 1.8v8.4L10 6z" fill="currentColor"></path></svg>';
const SPEAKER = (muted) => '<svg width="16" height="16" viewBox="0 0 24 24" aria-hidden="true"><path d="M4 9h4l5-4v14l-5-4H4z" fill="currentColor"></path>' +
  (muted ? '<path d="M16 9l5 6M21 9l-5 6" stroke="currentColor" stroke-width="2" stroke-linecap="round"></path>'
         : '<path d="M16 8.5a5 5 0 0 1 0 7M18.5 6a8.5 8.5 0 0 1 0 12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"></path>') + '</svg>';

/** The Sound menu (None first) with ▶, then mute, volume and %, under a status's light modes.
 *  Never disabled for "no light": sound works without a Luxafor. None greys the rest out. */
function soundRows(key, label, snd) {
  const none = snd.sound === "None";
  const dis = none ? " disabled" : "";
  return `<div class="snd"><div class="sndrow"><span>Sound</span>` +
    `<select data-field="sound.${key}.sound" aria-label="${label} sound">${SOUNDS.map(([v, l]) => `<option value="${v}"${v === snd.sound ? " selected" : ""}>${l}</option>`).join("")}</select>` +
    `<button type="button" class="btn icon play" data-play="${key}" aria-label="Play ${esc(soundLabel(snd.sound))}"${dis}>${PLAY}</button></div>` +
    `<div class="sndrow${none || snd.muted ? " off" : ""}">` +
    `<button type="button" class="btn icon mute" data-field="sound.${key}.muted" aria-pressed="${snd.muted ? "true" : "false"}" aria-label="${snd.muted ? "Unmute" : "Mute"}"${dis}>${SPEAKER(snd.muted)}</button>` +
    `<input data-field="sound.${key}.volume" type="range" min="0" max="100" value="${snd.volume}" style="--p:${snd.volume}%" aria-label="${label} volume"${dis}><b>${snd.volume}%</b></div></div>`;
}

export function renderLight(s, lightStatus, preview) {
  const connected = lightStatus === "Connected" || lightStatus === "AlsoControlledByLuxaforApp";
  const dis = connected ? "" : " disabled";
  const colour = connected ? preview.colour : "grey";
  const line = lightStatus === "Connected"
    ? `Connected · showing ${esc(preview.label)}`
    : connected
      ? esc("The Luxafor app is also controlling your light; close it so the colours don't fight.")
      : "No light connected. Plug in a Luxafor to use it.";
  const slider = (field, label, min, max, value) =>
    `<label class="slider"><span>${label}<b>${value}%</b></span>` +
    `<input data-field="${field}" type="range" min="${min}" max="${max}" value="${value}" style="--p:${Math.round(((value - min) / (max - min)) * 100)}%"${dis}></label>`;
  return (
    `<section class="hero glow-${colour}"><span class="orb ${colour}"></span>` +
    `<div class="grow"><h2>Luxafor Flag</h2><small>${line}</small>` +
    `<button type="button" class="btn" id="test-light"${dis}>Play test sequence</button></div>` +
    `<div class="sliders">` +
    slider("light.max_pct", "Max brightness", 20, 100, s.light.max_pct) +
    slider("light.dimmed_pct", "Dimmed brightness", 5, 60, s.light.dimmed_pct) +
    `</div></section>` +
    `<div class="tri">` +
    STATES.map(([key, label, c]) =>
      `<section class="card st"><h3><i class="sd ${c}"></i>${label}</h3>` +
      `<svg class="wave" viewBox="0 0 200 56" aria-hidden="true"><line x1="0" y1="52" x2="200" y2="52"></line>` +
      `<polyline class="${c}" points="${wavePoints(s.light[key])}"></polyline></svg>` +
      `<div class="modes">${MODES.map(([v, l]) =>
        `<button type="button" class="mode" data-field="light.${key}" data-value="${v}" aria-pressed="${s.light[key] === v}"${dis}>${l}</button>`).join("")}</div>` +
      (key === "working" ? "" : soundRows(key, label, s.sound[key])) +
      `</section>`).join("") +
    `</div>` +
    `<p class="note">Blinks go from max brightness down to 15%, three times. Light modes change only the light, not the tray.</p>`
  );
}

/** A new settings object with `field` set to `value` (input is not changed). */
export function applyChange(s, field, value) {
  const next = structuredClone(s);
  const [path, member] = field.split(":");
  const keys = path.split(".");
  let obj = next;
  for (const k of keys.slice(0, -1)) obj = obj[k];
  const last = keys[keys.length - 1];
  if (member !== undefined) {
    const list = obj[last].filter((x) => x !== member);
    if (value) list.push(member);
    obj[last] = list;
  } else if (typeof obj[last] === "number") {
    obj[last] = Number(value);
  } else {
    obj[last] = value;
  }
  return next;
}
