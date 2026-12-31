// The live Screen tab's pure parts (docs/IPHONE_WEB.md, "Screen"): which parts of the picture
// changed, how fast and how sharp to send it over the link the phone has, where a tap lands on the
// desktop, how much input a phone may send, and the "show me my laptop screen" fast path.

use std::time::Duration;

/// Tiles compared between frames, in stream pixels.
pub const TILE: u32 = 64;
/// More than this share of tiles changed: one whole frame is cheaper than many pieces.
const WHOLE_SHARE: f32 = 0.55;
pub const MAX_FPS: f32 = 15.0;
pub const MIN_FPS: f32 = 2.0;
/// Frames on the wire not yet acknowledged by the phone.
pub const MAX_IN_FLIGHT: u32 = 2;
/// The widest picture streamed (a phone screen zoomed in asks for more, up to this).
pub const MAX_STREAM_W: u32 = 1920;
pub const MIN_STREAM_W: u32 = 480;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// The stream size for a monitor `mw`×`mh` when the phone wants about `want_w` pixels across.
pub fn stream_size(mw: u32, mh: u32, want_w: u32, scale: f32) -> (u32, u32) {
    if mw == 0 || mh == 0 {
        return (0, 0);
    }
    let w = ((want_w as f32 * scale.clamp(0.4, 1.0)) as u32).clamp(MIN_STREAM_W, MAX_STREAM_W).min(mw);
    let h = ((mh as u64 * w as u64) / mw as u64).max(1) as u32;
    // Even sizes keep JPEG's chroma blocks tidy.
    (w & !1, (h & !1).max(2))
}

/// The tiles of an RGB frame (`w`×`h`, 3 bytes a pixel) that differ from `prev`, merged into
/// rectangles: runs along each tile row, joined with the row below when they line up. The whole
/// frame when there is no previous one, its size changed, or most of it changed. Empty: nothing did.
pub fn changed_rects(prev: Option<&[u8]>, cur: &[u8], w: u32, h: u32) -> Vec<Rect> {
    let whole = vec![Rect { x: 0, y: 0, w, h }];
    let Some(prev) = prev.filter(|p| p.len() == cur.len()) else { return whole };
    let (tx, ty) = (w.div_ceil(TILE), h.div_ceil(TILE));
    let mut dirty = vec![false; (tx * ty) as usize];
    let stride = (w * 3) as usize;
    for j in 0..ty {
        let (y0, y1) = (j * TILE, ((j + 1) * TILE).min(h));
        for i in 0..tx {
            let (x0, x1) = ((i * TILE * 3) as usize, (((i + 1) * TILE).min(w) * 3) as usize);
            dirty[(j * tx + i) as usize] = (y0..y1).any(|y| {
                let o = y as usize * stride;
                prev[o + x0..o + x1] != cur[o + x0..o + x1]
            });
        }
    }
    let n = dirty.iter().filter(|d| **d).count();
    if n == 0 {
        return Vec::new();
    }
    if n as f32 > WHOLE_SHARE * dirty.len() as f32 {
        return whole;
    }
    // Runs per tile row, in tiles.
    let mut out: Vec<(u32, u32, u32, u32)> = Vec::new(); // (i0, i1, j0, j1) in tiles, exclusive ends
    for j in 0..ty {
        let mut i = 0;
        while i < tx {
            if !dirty[(j * tx + i) as usize] {
                i += 1;
                continue;
            }
            let i0 = i;
            while i < tx && dirty[(j * tx + i) as usize] {
                i += 1;
            }
            match out.iter_mut().find(|r| r.0 == i0 && r.1 == i && r.3 == j) {
                Some(r) => r.3 = j + 1,
                None => out.push((i0, i, j, j + 1)),
            }
        }
    }
    out.into_iter()
        .map(|(i0, i1, j0, j1)| {
            let (x, y) = (i0 * TILE, j0 * TILE);
            Rect { x, y, w: (i1 * TILE).min(w) - x, h: (j1 * TILE).min(h) - y }
        })
        .collect()
}

/// One rectangle of an RGB frame, copied out as BGR rows (what Windows' JPEG encoder takes).
pub fn crop_bgr(cur: &[u8], w: u32, r: Rect) -> Vec<u8> {
    let mut out = Vec::with_capacity((r.w * r.h * 3) as usize);
    for y in r.y..r.y + r.h {
        let o = ((y * w + r.x) * 3) as usize;
        for p in cur[o..o + (r.w * 3) as usize].chunks_exact(3) {
            out.extend_from_slice(&[p[2], p[1], p[0]]);
        }
    }
    out
}

/// A frame piece's header on the wire: 16 bytes, little-endian, then the JPEG.
/// seq u32, x u16, y u16, w u16, h u16, frame w u16, frame h u16.
pub fn piece_header(seq: u32, r: Rect, fw: u32, fh: u32) -> [u8; 16] {
    let mut b = [0u8; 16];
    b[0..4].copy_from_slice(&seq.to_le_bytes());
    for (i, v) in [r.x, r.y, r.w, r.h, fw, fh].iter().enumerate() {
        b[4 + i * 2..6 + i * 2].copy_from_slice(&(*v as u16).to_le_bytes());
    }
    b
}

