// Renders the popover from the engine's view (pure; tested by view.test.mjs).
// Payload: { view: { headline, rows }, light_status }, as serialised by the app.

const esc = (s) =>
  String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

const COLOUR = { Blocked: "red", Done: "green", Working: "amber" };
const LABEL = { Blocked: "Needs you", Done: "Done", Working: "Working" };

/** "just now", "12 min", "3 h", "2 d" */
export function elapsed(sinceMs, nowMs) {
  const s = Math.max(0, (nowMs - sinceMs) / 1000);
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min`;
  if (s < 86400) return `${Math.floor(s / 3600)} h`;
  return `${Math.floor(s / 86400)} d`;
}

/** Headline enum as serialised by serde: "AllQuiet" or { NeedsYou: { name } } etc. */
function hero(headline) {
  if (headline === "AllQuiet" || headline?.AllQuiet !== undefined) {
    return { colour: "grey", title: "All quiet", detail: "No active sessions", name: null, status: null };
  }
  if (headline.NeedsYou) {
    const name = headline.NeedsYou.name;
    return { colour: "red", title: "1 session needs you", detail: `${name} is waiting for permission`, name, status: "Blocked" };
  }
  if (headline.YourMove) {
    const name = headline.YourMove.name;
    return { colour: "green", title: "Your move", detail: `${name} finished`, name, status: "Done" };
  }
  const n = headline.AllWorking.count;
  return { colour: "amber", title: "All working", detail: n === 1 ? "1 session busy" : `${n} sessions busy`, name: null, status: null };
}

function lightText(status) {
  if (status === "Connected") return "Luxafor ●";
  if (status === "AlsoControlledByLuxaforApp") return "The Luxafor app is also controlling your light; close it so the colours don't fight.";
  return "";
}

export function render(payload, nowMs) {
  const { view, light_status } = payload;
  const h = hero(view.headline);
  // The hero session isn't repeated in the list.
  let heroShown = false;
  const others = view.rows.filter((r) => {
    if (!heroShown && h.name !== null && r.name === h.name && r.status === h.status && !r.acknowledged) {
      heroShown = true;
      return false;
    }
    return true;
  });
  const rows = others
    .map((r) => {
      const waiting = r.acknowledged && r.status === "Blocked";
      const label = waiting ? "Waiting" : LABEL[r.status] ?? r.status;
      return `<div class="prow${waiting ? " dim" : ""}"><span class="dot ${COLOUR[r.status] ?? "grey"}"></span>` +
        `<span class="name">${esc(r.name)}</span><small>${esc(label)} · ${elapsed(r.since_ms, nowMs)}</small></div>`;
    })
    .join("");
  const light = lightText(light_status);
  return (
    `<div class="hero"><span class="big ${h.colour}"></span><div><b>${esc(h.title)}</b><small>${esc(h.detail)}</small></div></div>` +
    rows +
    `<div class="pft"><button id="dismiss" class="pbtn" type="button">Dismiss all</button>` +
    `<span class="light">${esc(light)}</span><button id="gear" class="gear" type="button" title="Settings" aria-label="Settings">⚙︎</button></div>`
  );
}
