// The Tally Light logo: a lowercase i whose dot is the lamp (pure; tested by logo.test.mjs).
// Lit (red, green, amber): the lamp glows and tints the top of the stem ("strong" glow,
// chosen 2026-12-09). Off or grey: the plain i, no glow. Size comes from CSS (.logo svg).

const LIT = {
  // halo/base, highlight, mid, shadow, stem tint
  red: ["#ff453a", "#ffe0dc", "#ff5a4f", "#d9261c", "#ffaea6"],
  green: ["#30d158", "#dcffe6", "#3fdc68", "#1f9e42", "#a6ecbb"],
  amber: ["#ffb340", "#fff0d6", "#ffbd55", "#d98b12", "#ffd59a"],
};
const INK = "#e9edf2";

/** `<span class="logo <colour>">` holding the i. Colours other than red/green/amber draw it off.
 *  Gradient ids are per colour, so different colours can share a page. */
export function logo(colour, extraClass = "") {
  const lit = LIT[colour];
  const cls = `logo ${lit ? colour : "off"}${extraClass ? ` ${extraClass}` : ""}`;
  const open = `<span class="${cls}"><svg viewBox="0 0 64 64" aria-hidden="true" focusable="false">`;
  if (!lit) {
    return open + `<rect x="25" y="29" width="14" height="33" rx="7" fill="${INK}"></rect>` +
      `<circle cx="32" cy="15" r="8.5" fill="${INK}"></circle></svg></span>`;
  }
  const [base, hi, mid, lo, tint] = lit;
  const id = (k) => `tl-${k}-${colour}`;
  return open + "<defs>" +
    `<radialGradient id="${id("halo")}"><stop offset="0" stop-color="${base}" stop-opacity="0.85"></stop>` +
    `<stop offset="0.5" stop-color="${base}" stop-opacity="0.3"></stop><stop offset="1" stop-color="${base}" stop-opacity="0"></stop></radialGradient>` +
    `<linearGradient id="${id("stem")}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${tint}"></stop>` +
    `<stop offset="0.55" stop-color="${INK}"></stop></linearGradient>` +
    `<radialGradient id="${id("dot")}" cx="0.4" cy="0.35" r="0.7"><stop offset="0" stop-color="${hi}"></stop>` +
    `<stop offset="0.4" stop-color="${mid}"></stop><stop offset="1" stop-color="${lo}"></stop></radialGradient></defs>` +
    `<circle cx="32" cy="15" r="30" fill="url(#${id("halo")})"></circle>` +
    `<rect x="25" y="29" width="14" height="33" rx="7" fill="url(#${id("stem")})"></rect>` +
    `<circle cx="32" cy="15" r="8.5" fill="url(#${id("dot")})"></circle></svg></span>`;
}
