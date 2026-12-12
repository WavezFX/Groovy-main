// The native home (Rust UI stage 2, docs/plan/RUST_UI_MIGRATION.md): the
// island's home view — "Up next", the tiles in pages of eight, the page dots
// and the shared capsule tooltip — drawn without WebView2, behind Settings →
// Island → "Native island (preview)". What isn't native yet (the chat, the grown
// cards, Settings) opens the web island on that view.

pub mod model;
pub mod face;
pub mod layout;
pub mod paint;
