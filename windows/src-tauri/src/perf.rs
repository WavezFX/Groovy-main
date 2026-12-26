// How fast Groovy does what it's asked (docs/perf/SPEED.md): each request is a
// trace of named stages, in milliseconds from its start, written to groovy.log
// as one line ("perf: voice transcript 412 ms, intent 0 ms, done 37 ms").
// Only the flow's and the stages' names and times are written: never what was
// said, typed, searched or opened. The last few hundred samples stay in memory
// (a few KB) for the speed bench's table.

use std::cell::RefCell;
use std::sync::Mutex;
use std::time::Instant;

/// Samples kept: (flow, stage, ms).
const KEEP: usize = if cfg!(test) { 8192 } else { 512 };
static SAMPLES: Mutex<Vec<(&'static str, &'static str, f64)>> = Mutex::new(Vec::new());

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

/// One sample, kept for the table (oldest dropped first).
pub fn record(flow: &'static str, stage: &'static str, ms: f64) {
    let mut s = SAMPLES.lock().unwrap();
    if s.len() >= KEEP {
        s.remove(0);
    }
    s.push((flow, stage, ms));
}

#[cfg(test)]
/// Every sample kept so far.
pub fn samples() -> Vec<(&'static str, &'static str, f64)> {
    SAMPLES.lock().unwrap().clone()
}

/// One request, stage by stage.
#[derive(Debug)]
pub struct Trace {
    flow: &'static str,
    start: Instant,
    marks: Vec<(&'static str, f64)>,
}

impl Trace {
    pub fn start(flow: &'static str) -> Trace {
        Trace::since(flow, Instant::now())
    }

    /// A trace whose start was earlier (the end of speech, a key press).
    pub fn since(flow: &'static str, start: Instant) -> Trace {
        Trace { flow, start, marks: Vec::with_capacity(6) }
    }

    /// The stage was reached now; only its first time counts.
    pub fn mark(&mut self, stage: &'static str) {
        if !self.marks.iter().any(|(s, _)| *s == stage) {
            self.marks.push((stage, ms(self.start)));
        }
    }

    /// The stage was reached at `at` (measured before the trace began).
    pub fn mark_at(&mut self, stage: &'static str, at: Instant) {
        if !self.marks.iter().any(|(s, _)| *s == stage) {
            self.marks.push((stage, at.saturating_duration_since(self.start).as_secs_f64() * 1000.0));
        }
    }

    #[cfg(test)]
    pub fn marked(&self, stage: &'static str) -> Option<f64> {
        self.marks.iter().find(|(s, _)| *s == stage).map(|(_, t)| *t)
    }

    /// "done" is marked, every stage is kept, and the line goes to the log.
    pub fn finish(mut self) {
        self.mark("done");
        for (stage, t) in &self.marks {
            record(self.flow, stage, *t);
        }
        crate::log::line(self.line());
    }

    pub fn line(&self) -> String {
        let stages: Vec<String> = self.marks.iter().map(|(s, t)| format!("{s} {t:.0} ms")).collect();
        format!("perf: {} {}", self.flow, stages.join(", "))
    }
}

/// A trace shared by the steps of an async request (they may run on any
/// thread); it finishes when dropped, whichever way the request returns.
pub struct Timed(Mutex<Option<Trace>>);

impl Timed {
    pub fn start(flow: &'static str) -> Timed {
        Timed(Mutex::new(Some(Trace::start(flow))))
    }