/// How fast and how sharp to stream, from how the phone's acknowledgements come back.
#[derive(Debug, Clone)]
pub struct Pace {
    pub fps: f32,
    pub quality: f32,
    /// Share of the asked width actually streamed (lower on a weak link).
    pub scale: f32,
    rtt_ms: f32,
}

impl Default for Pace {
    fn default() -> Self {
        Pace { fps: 10.0, quality: 0.6, scale: 1.0, rtt_ms: 80.0 }
    }
}

impl Pace {
    /// One frame acknowledged `rtt` after it was sent, `bytes` long.
    pub fn acked(&mut self, rtt: Duration, bytes: usize) {
        let ms = rtt.as_secs_f32() * 1000.0;
        self.rtt_ms = self.rtt_ms * 0.7 + ms * 0.3;
        // Throughput the link showed for this frame, bytes per second.
        let bps = bytes as f32 / rtt.as_secs_f32().max(0.005);
        if self.rtt_ms > 400.0 || bps < 150_000.0 {
            self.fps = (self.fps * 0.75).max(MIN_FPS);
            self.quality = (self.quality - 0.05).max(0.3);
            self.scale = (self.scale - 0.1).max(0.5);
        } else if self.rtt_ms < 150.0 {
            self.fps = (self.fps + 1.0).min(MAX_FPS);
            self.quality = (self.quality + 0.02).min(0.75);
            self.scale = (self.scale + 0.05).min(1.0);
        }
    }

    pub fn interval(&self) -> Duration {
        Duration::from_secs_f32(1.0 / self.fps.clamp(MIN_FPS, MAX_FPS))
    }

    pub fn rtt_ms(&self) -> f32 {
        self.rtt_ms
    }
}

/// A monitor on the desktop, in physical pixels (Groovy is per-monitor DPI aware).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Monitor {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
}

/// Where a tap at (`nx`, `ny`) (0..1 across the streamed monitor) lands on the desktop, in
/// physical pixels. The stream's scale and the monitor's DPI don't matter: the phone sends
/// fractions of the picture, and the picture is the whole monitor.
pub fn map_point(m: Monitor, nx: f64, ny: f64) -> Option<(i32, i32)> {
    if !nx.is_finite() || !ny.is_finite() || !(0.0..=1.0).contains(&nx) || !(0.0..=1.0).contains(&ny) || m.width == 0 || m.height == 0 {
        return None;
    }
    let x = m.left + ((nx * m.width as f64).floor() as i32).min(m.width as i32 - 1);
    let y = m.top + ((ny * m.height as f64).floor() as i32).min(m.height as i32 - 1);
    Some((x, y))
}

/// Input from a phone: a token bucket (taps, keys, scroll steps) plus a cap on typed text.
#[derive(Debug, Clone)]
pub struct InputLimit {
    tokens: f32,
    last_ms: u64,
}

pub const INPUT_PER_SEC: f32 = 40.0;
pub const INPUT_BURST: f32 = 80.0;
pub const MAX_TYPED: usize = 1000;

impl InputLimit {
    pub fn new(now_ms: u64) -> Self {
        InputLimit { tokens: INPUT_BURST, last_ms: now_ms }
    }
    pub fn allow(&mut self, now_ms: u64, cost: f32) -> bool {
        let dt = now_ms.saturating_sub(self.last_ms) as f32 / 1000.0;
        self.last_ms = now_ms;
        self.tokens = (self.tokens + dt * INPUT_PER_SEC).min(INPUT_BURST);
        if self.tokens >= cost {
            self.tokens -= cost;
            true
        } else {
            false
        }
    }
}

/// The shortcut keys the phone offers, by name.
pub const KEYS: [&str; 10] = ["esc", "enter", "tab", "backspace", "copy", "paste", "undo", "alttab", "win", "selectall"];

