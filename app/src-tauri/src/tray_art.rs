//! Draws the tray icon: the Tally Light i (pure, no OS calls).
//!
//! Lit (red, green, amber): the dot is the lamp, with the "medium" glow, and its light
//! tints the top of the stem. Off (grey): the plain i in the ink colour, no glow
//! (on macOS this one is shown as a template image, so only its alpha matters).
//! Geometry is the logo's 64-unit i, framed tightly (a 62-unit square from (1, 1)) so the
//! letter fills about 90% of the icon's height. The glow is shorter than on the pages
//! (radius 14 units, not 30) so it still fits: a tray icon can't draw outside its own box.

use crate::tray::TrayColour;

/// The stem's colour: white on dark bars and taskbars, near-black on light ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    White,
    Black,
}

impl Ink {
    pub fn rgb(self) -> [f32; 3] {
        match self {
            Ink::White => [245.0, 245.0, 247.0],
            Ink::Black => [29.0, 29.0, 31.0],
        }
    }
}

/// Lamp colours: halo/base, highlight, mid, shadow, stem tint (on a dark bar).
fn lamp(c: TrayColour) -> Option<[[f32; 3]; 5]> {
    let h = |s: &str| {
        let v = u32::from_str_radix(s, 16).unwrap_or(0);
        [((v >> 16) & 255) as f32, ((v >> 8) & 255) as f32, (v & 255) as f32]
    };
    match c {
        TrayColour::Red => Some([h("ff453a"), h("ffe0dc"), h("ff5a4f"), h("d9261c"), h("ffc9c4")]),
        TrayColour::Green => Some([h("30d158"), h("dcffe6"), h("3fdc68"), h("1f9e42"), h("c2f0cf")]),
        TrayColour::Amber => Some([h("ffb340"), h("fff0d6"), h("ffbd55"), h("d98b12"), h("ffe2b8")]),
        TrayColour::Grey => None,
    }
}

const HALO_CENTRE: f32 = 0.6; // "medium" glow: opacity at the lamp
const HALO_HALF: f32 = 0.21; // ... at half the halo's radius
const HALO_R: f32 = 14.0; // halo radius, units (reaches the top of the frame)
const FRAME: (f32, f32, f32) = (1.0, 1.0, 62.0); // left, top, side, in units

/// Unit coordinates (logo space) to pixel coordinates. `inset` is the empty margin,
/// as a fraction of `size`, on each side (macOS draws the 18 pt design in a 22 pt box).
#[cfg(test)]
fn to_px(size: u32, inset: f32, ux: f32, uy: f32) -> (f32, f32) {
    let pad = size as f32 * inset;
    let s = (size as f32 - 2.0 * pad) / FRAME.2;
    (pad + (ux - FRAME.0) * s, pad + (uy - FRAME.1) * s)
}

