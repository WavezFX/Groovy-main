// Groovy on the desktop, the island's half, native (Rust UI stage 6): the
// life cycle of src/mochi/desktop-logic.ts's DesktopMochiController (fly out,
// back to the island for an alert, out again once it is answered, home) and
// the page's small rules (when he dozes off, where he looks). Pure: the glue
// (glue.rs) runs the commands it returns, in order, and reports back.

/// desktop-logic.ts's constants.
pub const PANEL_SIZE: f32 = 120.0;
pub const SLEEP_TIMEOUT: f64 = 120.0;
pub const SLEEP_MOUSE_DISTANCE: f32 = 150.0;
pub const RETRACT_DELAY_MS: u64 = 520;
pub const RETURN_DELAY_MS: u64 = 650;
pub const DOUBLE_CLICK_MS: u64 = 300;
pub const DRAG_THRESHOLD: f32 = 3.0;

/// Asleep after two quiet minutes, and only with the cursor away from him.
pub fn should_sleep(since_agent_active: f64, mouse_distance: f32) -> bool {
    since_agent_active > SLEEP_TIMEOUT && mouse_distance >= SLEEP_MOUSE_DISTANCE
}

/// The cursor's pull on his eyes, -1…1 each way (y up is positive).
pub fn gaze(bot: (f32, f32), mouse: (f32, f32)) -> (f32, f32) {
    let soft = |d: f32, k: f32| d / (d.abs() + k);
    (soft(mouse.0 - bot.0, 240.0), -soft(mouse.1 - bot.1, 190.0))
}

/// Working, asking, thinking…: anything but idle and asleep keeps him up.
pub fn agent_active(state: &str) -> bool {
    !(state == "idle" || state == "sleeping")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Home,
    FlyingOut,
    OnDesktop,
    Retracting,
    AlertResolvedDuringRetract,
    AtNotchForAlert,
}