    pub fn mark(&self, stage: &'static str) {
        if let Some(t) = self.0.lock().unwrap().as_mut() {
            t.mark(stage);
        }
    }
}

impl Drop for Timed {
    fn drop(&mut self) {
        if let Some(t) = self.0.lock().unwrap().take() {
            t.finish();
        }
    }
}

thread_local! {
    /// The voice request being handled on this thread (« Hey Groovy »'s loop
    /// runs its brain and tools on its own thread), so a tool deep inside can
    /// mark "action" without being handed the trace.
    static CURRENT: RefCell<Option<Trace>> = const { RefCell::new(None) };
}

/// Starts the thread's request; one left open (it failed on the way) is dropped.
pub fn begin(flow: &'static str, start: Instant) {
    CURRENT.with(|c| *c.borrow_mut() = Some(Trace::since(flow, start)));
}

/// Marks a stage of the thread's request, if one is open.
pub fn mark(stage: &'static str) {
    CURRENT.with(|c| {
        if let Some(t) = c.borrow_mut().as_mut() {
            t.mark(stage);
        }
    });
}

/// Marks a stage of the thread's request that was reached at `at`.
pub fn mark_at(stage: &'static str, at: Instant) {
    CURRENT.with(|c| {
        if let Some(t) = c.borrow_mut().as_mut() {
            t.mark_at(stage, at);
        }
    });
}

/// Finishes the thread's request, if one is open.
pub fn end() {
    if let Some(t) = CURRENT.with(|c| c.borrow_mut().take()) {
        t.finish();
    }
}

/// Times one tool run: its own sample ("tool", name), and "action" for the
/// request around it.
pub fn tool<T>(name: &'static str, f: impl FnOnce() -> T) -> T {
    mark("action");
    let at = Instant::now();
    let out = f();
    let took = ms(at);
    record("tool", name, took);
    crate::log::line(format!("perf: tool {name} {took:.0} ms"));
    out
}

#[cfg(test)]
/// The value at `q` (0..1) of sorted `v`, by nearest rank.
fn quantile(v: &[f64], q: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let i = ((q * v.len() as f64).ceil() as usize).clamp(1, v.len()) - 1;
    v[i]
}

#[cfg(test)]
/// Median and p95 per flow and stage, in the order first seen, as a table.
pub fn table(samples: &[(&'static str, &'static str, f64)]) -> String {
    let mut keys: Vec<(&str, &str)> = Vec::new();
    for (f, s, _) in samples {
        if !keys.contains(&(f, s)) {
            keys.push((f, s));
        }
    }
    let mut out = String::from("| flow | stage | n | median ms | p95 ms |\n|---|---|---|---|---|\n");
    for (f, s) in keys {
        let mut v: Vec<f64> = samples.iter().filter(|(a, b, _)| *a == f && *b == s).map(|(_, _, t)| *t).collect();
        v.sort_by(|a, b| a.total_cmp(b));
        out.push_str(&format!("| {f} | {s} | {} | {:.1} | {:.1} |\n", v.len(), quantile(&v, 0.5), quantile(&v, 0.95)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trace_names_stages_and_times_only() {
        let mut t = Trace::start("voice");
        t.mark("transcript");
        t.mark("transcript");
        t.mark("intent");
        let line = t.line();
        assert!(line.starts_with("perf: voice transcript "), "{line}");
        assert_eq!(line.matches("transcript").count(), 1);
        assert!(t.marked("intent").is_some() && t.marked("done").is_none());
    }

    #[test]
    fn median_and_p95_by_nearest_rank() {
        let s: Vec<_> = (1..=20).map(|i| ("x", "y", i as f64)).collect();
        let table = table(&s);
        assert!(table.contains("| x | y | 20 | 10.0 | 19.0 |"), "{table}");
        assert_eq!(quantile(&[], 0.5), 0.0);
        assert_eq!(quantile(&[3.0], 0.95), 3.0);
    }

    #[test]
    fn the_thread_trace_marks_only_while_open() {
        mark("action");
        begin("bench-thread", Instant::now());
        tool("noop", || ());
        mark("action");
        CURRENT.with(|c| assert!(c.borrow().as_ref().unwrap().marked("action").is_some()));
        end();
        CURRENT.with(|c| assert!(c.borrow().is_none()));
    }

    #[test]
    fn a_timed_request_is_kept_when_dropped() {
        {
            let t = Timed::start("bench-timed");
            t.mark("intent");
        }
        let s = samples();
        assert!(s.iter().any(|(f, st, _)| *f == "bench-timed" && *st == "intent"));
        assert!(s.iter().any(|(f, st, _)| *f == "bench-timed" && *st == "done"));
    }
}
