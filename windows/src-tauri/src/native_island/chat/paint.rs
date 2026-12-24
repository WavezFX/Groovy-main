// Fills the native chat's capsules onto the canvas (premultiplied BGRA, device
// px): the same glass, edges and accent as the home (home/paint.rs Look), the
// backdrop behind them, his face. The text goes on top afterwards, drawn by
// DirectWrite on Windows (win.rs), so this has no platform code.

use super::layout::{Fill, Frame, Ink, Shape, H, W};
use crate::native_island::draw::{self, Canvas, Pose, Rect, Rgba};
use crate::native_island::home::paint::{rgb, Backdrop, Look};

const FG1: Rgba = Rgba::rgb8(0xf5, 0xf6, 0xf8, 1.0);
const FG3: Rgba = Rgba::rgb8(0xb8, 0xbd, 0xc5, 1.0);
const SURFACE_2: Rgba = Rgba(1.0, 1.0, 1.0, 0.08);
const SURFACE_3: Rgba = Rgba(1.0, 1.0, 1.0, 0.14);

/// A text's colour.
/// A call's green (the web call bar's `--green`).
pub const GREEN: Rgba = Rgba(0.22, 0.83, 0.47, 1.0);

pub fn ink(i: Ink, look: &Look) -> Rgba {
    match i {
        Ink::Fg1 => FG1,
        Ink::Fg3 => FG3,
        Ink::OnAccent => Rgba(1.0, 1.0, 1.0, 1.0),
        Ink::Link => look.accent.mix(Rgba(1.0, 1.0, 1.0, 1.0), 0.35),
        Ink::Error => Rgba::rgb8(0xff, 0x8a, 0x94, 1.0),
    }
}

fn sc(r: Rect, k: f32) -> Rect {
    Rect { x: r.x * k, y: r.y * k, w: r.w * k, h: r.h * k }
}

fn cap(c: &mut Canvas, r: Rect, rad: f32, fill: Rgba, edge: Option<Rgba>) {
    c.squircle(r, rad, rad, fill);
    if let Some(e) = edge {
        c.squircle_rim(r, rad, rad, e);
    }
}

/// The panel behind everything with Backdrop Soft or Solid (None: the capsules float).
pub fn panel() -> Rect {
    Rect { x: 0.0, y: 0.0, w: W, h: H }
}