fn to_unit(size: u32, inset: f32, px: f32, py: f32) -> (f32, f32) {
    let pad = size as f32 * inset;
    let s = (size as f32 - 2.0 * pad) / FRAME.2;
    ((px - pad) / s + FRAME.0, (py - pad) / s + FRAME.1)
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Straight-alpha "source over destination".
fn over(dst: ([f32; 3], f32), src: [f32; 3], a: f32) -> ([f32; 3], f32) {
    let (dc, da) = dst;
    let out_a = a + da * (1.0 - a);
    if out_a <= 0.0 {
        return ([0.0; 3], 0.0);
    }
    let c = |i: usize| (src[i] * a + dc[i] * da * (1.0 - a)) / out_a;
    ([c(0), c(1), c(2)], out_a)
}

/// One sample of the icon at unit point (x, y): colour and alpha.
fn sample(c: TrayColour, ink: Ink, x: f32, y: f32) -> ([f32; 3], f32) {
    let ink_rgb = ink.rgb();
    let mut px = ([0.0; 3], 0.0);
    let lit = lamp(c);
    let d_dot = ((x - 32.0).powi(2) + (y - 15.0).powi(2)).sqrt();
    if let Some([base, ..]) = lit {
        let t = d_dot / HALO_R;
        let a = if t < 0.5 { HALO_CENTRE + (HALO_HALF - HALO_CENTRE) * (t / 0.5) } else if t < 1.0 { HALO_HALF * (1.0 - t) / 0.5 } else { 0.0 };
        px = over(px, base, a.max(0.0));
    }
    // Stem: x 25..39, y 29..62, radius 7.
    let (cx, cy) = (x.clamp(32.0, 32.0), y.clamp(36.0, 55.0));
    if ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() <= 7.0 {
        let t = ((y - 29.0) / 33.0).clamp(0.0, 1.0); // 0 at the top of the stem
        let colour = match (lit, ink) {
            (Some([.., tint]), Ink::White) => if t < 0.55 { mix(tint, ink_rgb, t / 0.55) } else { ink_rgb },
            (Some([base, ..]), Ink::Black) => if t < 0.55 { mix(base, ink_rgb, 1.0 - HALO_CENTRE * (1.0 - t / 0.55)) } else { ink_rgb },
            (None, _) => ink_rgb,
        };
        px = over(px, colour, 1.0);
    }
    // Dot: radius 8.5; radial gradient from a point up and left of centre.
    if d_dot <= 8.5 {
        let colour = match lit {
            Some([_, hi, mid, lo, _]) => {
                let (fx, fy) = (32.0 - 8.5 + 0.4 * 17.0, 15.0 - 8.5 + 0.35 * 17.0);
                let t = (((x - fx).powi(2) + (y - fy).powi(2)).sqrt() / (0.7 * 17.0)).clamp(0.0, 1.0);
                if t < 0.4 { mix(hi, mid, t / 0.4) } else { mix(mid, lo, (t - 0.4) / 0.6) }
            }
            None => ink_rgb,
        };
        px = over(px, colour, 1.0);
    }
    px
}

/// The icon as straight RGBA pixels, `size` × `size`, 4×4 supersampled.
pub fn i_rgba(c: TrayColour, ink: Ink, size: u32, inset: f32) -> Vec<u8> {
    const N: u32 = 4;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..size {
        for px in 0..size {
            let (mut sum, mut alpha) = ([0.0f32; 3], 0.0f32);
            for sy in 0..N {
                for sx in 0..N {
                    let (ux, uy) = to_unit(size, inset, px as f32 + (sx as f32 + 0.5) / N as f32, py as f32 + (sy as f32 + 0.5) / N as f32);
                    let (rgb, a) = sample(c, ink, ux, uy);
                    for i in 0..3 {
                        sum[i] += rgb[i] * a;
                    }
                    alpha += a;
                }
            }
            let n = (N * N) as f32;
            let a = alpha / n;
            let rgb = if alpha > 0.0 { [sum[0] / alpha, sum[1] / alpha, sum[2] / alpha] } else { [0.0; 3] };
            out.extend_from_slice(&[rgb[0].round() as u8, rgb[1].round() as u8, rgb[2].round() as u8, (a * 255.0).round() as u8]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u32 = 32;

    fn at(px: &[u8], size: u32, inset: f32, ux: f32, uy: f32) -> [u8; 4] {
        let (x, y) = to_px(size, inset, ux, uy);
        let i = ((y as u32 * size + x as u32) * 4) as usize;
        [px[i], px[i + 1], px[i + 2], px[i + 3]]
    }

    #[test]
    fn has_the_right_size_and_clear_corners() {
        let px = i_rgba(TrayColour::Red, Ink::White, S, 0.0);
        assert_eq!(px.len(), (S * S * 4) as usize);
        assert_eq!(px[3], 0, "top-left corner is transparent");
        assert_eq!(px[px.len() - 1], 0, "bottom-right corner is transparent");
    }

    #[test]
    fn off_is_the_plain_i_in_ink_only() {
        for ink in [Ink::White, Ink::Black] {
            let px = i_rgba(TrayColour::Grey, ink, S, 0.0);
            let [r, g, b] = ink.rgb().map(|v| v.round() as u8);
            for p in px.chunks(4).filter(|p| p[3] > 0) {
                assert_eq!(&p[..3], &[r, g, b], "only the ink colour, no glow");
            }
            assert_eq!(at(&px, S, 0.0, 32.0, 15.0)[3], 255, "dot is solid");
            assert_eq!(at(&px, S, 0.0, 32.0, 50.0)[3], 255, "stem is solid");
            assert_eq!(at(&px, S, 0.0, 10.0, 15.0)[3], 0, "nothing beside the dot");
        }
    }

    #[test]
    fn lit_dot_glows_in_its_colour() {
        let red = i_rgba(TrayColour::Red, Ink::White, S, 0.0);
        let dot = at(&red, S, 0.0, 32.0, 15.0);
        assert!(dot[0] > 200 && dot[1] < 120 && dot[3] == 255, "red dot: {dot:?}");
        let halo = at(&red, S, 0.0, 32.0 - 10.5, 15.0);
        assert!(halo[3] > 15 && halo[3] < 200 && halo[0] > halo[1], "soft red halo beside the dot: {halo:?}");
        let green = at(&i_rgba(TrayColour::Green, Ink::White, S, 0.0), S, 0.0, 32.0, 15.0);
        assert!(green[1] > 180 && green[0] < 120, "green dot: {green:?}");
        let amber = at(&i_rgba(TrayColour::Amber, Ink::White, S, 0.0), S, 0.0, 32.0, 15.0);
        assert!(amber[0] > 220 && amber[1] > 140 && amber[2] < 140, "amber dot: {amber:?}");
    }

    #[test]
    fn stem_matches_the_bar_and_picks_up_the_light() {
        let dark_bar = i_rgba(TrayColour::Red, Ink::White, S, 0.0);
        let low = at(&dark_bar, S, 0.0, 32.0, 58.0);
        assert!(low[0] > 230 && low[1] > 230 && low[2] > 230, "white stem at the bottom: {low:?}");
        let top = at(&dark_bar, S, 0.0, 32.0, 31.0);
        assert!(top[0] as i32 - top[1] as i32 > 20, "pink near the lamp: {top:?}");

        let light_bar = i_rgba(TrayColour::Red, Ink::Black, S, 0.0);
        let low = at(&light_bar, S, 0.0, 32.0, 58.0);
        assert!(low[0] < 60 && low[1] < 60, "dark stem at the bottom: {low:?}");
        let top = at(&light_bar, S, 0.0, 32.0, 31.0);
        assert!(top[0] as i32 - top[1] as i32 > 40, "red near the lamp: {top:?}");
    }

    #[test]
    fn the_i_fills_most_of_the_icon_height() {
        let px = i_rgba(TrayColour::Grey, Ink::White, S, 0.0);
        let rows: Vec<u32> = (0..S).filter(|y| (0..S).any(|x| px[((y * S + x) * 4 + 3) as usize] > 128)).collect();
        let tall = rows.last().unwrap() - rows.first().unwrap() + 1;
        assert!(tall as f32 >= 0.85 * S as f32, "the i is {tall} of {S} px tall");
    }

    #[test]
    fn inset_leaves_an_empty_margin() {
        let size = 44;
        let px = i_rgba(TrayColour::Red, Ink::White, size, 2.0 / 22.0);
        for y in 0..size {
            for x in 0..size {
                if x < 3 || y < 3 || x >= size - 3 || y >= size - 3 {
                    assert_eq!(px[((y * size + x) * 4 + 3) as usize], 0, "margin pixel ({x},{y}) is empty");
                }
            }
        }
        assert_eq!(at(&px, size, 2.0 / 22.0, 32.0, 15.0)[3], 255, "the dot is still drawn");
    }
}
