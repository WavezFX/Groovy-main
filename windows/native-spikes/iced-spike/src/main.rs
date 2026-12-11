//! iced 0.14 spike: a transparent, always-on-top window holding floating
//! capsules (top bar, chat bubbles, a code block, input pill + accent Send).
//! Renderer: tiny-skia (feature `skia`, CPU) or wgpu (feature `gpu`).
//! Escape writes stats (SPIKE_STATS) and exits.
#![windows_subsystem = "windows"]

use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{keyboard, window, Background, Border, Color, Element, Font, Length, Size, Subscription, Task, Theme};
use std::time::Instant;

include!("../../common/content.rs");

const ACCENT: Color = Color::from_rgb(0.506, 0.549, 0.973); // Night #818CF8
const GLASS: Color = Color { r: 0.07, g: 0.07, b: 0.094, a: 0.86 };
const EDGE: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 0.12 };

struct Spike {
    messages: Vec<(bool, String)>,
    input: String,
    typed: String,
    updates: Vec<f32>,
}

#[derive(Debug, Clone)]
enum Msg {
    Input(String),
    Send,
    Quit,
}

fn boot() -> Spike {
    Spike { messages: messages(), input: String::new(), typed: String::new(), updates: Vec::new() }
}

fn update(s: &mut Spike, m: Msg) -> Task<Msg> {
    let t = Instant::now();
    let task = match m {
        Msg::Input(v) => { s.input = v; Task::none() }
        Msg::Send => {
            if !s.input.is_empty() {
                s.typed.push_str(&s.input);
                s.messages.push((true, std::mem::take(&mut s.input)));
                // Stats after every send, so the harness can check each typing test.
                write_stats(VIEWS.load(std::sync::atomic::Ordering::Relaxed), &mut s.updates.clone(), &s.typed);
            }
            Task::none()
        }
        Msg::Quit => {
            let all = format!("{}{}", s.typed, s.input);
            write_stats(VIEWS.load(std::sync::atomic::Ordering::Relaxed), &mut s.updates, &all);
            iced::exit()
        }
    };
    s.updates.push(t.elapsed().as_secs_f32() * 1000.0);
    task
}

fn capsule(c: Color, r: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(c)),
        border: Border { color: EDGE, width: 1.0, radius: r.into() },
        ..Default::default()
    }
}

fn view(s: &Spike) -> Element<'_, Msg> {
    // Counts layouts (iced 0.14 redraws without calling view when only a
    // widget's own state changes, so this is a lower bound on frames).
    VIEWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let top = container(text("Groovy · Night").size(13)).padding([8, 18]).style(|_| capsule(GLASS, 18.0));
    let mut list = column![].spacing(8).padding([4, 12]);
    for (i, (mine, body)) in s.messages.iter().enumerate() {
        let bubble = container(text(body.as_str()).size(13))
            .padding([8, 12])
            .max_width(300)
            .style(move |_| if *mine { capsule(ACCENT, 16.0) } else { capsule(GLASS, 16.0) });
        list = list.push(if *mine { row![Space::new().width(Length::Fill), bubble] } else { row![bubble, Space::new().width(Length::Fill)] });
        if i == CODE_AFTER {
            let code = container(text(CODE).font(Font::MONOSPACE).size(12))
                .padding(12)
                .width(Length::Fill)
                .style(|_| capsule(Color { r: 0.03, g: 0.03, b: 0.05, a: 0.92 }, 12.0));
            list = list.push(code);
        }
    }
    let log = scrollable(list).height(Length::Fill).anchor_bottom();
    let input = text_input("Message Groovy…", &s.input)
        .on_input(Msg::Input)
        .on_submit(Msg::Send)
        .size(14)
        .padding([10, 14])
        .style(|_, _| text_input::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            icon: Color::WHITE,
            placeholder: Color { a: 0.5, ..Color::WHITE },
            value: Color::WHITE,
            selection: Color { a: 0.4, ..ACCENT },
        });
    let send = button(text("Send").size(13)).padding([8, 16]).on_press(Msg::Send).style(|_, _| button::Style {
        background: Some(Background::Color(ACCENT)),
        text_color: Color::WHITE,
        border: Border { radius: 18.0.into(), ..Default::default() },
        ..Default::default()
    });
    let bar = container(row![input, send].spacing(6).align_y(iced::Alignment::Center)).padding(4).style(|_| capsule(GLASS, 24.0));
    column![container(top).center_x(Length::Fill), log, bar].spacing(10).padding(12).into()
}

static VIEWS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

// Escape whether or not a widget captured it: a focused text_input captures
// Escape (to unfocus), so `keyboard::listen` (uncaptured only) never saw it and
// the spike was killed before writing its stats ("no stats" on CI).
fn subscription(_: &Spike) -> Subscription<Msg> {
    iced::event::listen_with(|e, _status, _id| match e {
        iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Escape), .. }) => Some(Msg::Quit),
        _ => None,
    })
}

fn main() -> iced::Result {
    let settings = window::Settings {
        size: Size::new(440.0, 600.0),
        decorations: false,
        transparent: true,
        resizable: false,
        level: window::Level::AlwaysOnTop,
        position: window::Position::Specific(iced::Point::new(200.0, 120.0)),
        platform_specific: window::settings::PlatformSpecific { skip_taskbar: true, ..Default::default() },
        ..Default::default()
    };
    iced::application(boot, update, view)
        .title(|_: &Spike| "Groovy spike".to_string())
        .window(settings)
        .subscription(subscription)
        .theme(|_: &Spike| Theme::Dark)
        .style(|_, _| iced::theme::Style { background_color: Color::TRANSPARENT, text_color: Color::WHITE })
        .run()
}
