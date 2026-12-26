// The weekly recap's share picture, drawn natively (Windows): share.rs's layout
// painted with Direct2D and DirectWrite into a 1080 × 1920 DIB, Groovy by the
// ported engine, encoded as PNG (the png crate, already in the tree) and saved
// where recap_save_png saves the page's. Nothing stays loaded afterwards.

use tauri::{AppHandle, Manager};

use super::cards::{previous_week_start, summarize, week_range};
use super::share::{layout, Align, Measure, Op, SHARE_H, SHARE_W};
use crate::native_island::buddy::d2d::D2d;
use crate::native_island::buddy::engine::Engine;
use crate::native_island::buddy::paint::{Ctx, Mat, Paint, Path, Rgba};

struct Dw<'a>(&'a D2d);

impl Measure for Dw<'_> {
    fn width(&mut self, text: &str, size: f32, weight: u32, mono: bool) -> f32 {
        self.0.measure(text, size, weight, mono).0
    }
}

/// Draws last week's picture and saves it. Where it went, or why not.
pub fn save(app: &AppHandle) -> Result<String, String> {
    let history = serde_json::to_value(crate::recap::recap_history(app.state(), 0)).unwrap_or_default();
    let off = super::cards_os::local_offset();
    let from = previous_week_start(crate::db::now(), off);
    let week = summarize(&history, from, off).ok_or_else(|| crate::i18n::t("No activity last week"))?;
    let hide = history["prefs"]["hideProjects"] == true;
    save_week(app, &week, from, off, hide)
}

/// CI (the native tour): the picture of a made-up week, for its screenshot.
#[cfg(feature = "ci")]
pub fn save_sample(app: &AppHandle) -> Result<String, String> {
    let off = super::cards_os::local_offset();
    let from = previous_week_start(crate::db::now(), off);
    let week = super::cards::Week {
        total_minutes: 754,
        sessions: 23,
        files: 140,
        added: 3200,
        removed: 900,
        commands: 77,
        questions: 2,
        allowed: 12,
        denied: 1,
        top_agent: Some("Claude Code".into()),
        top_project: Some("groovy".into()),
        busiest: Some(2),
        longest_minutes: 95,
    };
    save_week(app, &week, from, off, false)
}

fn save_week(app: &AppHandle, week: &super::cards::Week, from: i64, off: i64, hide: bool) -> Result<String, String> {
    let mut d2d = D2d::new().ok_or_else(|| crate::i18n::t("The image could not be read."))?;
    let ops = layout(week, &week_range(from, off), hide, &mut Dw(&d2d));
    let (w, h) = (SHARE_W as u32, SHARE_H as u32);
    let png = unsafe {
        let Some((dc, bitmap, bits)) = crate::native_island::win::section(w, h) else { return Err(crate::i18n::t("The image could not be read.")) };
        let look = app.state::<crate::Shared>().settings.lock().unwrap().groovy_look.clone();
        let drawn = d2d.frame(dc, w, h, |d| paint(d, &ops, &look));
        let px = std::slice::from_raw_parts(bits, (w * h * 4) as usize).to_vec();
        let _ = windows::Win32::Graphics::Gdi::DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(bitmap.0));
        let _ = windows::Win32::Graphics::Gdi::DeleteDC(dc);
        if !drawn {
            return Err(crate::i18n::t("The image could not be read."));
        }
        encode(&px, w, h)?
    };
    let (y, m, d) = super::cards::civil((from + off).div_euclid(86_400));
    let path = crate::recap::save_png_bytes(&app.state::<crate::recap::Store>(), &png, &format!("{y}-{m:02}-{d:02}"))?;
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    crate::log::line(format!("native recap: share picture saved ({} KB)", png.len() / 1024));
    Ok(name)
}

fn paint(d: &mut D2d, ops: &[Op], look: &str) {
    for op in ops {
        match op {
            Op::Ground => {
                let mut c = Ctx::new(d, Mat::ID);
                let all = Path::rect(0.0, 0.0, SHARE_W, SHARE_H);
                c.fill(&all, &Paint::Solid(Rgba::rgb8(0x0B, 0x0C, 0x0E, 1.0)));
                let glow = Paint::Radial {
                    centre: (SHARE_W / 2.0, SHARE_H * 0.75),
                    r0: 0.0,
                    r1: 900.0,
                    stops: vec![(0.0, Rgba::rgb8(99, 102, 241, 0.3)), (0.65, Rgba::rgb8(99, 102, 241, 0.0)), (1.0, Rgba::rgb8(99, 102, 241, 0.0))],
                };
                c.fill(&all, &glow);
            }
            Op::Rect { x, y, w, h, color } => Ctx::new(d, Mat::ID).fill(&Path::rect(*x, *y, *w, *h), &Paint::Solid(*color)),
            Op::RoundRect { x, y, w, h, r, color } => Ctx::new(d, Mat::ID).fill(&Path::round_rect(*x, *y, *w, *h, *r), &Paint::Solid(*color)),
            Op::Text(t) => {
                let (tw, th) = d.measure(&t.text, t.size, t.weight, t.mono);
                let x = match t.align {
                    Align::Left => t.x,
                    Align::Center => t.x - tw / 2.0,
                    Align::Right => t.x - tw,
                };
                let y = if t.middle { t.y - th / 2.0 } else { t.y };
                d.text_at(&t.text, x, y, t.size, t.weight, t.mono, t.color);
            }
            Op::Groovy { cx, top, size } => {
                // A still Groovy, as drawMochi: idle, one sixtieth of a second in.
                let mut e = Engine::new(0.0, 1);
                e.set_look(look, 0, false);
                e.set_state("idle", true);
                e.update(1.0 / 60.0, 1.0 / 60.0);
                let mut c = Ctx::new(d, Mat([1.0, 0.0, 0.0, 1.0, cx - size / 2.0, *top]));
                e.paint(&mut c, *size, *size);
            }
        }
    }
}

/// Premultiplied BGRA → straight RGBA PNG.
pub(crate) fn encode(px: &[u8], w: u32, h: u32) -> Result<Vec<u8>, String> {
    let mut rgba = Vec::with_capacity(px.len());
    for p in px.chunks_exact(4) {
        let a = p[3] as u32;
        let un = |c: u8| if a == 0 { 0 } else { ((c as u32 * 255 + a / 2) / a).min(255) as u8 };
        rgba.extend_from_slice(&[un(p[2]), un(p[1]), un(p[0]), p[3]]);
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().map_err(|e| e.to_string())?;
        wr.write_image_data(&rgba).map_err(|e| e.to_string())?;
    }
    Ok(out)
}
