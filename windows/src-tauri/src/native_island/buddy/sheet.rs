// The native half of CI's side-by-side check of desktop Groovy (Rust UI stage
// 6): every cell of scripts/buddy-compare.json (a look, its stage, what he
// wears and the user's colours, a turn) drawn by the native engine into one
// PNG, still, as share.ts's still Groovy is. scripts/buddy-compare.mjs draws
// the same cells with the web's BotEngine and lays the two side by side.

use super::engine::{Appearance, Engine};
use super::outfits::combine;

pub const CELL: f32 = 160.0;
pub const COLS: usize = 4;
const CELLS: &str = include_str!("../../../../scripts/buddy-compare.json");

#[derive(Clone, Debug)]
pub struct Cell {
    /// The cell's label (the web half writes it; the tests name a failing cell by it).
    #[cfg_attr(not(test), allow(dead_code))]
    pub name: String,
    pub look: String,
    pub stage: u32,
    pub worn: Vec<String>,
    pub appearance: Appearance,
    pub yaw: f32,
    pub pitch: f32,
}

pub fn cells() -> Vec<Cell> {
    let v: serde_json::Value = serde_json::from_str(CELLS).unwrap_or_default();
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|c| {
                    let layers: Vec<String> = c["appearance"]["layers"].as_array().map(|l| l.iter().filter_map(|s| s.as_str().map(String::from)).collect()).unwrap_or_default();
                    Cell {
                        name: c["name"].as_str().unwrap_or("").to_string(),
                        look: c["look"].as_str().unwrap_or("night").to_string(),
                        stage: c["stage"].as_u64().unwrap_or(0) as u32,
                        worn: combine(&layers),
                        appearance: Appearance::from_json(&c["appearance"]),
                        yaw: c["yaw"].as_f64().unwrap_or(0.0) as f32,
                        pitch: c["pitch"].as_f64().unwrap_or(0.0) as f32,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A still Groovy for a cell: dressed at once, one sixtieth of a second in, posed.
pub fn engine_for(c: &Cell) -> Engine {
    let mut e = Engine::new(0.0, 1);
    e.set_appearance(c.appearance);
    e.set_look(&c.look, c.stage, false);
    e.set_outfit(c.worn.first().map_or("none", String::as_str), false);
    e.layers = c.worn.iter().skip(1).cloned().collect();
    e.set_state("idle", true);
    e.update(1.0 / 60.0, 1.0 / 60.0);
    e.pose(c.yaw, c.pitch);
    e
}

/// The sheet's size for `n` cells.
pub fn size(n: usize) -> (u32, u32) {
    let rows = n.div_ceil(COLS).max(1);
    ((CELL as usize * COLS) as u32, (CELL as usize * rows) as u32)
}

/// Draws every cell into a PNG at `path` (Windows: Direct2D, as his window draws him).
#[cfg(windows)]
pub fn save(path: &std::path::Path) -> Result<usize, String> {
    use super::d2d::D2d;
    use super::paint::{Ctx, Mat, Paint, Path, Rgba};
    let list = cells();
    let (w, h) = size(list.len());
    let mut d2d = D2d::new().ok_or("no Direct2D")?;
    let png = unsafe {
        let Some((dc, bitmap, bits)) = crate::native_island::win::section(w, h) else { return Err("no bitmap".into()) };
        let drawn = d2d.frame(dc, w, h, |d| {
            let mut c = Ctx::new(d, Mat::ID);
            c.fill(&Path::rect(0.0, 0.0, w as f32, h as f32), &Paint::Solid(Rgba::rgb8(0x23, 0x26, 0x2d, 1.0)));
            drop(c);
            for (i, cell) in list.iter().enumerate() {
                let (x, y) = ((i % COLS) as f32 * CELL, (i / COLS) as f32 * CELL);
                let e = engine_for(cell);
                let mut c = Ctx::new(d, Mat([1.0, 0.0, 0.0, 1.0, x, y]));
                e.paint(&mut c, CELL, CELL);
            }
        });
        let px = std::slice::from_raw_parts(bits, (w * h * 4) as usize).to_vec();
        let _ = windows::Win32::Graphics::Gdi::DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(bitmap.0));
        let _ = windows::Win32::Graphics::Gdi::DeleteDC(dc);
        if !drawn {
            return Err("not drawn".into());
        }
        crate::native_island::settings::share_os::encode(&px, w, h)?
    };
    std::fs::write(path, &png).map_err(|e| e.to_string())?;
    Ok(list.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_island::buddy::paint::{Ctx, Mat, Recorder};

    #[test]
    fn every_cell_reads_and_draws_dressed() {
        let list = cells();
        assert_eq!(list.len(), 12);
        assert_eq!(size(list.len()), (640, 480));
        for c in &list {
            let e = engine_for(c);
            assert_eq!(e.outfit, c.worn.first().cloned().unwrap_or_default(), "{}", c.name);
            let mut r = Recorder::default();
            {
                let mut x = Ctx::new(&mut r, Mat::ID);
                e.paint(&mut x, CELL, CELL);
            }
            assert_eq!(r.clips, 0, "{}", c.name);
            assert!(r.fills > 10, "{}", c.name);
        }
        assert!(list.iter().any(|c| c.appearance.body.is_some()));
        assert_eq!(list[1].worn, vec!["bucketHat", "roundSpecs", "leafScarf"]);
    }
}