pub fn paint(c: &mut Canvas, f: &Frame, look: &Look, k: f32) {
    c.clip = None;
    c.clear();
    let rp = 22.0 * k;
    match look.backdrop {
        Backdrop::None => {}
        Backdrop::Soft => cap(c, sc(panel(), k), rp, Rgba::rgb8(20, 22, 28, if look.blur { 0.28 } else { 0.9 }), Some(Rgba(1.0, 1.0, 1.0, 0.1))),
        Backdrop::Solid => cap(c, sc(panel(), k), rp, Rgba::rgb8(0x0b, 0x0c, 0x0e, 1.0), Some(Rgba(1.0, 1.0, 1.0, 0.08))),
    }
    for (shape, clip) in &f.shapes {
        c.clip = clip.map(|r| ((r.x * k).floor().max(0.0) as u32, (r.y * k).floor().max(0.0) as u32, ((r.x + r.w) * k).ceil() as u32, ((r.y + r.h) * k).ceil() as u32));
        match *shape {
            Shape::Face { cx, cy, d } => {
                let clip = clip.map_or(Rect { x: 0.0, y: 0.0, w: W * k, h: H * k }, |r| sc(r, k));
                draw::groovy(c, (cx * k, cy * k), d * k, &look.palette, &Pose::default(), clip);
            }
            Shape::Cap { r, rad, fill } => {
                let (r, rad) = (sc(r, k), rad * k);
                match fill {
                    Fill::Glass => cap(c, r, rad, look.cap(), Some(look.edge())),
                    Fill::Mine => cap(c, r, rad, look.accent.alpha(0.88), Some(look.accent.mix(Rgba(1.0, 1.0, 1.0, 1.0), 0.3).alpha(0.5))),
                    Fill::Error => cap(c, r, rad, Rgba::rgb8(0x3a, 0x12, 0x18, if look.blur { 0.78 } else { 1.0 }), Some(Rgba::rgb8(0xff, 0x5a, 0x66, 0.4))),
                    Fill::Code => cap(c, r, rad, Rgba(0.0, 0.0, 0.0, 0.34), Some(Rgba(1.0, 1.0, 1.0, 0.07))),
                    Fill::Quiet(on) => cap(c, r, rad, if on { SURFACE_3 } else { SURFACE_2 }, None),
                    Fill::Accent(on) => cap(c, r, rad, if on { look.accent.mix(Rgba(1.0, 1.0, 1.0, 1.0), 0.14) } else { look.accent }, None),
                    Fill::Chip(color, on) => {
                        if on {
                            cap(c, r, rad, rgb(color).alpha(0.22), Some(rgb(color).alpha(0.6)));
                        } else {
                            cap(c, r, rad, SURFACE_2, None);
                        }
                    }
                    Fill::Dot(color) => c.squircle(r, rad, rad, rgb(color)),
                    Fill::Line => c.squircle(r, rad.max(0.5), rad.max(0.5), Rgba(1.0, 1.0, 1.0, 0.12)),
                    Fill::Caret => c.squircle(r, rad, rad, look.accent),
                    Fill::Typing => c.squircle(r, rad, rad, FG3.alpha(0.8)),
                    Fill::Green(on) => c.squircle(r, rad, rad, if on { GREEN.mix(Rgba(1.0, 1.0, 1.0, 1.0), 0.14) } else { GREEN }),
                    Fill::CallPill => cap(c, r, rad, Rgba::rgb8(0x0c, 0x2a, 0x18, if look.blur { 0.8 } else { 1.0 }), Some(GREEN.alpha(0.85))),
                    Fill::End(on) => cap(c, r, rad, Rgba::rgb8(0x4a, 0x16, 0x1c, if on { 1.0 } else { 0.85 }), Some(Rgba::rgb8(0xff, 0x5a, 0x66, 0.35))),
                }
            }
        }
    }
    c.clip = None;
}

#[cfg(test)]
mod tests {
    use super::super::layout::{frame, tests::{view, Fake}};
    use super::super::model::{Chat, Message};
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn your_capsule_is_in_the_accent_his_in_glass_and_nothing_is_drawn_outside_the_capsules() {
        let mut chat = Chat::default();
        chat.messages = vec![Message::mine("Hi there"), Message::reply("Hello.")];
        let none = HashMap::new();
        let f = frame(&view(&chat, false, &none, &[]), &mut Fake);
        let look = Look { blur: true, backdrop: Backdrop::None, accent: Rgba::rgb8(0xf2, 0x9b, 0x38, 1.0), palette: draw::palette("ember") };
        let k = 1.5;
        let mut c = Canvas::new((W * k) as u32, (H * k) as u32);
        paint(&mut c, &f, &look, k);
        let mine = f.shapes.iter().find_map(|(s, _)| if let Shape::Cap { r, fill: Fill::Mine, .. } = s { Some(*r) } else { None }).unwrap();
        let (x, y) = (((mine.x + mine.w / 2.0) * k) as u32, ((mine.y + mine.h / 2.0) * k) as u32);
        let i = ((y * c.w + x) * 4) as usize;
        assert!(c.px[i + 2] > c.px[i], "orange: red over blue ({:?})", &c.px[i..i + 4]);
        // Between the header and the first capsule nothing is drawn (Backdrop None: they float).
        assert_eq!(c.alpha((2.0 * k) as u32, ((super::super::layout::log().y + 2.0) * k) as u32), 0);
        // Solid fills the panel.
        let solid = Look { backdrop: Backdrop::Solid, ..look };
        paint(&mut c, &f, &solid, k);
        assert_eq!(c.alpha((W * k / 2.0) as u32, ((super::super::layout::log().y + 2.0) * k) as u32), 255);
    }
}