/// "Show me my laptop screen", "let me see my PC"…: opens the Screen tab with no AI turn.
pub fn wants_screen(text: &str) -> bool {
    let t: String = text.to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == ' ' { c } else { ' ' }).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let t = t.trim_start_matches("hey groovy ").trim_start_matches("groovy ").trim_start_matches("please ").trim_start_matches("can you ").trim_start_matches("could you ");
    let things = ["screen", "laptop", "pc", "computer", "desktop", "monitor"];
    let asks = ["show me", "let me see", "i want to see", "can i see", "open", "view", "see", "watch", "share", "stream", "look at"];
    let starts = asks.iter().find(|a| t.starts_with(*a));
    let Some(ask) = starts else { return false };
    let rest = &t[ask.len()..];
    // Short requests only: "show me the screen of the laptop where I left the doc" is still fine, a long essay isn't.
    rest.split(' ').count() <= 8
        && things.iter().any(|w| rest.split(' ').any(|x| x == *w || x == format!("{w}s")))
        && !rest.contains("phone screen")
        && !t.contains("screenshot")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(w: u32, h: u32, v: u8) -> Vec<u8> {
        vec![v; (w * h * 3) as usize]
    }

    #[test]
    fn nothing_changed_sends_nothing() {
        let a = frame(256, 128, 10);
        assert!(changed_rects(Some(&a), &a, 256, 128).is_empty());
        assert_eq!(changed_rects(None, &a, 256, 128), vec![Rect { x: 0, y: 0, w: 256, h: 128 }]);
    }

    #[test]
    fn one_changed_pixel_sends_its_tile() {
        let a = frame(256, 200, 10);
        let mut b = a.clone();
        let (x, y) = (130u32, 70u32);
        b[((y * 256 + x) * 3) as usize] = 99;
        assert_eq!(changed_rects(Some(&a), &b, 256, 200), vec![Rect { x: 128, y: 64, w: 64, h: 64 }]);
        // The last tile row is cut to the frame.
        let mut c = a.clone();
        c[((199 * 256 + 5) * 3) as usize] = 1;
        assert_eq!(changed_rects(Some(&a), &c, 256, 200), vec![Rect { x: 0, y: 192, w: 64, h: 8 }]);
    }

    #[test]
    fn neighbouring_tiles_merge_and_a_big_change_is_whole() {
        let (w, h) = (512u32, 512u32);
        let a = frame(w, h, 0);
        let mut b = a.clone();
        for y in 0..128u32 {
            for x in 0..128u32 {
                b[((y * w + x) * 3) as usize] = 5;
            }
        }
        assert_eq!(changed_rects(Some(&a), &b, w, h), vec![Rect { x: 0, y: 0, w: 128, h: 128 }]);
        let c = frame(w, h, 7);
        assert_eq!(changed_rects(Some(&a), &c, w, h), vec![Rect { x: 0, y: 0, w, h }]);
    }

    #[test]
    fn crops_as_bgr() {
        let mut f = frame(4, 2, 0);
        f[((1 * 4 + 2) * 3) as usize..((1 * 4 + 2) * 3 + 3) as usize].copy_from_slice(&[1, 2, 3]);
        assert_eq!(crop_bgr(&f, 4, Rect { x: 2, y: 1, w: 1, h: 1 }), vec![3, 2, 1]);
    }

    #[test]
    fn a_slow_link_slows_down_and_a_fast_one_speeds_up() {
        let mut p = Pace::default();
        for _ in 0..10 {
            p.acked(Duration::from_millis(900), 60_000);
        }
        assert!(p.fps <= 3.0 && p.quality <= 0.35 && p.scale <= 0.55, "{p:?}");
        for _ in 0..40 {
            p.acked(Duration::from_millis(30), 60_000);
        }
        assert_eq!(p.fps, MAX_FPS);
        assert!(p.interval() >= Duration::from_millis(66));
    }

    #[test]
    fn taps_map_across_dpi_and_monitors() {
        // A 4K monitor at 200 % to the left of the primary: physical pixels, negative origin.
        let left = Monitor { left: -3840, top: -400, width: 3840, height: 2160 };
        assert_eq!(map_point(left, 0.0, 0.0), Some((-3840, -400)));
        assert_eq!(map_point(left, 0.5, 0.5), Some((-1920, 680)));
        assert_eq!(map_point(left, 1.0, 1.0), Some((-1, 1759)));
        let primary = Monitor { left: 0, top: 0, width: 1920, height: 1080 };
        assert_eq!(map_point(primary, 0.25, 0.75), Some((480, 810)));
        assert_eq!(map_point(primary, 1.2, 0.5), None);
        assert_eq!(map_point(primary, f64::NAN, 0.5), None);
    }

    #[test]
    fn stream_size_keeps_the_aspect() {
        assert_eq!(stream_size(3840, 2160, 1170, 1.0), (1170, 658));
        assert_eq!(stream_size(1280, 720, 3000, 1.0), (1280, 720));
        assert_eq!(stream_size(1920, 1080, 100, 1.0).0, MIN_STREAM_W);
    }

    #[test]
    fn input_is_rate_limited() {
        let mut l = InputLimit::new(0);
        let n = (0..200).filter(|_| l.allow(0, 1.0)).count();
        assert_eq!(n, INPUT_BURST as usize);
        assert!(l.allow(1000, 1.0), "it refills");
    }

    #[test]
    fn show_me_my_screen_is_a_fast_path() {
        for s in ["Show me my laptop screen", "let me see my PC", "show me the screen", "Hey Groovy, show me my computer!", "can I see my desktop?", "view my laptop", "open my screen"] {
            assert!(wants_screen(s), "{s}");
        }
        for s in ["take a screenshot of my laptop screen", "show me the weather", "what's on my screen?", "open Chrome", "show me my phone screen", "see you later"] {
            assert!(!wants_screen(s), "{s}");
        }
    }
}
