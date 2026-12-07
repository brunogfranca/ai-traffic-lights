// Settings window rendering (pure; tested by settings.test.mjs).
// Every control carries data-field="<path>"; applyChange() turns a control
// change into a new settings object, which settings.js saves at once.

export const esc = (s) =>
  String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

const opt = (value, label, current) =>
  `<option value="${esc(value)}"${value === current ? " selected" : ""}>${esc(label)}</option>`;

const toggle = (field, on, disabled = false) =>
  `<input data-field="${esc(field)}" type="checkbox" class="tog"${on ? " checked" : ""}${disabled ? " disabled" : ""}>`;

const row = (label, control, note = "") =>
  `<div class="srow"><div>${label}${note ? `<small>${note}</small>` : ""}</div>${control}</div>`;

export function renderGeneral(s, version) {
  return (
    `<h2>General</h2>` +
    row("Clicking the icon",
      `<select data-field="left_click">${opt("ShowSessions", "Show sessions", s.left_click)}${opt("DismissAll", "Dismiss all", s.left_click)}</select>`,
      "Right-click always opens the menu") +
    row("Start at login", toggle("start_at_login", s.start_at_login, true), "Applies once installed") +
    `<div class="sgroup">Updates</div>` +
    row("Install updates automatically", toggle("auto_update", s.auto_update, true), "Applies once installed") +
    row(`Version ${esc(version)}`, `<button type="button" class="sbtn" disabled>Check now</button>`)
  );
}

const STATUS = { Installed: "Installed", NotInstalled: "Not installed", NeedsRepair: "Needs repair", NotRunning: "Not running" };
const BUTTON = { Installed: ["remove", "Remove"], NotInstalled: ["install", "Install"], NeedsRepair: ["repair", "Repair"] };

function hookRow(r) {
  const text = typeof r.status === "string" ? STATUS[r.status] ?? r.status : `Error: ${r.status.Error}`;
  const btn = typeof r.status === "string" ? BUTTON[r.status] : ["install", "Retry"];
  const control = btn
    ? `<button type="button" class="sbtn" data-hook="${esc(r.id)}" data-action="${btn[0]}">${btn[1]}</button>`
    : "";
  return `<div class="srow"><div>${esc(r.label)}<small>${esc(text)}</small></div>${control}</div>`;
}

export function renderSources(s, hookRows, distros) {
  const src = s.sources;
  const watch = distros.length
    ? `<div class="sgroup">WSL distros to watch</div>` +
      distros.map((d) => row(esc(d.name), toggle(`sources.wsl_distros:${d.name}`, src.wsl_distros.includes(d.name)),
        d.running ? "" : "Not running")).join("")
    : "";
  return (
    `<h2>Sources</h2>` +
    row("Herdr app", toggle("sources.herdr_app", src.herdr_app)) +
    row("Show Herdr sessions from",
      `<select data-field="sources.herdr_app_machines"${src.herdr_app ? "" : " disabled"}>` +
        `${opt("All", "All my Herdr machines", src.herdr_app_machines)}${opt("ThisComputer", "This computer only", src.herdr_app_machines)}</select>`,
      "Works only for sessions running in the Herdr app. Sessions on other machines that aren't in the Herdr app aren't included.") +
    row("Herdr (command-line workspace)", toggle("sources.herdr_cli", src.herdr_cli)) +
    `<div class="sgroup">Claude Code hooks</div>` +
    hookRows.map(hookRow).join("") +
    watch
  );
}

const MODES = [["BlinkThenDim", "Blink, then dim"], ["BlinkThenOff", "Blink, then off"], ["Dim", "Dim"], ["Off", "Off"]];
const STATES = [["blocked", "Needs you", "red"], ["done", "Done", "green"], ["working", "Working", "amber"]];

export function renderLight(s, lightStatus) {
  const connected = lightStatus === "Connected" || lightStatus === "AlsoControlledByLuxaforApp";
  const dis = connected ? "" : " disabled";
  const head = connected
    ? row("Luxafor Flag", `<button type="button" class="sbtn" id="test-light">Test</button>`,
        lightStatus === "Connected" ? "● Connected" : "The Luxafor app is also controlling your light; close it so the colours don't fight.")
    : `<p class="note">No light connected. Plug in a Luxafor to use it.</p>`;
  const slider = (field, label, min, max, value, note = "") =>
    row(`<label>${label}</label>`,
      `<span class="sl"><input data-field="${field}" type="range" min="${min}" max="${max}" value="${value}"${dis}><output>${value}%</output></span>`, note);
  return (
    `<h2>Light</h2>` + head +
    slider("light.max_pct", "Max brightness", 20, 100, s.light.max_pct) +
    slider("light.dimmed_pct", "Dimmed brightness", 5, 60, s.light.dimmed_pct, "where the light settles") +
    `<div class="sgroup">What each status does</div>` +
    STATES.map(([key, label, colour]) =>
      row(`<span class="dot ${colour}"></span>${label}`,
        `<select data-field="light.${key}"${dis}>${MODES.map(([v, l]) => opt(v, l, s.light[key])).join("")}</select>`)).join("") +
    `<p class="note">Blinks go from max brightness down to 15%, three times. These settings change only the light, not the tray.</p>`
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