impl Phase {
    fn out(self) -> bool {
        matches!(self, Phase::OnDesktop | Phase::Retracting | Phase::AlertResolvedDuringRetract)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wake {
    /// The alert was answered: out again.
    Relaunch,
    /// His surprise has played: off to the island, unless it was answered.
    RetractDue,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    /// Fly out (to his spot, or anywhere); then call `flown_out`.
    FlyOut(bool),
    /// Fly home, forgetting his spot.
    FlyHome,
    /// Fly to the island for an alert; then call `flown_to_alert`.
    FlyToAlert,
    Away(bool),
    Emote(&'static str, f32),
    Play(&'static str),
    RevealIsland,
    Later(u64, Wake),
}

#[derive(Debug)]
pub struct Controller {
    pub phase: Phase,
    pub enabled: bool,
    prev_state: Option<String>,
    alert_on: bool,
}

impl Default for Controller {
    fn default() -> Self {
        Controller::new()
    }
}

impl Controller {
    pub const fn new() -> Controller {
        Controller { phase: Phase::Home, enabled: false, prev_state: None, alert_on: false }
    }

    /// Launch, and after an alert: out to his spot, if that is where he lives.
    pub fn launch(&mut self, anywhere: bool, alert: bool) -> Vec<Cmd> {
        if self.phase != Phase::Home || !self.enabled {
            return vec![];
        }
        if alert {
            self.phase = Phase::AtNotchForAlert;
            return vec![];
        }
        self.phase = Phase::FlyingOut;
        vec![Cmd::Away(true), Cmd::FlyOut(anywhere)]
    }

    pub fn flown_out(&mut self, landed: bool, alert: bool) -> Vec<Cmd> {
        if self.phase != Phase::FlyingOut {
            return vec![];
        }
        if landed {
            return self.arrive(alert);
        }
        self.phase = Phase::Home;
        self.enabled = false;
        vec![Cmd::Away(false)]
    }

    /// Dropped on the desktop from the island (the web island's pick-up).
    #[allow(dead_code)]
    pub fn installed(&mut self, alert: bool) -> Vec<Cmd> {
        if self.phase != Phase::Home {
            return vec![];
        }
        self.enabled = true;
        let mut c = vec![Cmd::Away(true), Cmd::Emote("happy", 0.6), Cmd::Play("pop")];
        c.extend(self.arrive(alert));
        c
    }

    pub fn fly_home(&mut self) -> Vec<Cmd> {
        if !self.phase.out() {
            return vec![];
        }
        self.phase = Phase::Home;
        self.enabled = false;
        vec![Cmd::FlyHome, Cmd::Play("peek"), Cmd::Away(false)]
    }

    /// The desktop shortcut: out (anywhere), or home.
    pub fn toggle(&mut self, alert: bool) -> Vec<Cmd> {
        if self.phase == Phase::OnDesktop {
            return self.fly_home();
        }
        if self.phase != Phase::Home {
            return vec![];
        }
        self.enabled = true;
        self.launch(true, alert)
    }

    pub fn update_alert(&mut self, active: bool) -> Vec<Cmd> {
        if active == self.alert_on {
            return vec![];
        }
        self.alert_on = active;
        if active {
            if self.phase == Phase::OnDesktop {
                return self.retract();
            }
        } else if self.phase == Phase::Retracting {
            self.phase = Phase::AlertResolvedDuringRetract;
        } else if self.phase == Phase::AtNotchForAlert {
            self.phase = Phase::Home;
            return vec![Cmd::Later(RETURN_DELAY_MS, Wake::Relaunch)];
        }
        vec![]
    }

    pub fn update_state(&mut self, state: &str) -> Vec<Cmd> {
        let before = self.prev_state.replace(state.to_string());
        if before.is_some_and(|b| b != state) && state == "finished" && self.phase == Phase::OnDesktop {
            return vec![Cmd::Emote("happy", 1.2)];
        }
        vec![]
    }

    pub fn wake(&mut self, w: Wake, alert: bool) -> Vec<Cmd> {
        match w {
            Wake::Relaunch => self.launch(false, alert),
            Wake::RetractDue => match self.phase {
                Phase::AlertResolvedDuringRetract => {
                    self.phase = Phase::OnDesktop;
                    vec![]
                }
                Phase::Retracting => vec![Cmd::FlyToAlert],
                _ => vec![],
            },
        }
    }

    pub fn flown_to_alert(&mut self, alert: bool) -> Vec<Cmd> {
        let mut c = vec![Cmd::Away(false)];
        if self.phase == Phase::Retracting {
            self.phase = Phase::AtNotchForAlert;
            c.push(Cmd::RevealIsland);
        } else if self.phase == Phase::AlertResolvedDuringRetract {
            self.phase = Phase::Home;
            c.extend(self.launch(false, alert));
        }
        c
    }

    fn arrive(&mut self, alert: bool) -> Vec<Cmd> {
        self.phase = Phase::OnDesktop;
        self.alert_on = alert;
        if alert {
            return self.retract();
        }
        vec![]
    }

    fn retract(&mut self) -> Vec<Cmd> {
        self.phase = Phase::Retracting;
        vec![Cmd::Emote("surprised", 1.8), Cmd::Later(RETRACT_DELAY_MS, Wake::RetractDue)]
    }
}

// ── What a screen reader finds (AccessKit) ───────────────────────────────────

pub const A11Y_ROOT: accesskit::NodeId = accesskit::NodeId(1);
pub const A11Y_POKE: accesskit::NodeId = accesskit::NodeId(2);
pub const A11Y_HOME: accesskit::NodeId = accesskit::NodeId(3);

/// His window: "Groovy on the desktop", with what he is doing, and two
/// buttons: a poke (as a click on him) and home (as a double-click). `side`
/// is the window's side in physical pixels.
pub fn a11y_tree(state: &str, side: f64) -> accesskit::TreeUpdate {
    use accesskit::{Action, Node, Rect, Role, TreeId, TreeInfo, TreeUpdate};
    use crate::i18n::{n_, t};
    let body = Rect { x0: side * 0.26, y0: side * 0.26, x1: side * 0.74, y1: side * 0.74 };
    let mut poke = Node::new(Role::Button);
    poke.set_label(t(n_("Poke Groovy")));
    poke.set_bounds(body);
    poke.add_action(Action::Click);
    let mut home = Node::new(Role::Button);
    home.set_label(t(n_("Bring Groovy home")));
    home.set_bounds(body);
    home.add_action(Action::Click);
    let mut root = Node::new(Role::Window);
    root.set_label(t(n_("Groovy on the desktop")));
    root.set_description(state.to_string());
    root.set_bounds(Rect { x0: 0.0, y0: 0.0, x1: side, y1: side });
    root.set_children(vec![A11Y_POKE, A11Y_HOME]);
    TreeUpdate { nodes: vec![(A11Y_ROOT, root), (A11Y_POKE, poke), (A11Y_HOME, home)], tree: Some(TreeInfo::new(A11Y_ROOT)), tree_id: TreeId::ROOT, focus: A11Y_ROOT }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shortcut_sends_him_out_and_home() {
        let mut c = Controller::default();
        assert_eq!(c.toggle(false), vec![Cmd::Away(true), Cmd::FlyOut(true)]);
        assert_eq!(c.phase, Phase::FlyingOut);
        assert!(c.flown_out(true, false).is_empty());
        assert_eq!(c.phase, Phase::OnDesktop);
        assert_eq!(c.toggle(false), vec![Cmd::FlyHome, Cmd::Play("peek"), Cmd::Away(false)]);
        assert_eq!((c.phase, c.enabled), (Phase::Home, false));
    }

    #[test]
    fn an_alert_takes_him_to_the_island_and_back() {
        let mut c = Controller::default();
        c.toggle(false);
        c.flown_out(true, false);
        assert_eq!(c.update_alert(true), vec![Cmd::Emote("surprised", 1.8), Cmd::Later(RETRACT_DELAY_MS, Wake::RetractDue)]);
        assert_eq!(c.wake(Wake::RetractDue, true), vec![Cmd::FlyToAlert]);
        assert_eq!(c.flown_to_alert(true), vec![Cmd::Away(false), Cmd::RevealIsland]);
        assert_eq!(c.phase, Phase::AtNotchForAlert);
        assert_eq!(c.update_alert(false), vec![Cmd::Later(RETURN_DELAY_MS, Wake::Relaunch)]);
        assert_eq!(c.wake(Wake::Relaunch, false), vec![Cmd::Away(true), Cmd::FlyOut(false)]);
    }

    #[test]
    fn answered_before_take_off_he_stays() {
        let mut c = Controller::default();
        c.toggle(false);
        c.flown_out(true, false);
        c.update_alert(true);
        c.update_alert(false);
        assert_eq!(c.phase, Phase::AlertResolvedDuringRetract);
        assert!(c.wake(Wake::RetractDue, false).is_empty());
        assert_eq!(c.phase, Phase::OnDesktop);
    }

    #[test]
    fn landing_on_an_alert_retracts_and_a_failed_flight_goes_home() {
        let mut c = Controller::default();
        c.toggle(false);
        assert_eq!(c.flown_out(true, true)[0], Cmd::Emote("surprised", 1.8));
        let mut c = Controller::default();
        c.toggle(false);
        assert_eq!(c.flown_out(false, false), vec![Cmd::Away(false)]);
        assert_eq!((c.phase, c.enabled), (Phase::Home, false));
        // With an alert up, the shortcut waits in the island.
        let mut c = Controller::default();
        assert!(c.toggle(true).is_empty());
        assert_eq!(c.phase, Phase::AtNotchForAlert);
    }

    #[test]
    fn finishing_work_makes_him_happy_on_the_desktop() {
        let mut c = Controller::default();
        c.toggle(false);
        c.flown_out(true, false);
        assert!(c.update_state("working").is_empty());
        assert_eq!(c.update_state("finished"), vec![Cmd::Emote("happy", 1.2)]);
        assert!(c.update_state("finished").is_empty());
    }

    #[test]
    fn a_screen_reader_finds_him_and_his_two_buttons() {
        let t = a11y_tree("working", 120.0);
        assert_eq!(t.nodes.len(), 3);
        let labels: Vec<String> = t.nodes.iter().filter_map(|(_, n)| n.label().map(str::to_string)).collect();
        assert!(labels.contains(&"Groovy on the desktop".to_string()) && labels.contains(&"Poke Groovy".to_string()) && labels.contains(&"Bring Groovy home".to_string()), "{labels:?}");
    }

    #[test]
    fn the_page_rules() {
        assert!(!should_sleep(119.0, 1000.0));
        assert!(!should_sleep(200.0, 100.0));
        assert!(should_sleep(200.0, 150.0));
        let (x, y) = gaze((0.0, 0.0), (240.0, -190.0));
        assert!((x - 0.5).abs() < 1e-6 && (y - 0.5).abs() < 1e-6);
        assert!(agent_active("working") && !agent_active("idle") && !agent_active("sleeping"));
    }
}
