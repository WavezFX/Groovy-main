//! egui/eframe 0.38 spike: a transparent, always-on-top window holding
//! floating capsules (top bar, chat bubbles, a code block, input pill + accent
//! Send). Renderer: glow (feature `glow`) or wgpu (feature `gpu`). The input
//! pill is a real squircle (an epaint path); bubbles are rounded frames.
//! Escape writes stats (SPIKE_STATS) and exits.
#![windows_subsystem = "windows"]

use eframe::egui::{self, Color32, CornerRadius, Margin, Pos2, Stroke, Vec2};
use std::time::Instant;

include!("../../common/content.rs");

const ACCENT: Color32 = Color32::from_rgb(0x81, 0x8C, 0xF8);
const GLASS: Color32 = Color32::from_rgba_premultiplied(16, 16, 21, 219);
const EDGE: Color32 = Color32::from_rgba_premultiplied(31, 31, 31, 31);

struct Spike {
    messages: Vec<(bool, String)>,
    input: String,
    typed: String,
    frames: usize,
    frame_ms: Vec<f32>,
}

/// A superellipse-like squircle (|x|^n + |y|^n = 1, n = 4) as a convex path.
fn squircle(rect: egui::Rect) -> Vec<Pos2> {
    let (c, a, b) = (rect.center(), rect.width() / 2.0, rect.height() / 2.0);
    let r = b.min(a);
    // Straight middle, superelliptic ends of radius r.
    let mut pts = Vec::with_capacity(96);
    for i in 0..=48 {
        let t = std::f32::consts::PI * (i as f32 / 48.0) - std::f32::consts::FRAC_PI_2;
        let (s, co) = t.sin_cos();
        let x = co.signum() * co.abs().sqrt() * r; // n = 4
        let y = s.signum() * s.abs().sqrt() * r;
        pts.push(Pos2::new(c.x + (a - r) + x, c.y + y));
    }
    for i in 0..=48 {
        let t = std::f32::consts::PI * (i as f32 / 48.0) + std::f32::consts::FRAC_PI_2;
        let (s, co) = t.sin_cos();
        let x = co.signum() * co.abs().sqrt() * r;
        let y = s.signum() * s.abs().sqrt() * r;
        pts.push(Pos2::new(c.x - (a - r) + x, c.y + y));
    }
    pts
}

fn capsule(fill: Color32, r: u8) -> egui::Frame {
    egui::Frame::new().fill(fill).stroke(Stroke::new(1.0, EDGE)).corner_radius(CornerRadius::same(r)).inner_margin(Margin::symmetric(12, 8))
}

impl eframe::App for Spike {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let t = Instant::now();
        self.frames += 1;
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            let all = format!("{}{}", self.typed, self.input);
            write_stats(self.frames, &mut self.frame_ms, &all);
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let full = ui.max_rect().shrink(12.0);
        // Top bar capsule (drag to move).
        let top = egui::Rect::from_center_size(Pos2::new(full.center().x, full.top() + 18.0), Vec2::new(150.0, 34.0));
        let resp = ui.interact(top, egui::Id::unique("top"), egui::Sense::drag());
        if resp.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        ui.painter().rect(top, CornerRadius::same(17), GLASS, Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
        ui.painter().text(top.center(), egui::Align2::CENTER_CENTER, "Groovy · Night", egui::FontId::proportional(13.0), Color32::WHITE);

        // Input pill: a squircle drawn as a path, the text field and Send inside it.
        let bar = egui::Rect::from_min_max(Pos2::new(full.left(), full.bottom() - 48.0), full.max);
        ui.painter().add(egui::Shape::convex_polygon(squircle(bar), GLASS, Stroke::new(1.0, EDGE)));
        let send_rect = egui::Rect::from_min_size(Pos2::new(bar.right() - 76.0, bar.top() + 8.0), Vec2::new(68.0, 32.0));
        let field_rect = egui::Rect::from_min_max(Pos2::new(bar.left() + 16.0, bar.top() + 8.0), Pos2::new(send_rect.left() - 8.0, bar.bottom() - 8.0));
        let field = ui.put(field_rect, egui::TextEdit::singleline(&mut self.input).hint_text("Message Groovy…").frame(egui::Frame::NONE).text_color(Color32::WHITE));
        let send = ui.put(send_rect, egui::Button::new(egui::RichText::new("Send").color(Color32::WHITE)).fill(ACCENT).corner_radius(CornerRadius::same(16)));
        let submit = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (send.clicked() || submit) && !self.input.is_empty() {
            self.typed.push_str(&self.input);
            self.messages.push((true, std::mem::take(&mut self.input)));
            write_stats(self.frames, &mut self.frame_ms.clone(), &self.typed);
            field.request_focus();
        }

        // The chat log between them.
        let log = egui::Rect::from_min_max(Pos2::new(full.left(), top.bottom() + 10.0), Pos2::new(full.right(), bar.top() - 10.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(log));
        egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(&mut child, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for (i, (mine, body)) in self.messages.iter().enumerate() {
                let layout = if *mine { egui::Layout::right_to_left(egui::Align::TOP) } else { egui::Layout::left_to_right(egui::Align::TOP) };
                ui.with_layout(layout, |ui| {
                    capsule(if *mine { ACCENT } else { GLASS }, 16).show(ui, |ui| {
                        ui.set_max_width(300.0);
                        ui.label(egui::RichText::new(body).color(Color32::WHITE).size(13.0));
                    });
                });
                if i == CODE_AFTER {
                    capsule(Color32::from_rgba_premultiplied(7, 7, 12, 235), 12).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(egui::RichText::new(CODE).monospace().color(Color32::WHITE).size(12.0));
                    });
                }
            }
        });
        self.frame_ms.push(t.elapsed().as_secs_f32() * 1000.0);
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Groovy spike")
            .with_inner_size([440.0, 600.0])
            .with_position([200.0, 120.0])
            .with_transparent(true)
            .with_decorations(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_always_on_top(),
        ..Default::default()
    };
    eframe::run_native(
        "Groovy spike",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(Spike { messages: messages(), input: String::new(), typed: String::new(), frames: 0, frame_ms: Vec::new() }))
        }),
    )
}
