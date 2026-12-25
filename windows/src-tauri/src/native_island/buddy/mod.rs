// Groovy on the desktop, native (Rust UI stage 6): BotEngine's drawing and
// moves (engine.rs, over paint.rs's small canvas), the island's half of his
// life cycle (logic.rs), and on Windows his layered window drawn with
// Direct2D (d2d.rs, win.rs) and the glue to desktop.rs (glue.rs).
#![cfg_attr(not(windows), allow(dead_code))]

pub mod engine;
pub mod logic;
pub mod paint;
