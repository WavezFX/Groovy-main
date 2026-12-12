// The native home's facts, read from the same Rust state the web island's
// tiles get through events and commands (spotify.rs, mail/, the agents' hook
// events on the pill, the PC's load), off the window's thread: the CPU sample
// takes a fifth of a second.

use super::face::Facts;

/// The PC's CPU and memory use in % (the This PC tile).
fn system() -> Option<(u32, u32)> {
    use sysinfo::System;
    let mut sys = System::new();
    sys.refresh_memory();
    sys.refresh_cpu_usage();
    std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
    sys.refresh_cpu_usage();
    let total = sys.total_memory();
    if total == 0 {
        return None;
    }
    let mem = 100.0 * (total - sys.available_memory().min(total)) as f64 / total as f64;
    Some((sys.global_cpu_usage().round() as u32, mem.round() as u32))
}

/// The next reminder with a time (views/tiles.ts: the earliest undone one): text and due, unix ms.
pub fn next_reminder() -> Option<(String, i64)> {
    let list = crate::tasks::task_list(false).ok()?;
    list.into_iter().filter(|t| !t.done && t.due_at.is_some()).min_by_key(|t| t.due_at).map(|t| (t.text, t.due_at.unwrap_or(0) * 1000))
}

/// Everything the tiles show now. `agents_busy`: the agents at work (the pill's task minis).
pub fn gather(agents_busy: usize) -> Facts {
    let player = crate::spotify::known();
    Facts {
        track: player.as_ref().and_then(|p| p.track.as_ref().map(|t| (t.title.clone(), t.artist.clone(), p.playing))),
        spotify_installed: player.as_ref().is_some_and(|p| p.installed || p.running) || crate::spotify::spotify_installed(),
        inboxes: crate::mail::unread_summary(),
        agents_busy,
        reminder: next_reminder().map(|r| r.0),
        system: system(),
        ..Facts::default()
    }
}
