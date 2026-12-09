// The same chat for every spike (included with `include!`): 30 messages, one
// with a code block, one Arabic (RTL), one Hindi (Devanagari shaping) and one
// with colour emoji. `true` = the user's own words (right, on the accent).
pub const CODE: &str = "fn greet(name: &str) -> String {\n    format!(\"Hello, {name}!\")\n}\n\nfn main() {\n    println!(\"{}\", greet(\"Groovy\"));\n}";

pub fn messages() -> Vec<(bool, String)> {
    let base: [(bool, &str); 10] = [
        (true, "Hey Groovy, what's on today?"),
        (false, "Two reminders: the dentist at 15:00 and Sam's birthday. Spotify is paused."),
        (true, "Can you write me a tiny Rust function?"),
        (false, "Sure, here it is:"),
        (true, "Nice 😀🎉 thanks!"),
        (false, "مرحبا! هذه رسالة باللغة العربية لاختبار النص من اليمين إلى اليسار."),
        (true, "नमस्ते, यह हिंदी में एक परीक्षण संदेश है।"),
        (false, "Mail: 3 new messages. The first is from GitHub about a failed build."),
        (true, "Open the last one and read it out, please."),
        (false, "\"Build #48 failed at the smoke test.\" Want me to open the log?"),
    ];
    (0..30).map(|i| { let (u, t) = base[i % 10]; (u, if i < 10 { t.to_string() } else { format!("{t} ({})", i / 10 + 1) }) }).collect()
}

/// Index of the message followed by the code block.
pub const CODE_AFTER: usize = 3;

/// Writes the spike's stats where the measuring script asks (SPIKE_STATS).
pub fn write_stats(frames: usize, frame_ms: &mut Vec<f32>, typed: &str) {
    let Ok(path) = std::env::var("SPIKE_STATS") else { return };
    frame_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let q = |p: f32| if frame_ms.is_empty() { 0.0 } else { frame_ms[((frame_ms.len() - 1) as f32 * p) as usize] };
    let s = format!(
        "frames={frames}\nframe_ms_p50={:.2}\nframe_ms_p95={:.2}\nframe_ms_max={:.2}\ntyped={typed}\n",
        q(0.5), q(0.95), q(1.0)
    );
    let _ = std::fs::write(path, s);
}
