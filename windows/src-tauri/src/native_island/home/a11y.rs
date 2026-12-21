// What a screen reader finds on the native home (AccessKit, one node per
// thing that acts): the nav's five buttons, Up next and its three buttons,
// each tile with its title and line, the add cell, and the page dots as tabs.
// Names are the web home's (the same i18n strings), bounds are device px.
// Pure: the Windows adapter (UI Automation) is in win.rs.

use accesskit::{Action, Node, NodeId, Rect as AkRect, Role, TreeId, TreeInfo, TreeUpdate};

use super::face::{spoken, Face};
use super::layout;
use crate::i18n::{t, tf};
use crate::native_island::draw::Rect;

pub const ROOT: NodeId = NodeId(1);
pub const NEXT: NodeId = NodeId(2);

pub fn nav_id(i: usize) -> NodeId {
    NodeId(10 + i as u64)
}

pub fn action_id(i: usize) -> NodeId {
    NodeId(20 + i as u64)
}

pub fn cell_id(i: usize) -> NodeId {
    NodeId(30 + i as u64)
}

/// A grown card (its capsule) and its buttons.
pub const CARD: NodeId = NodeId(3);

pub fn card_button_id(i: usize) -> NodeId {
    NodeId(60 + i as u64)
}

pub fn dot_id(p: usize) -> NodeId {
    NodeId(100 + p as u64)
}

/// What a node id stands for, for an action a screen reader asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Nav(usize),
    Action(usize),
    Cell(usize),
    Dot(usize),
    /// A grown card's button.
    CardButton(usize),
}

pub fn target(id: NodeId) -> Option<Target> {
    match id.0 {
        10..=14 => Some(Target::Nav(id.0 as usize - 10)),
        20..=22 => Some(Target::Action(id.0 as usize - 20)),
        30..=37 => Some(Target::Cell(id.0 as usize - 30)),
        60..=69 => Some(Target::CardButton(id.0 as usize - 60)),
        100..=199 => Some(Target::Dot(id.0 as usize - 100)),
        _ => None,
    }
}

fn bounds(r: Rect, k: f32) -> AkRect {
    AkRect { x0: (r.x * k) as f64, y0: (r.y * k) as f64, x1: ((r.x + r.w) * k) as f64, y1: ((r.y + r.h) * k) as f64 }
}

fn button(label: String, r: Rect, k: f32) -> Node {
    let mut n = Node::new(Role::Button);
    n.set_label(label);
    n.set_bounds(bounds(r, k));
    n.add_action(Action::Click);
    n
}

pub struct View<'a> {
    pub scale: f32,
    pub rtl: bool,
    pub muted: bool,
    pub next: (&'a str, &'a str, &'a str),
    pub actions: &'a [String],
    pub buttons: &'a [Rect],
    pub cells: &'a [Face],
    pub add: Option<usize>,
    pub page: usize,
    pub pages: usize,
    /// A grown card: its title, its rows read out, its panel and buttons (labels, logical px).
    pub card: Option<GrownView<'a>>,
}

pub struct GrownView<'a> {
    pub title: &'a str,
    pub text: String,
    pub panel: Rect,
    pub buttons: &'a [(String, Rect)],
}

/// The whole tree, every time (small: at most 30 nodes).
pub fn tree(v: &View) -> TreeUpdate {
    let k = v.scale;
    let mut nodes = Vec::new();
    let mut kids = Vec::new();
    for (i, label) in super::NAV_LABELS.iter().enumerate() {
        let mut n = button(t(label), layout::nav_item(i), k);
        if i == 0 {
            n.set_selected(true);
        }
        if i == 4 {
            n.set_toggled(if v.muted { accesskit::Toggled::True } else { accesskit::Toggled::False });
        }
        nodes.push((nav_id(i), n));
        kids.push(nav_id(i));
    }
    let mut next = Node::new(Role::Group);
    next.set_label(format!("{}: {}. {}", v.next.0, v.next.1, v.next.2));
    next.set_bounds(bounds(layout::up_next(), k));
    let mut next_kids = Vec::new();
    for (i, (label, r)) in v.actions.iter().zip(v.buttons).enumerate() {
        nodes.push((action_id(i), button(label.clone(), *r, k)));
        next_kids.push(action_id(i));
    }
    next.set_children(next_kids);
    nodes.push((NEXT, next));
    kids.push(NEXT);
    for (i, f) in v.cells.iter().enumerate().take(super::model::CELLS) {
        let label = if v.add == Some(i) { t("Add a tile") } else { spoken(f) };
        nodes.push((cell_id(i), button(label, layout::cell(i, v.rtl), k)));
        kids.push(cell_id(i));
    }
    if v.pages > 1 {
        for p in 0..v.pages {
            let mut n = Node::new(Role::Tab);
            n.set_label(tf("Page {n}", &[("n", &(p + 1).to_string())]));
            if let Some((x, y)) = layout::dot(v.pages, p) {
                n.set_bounds(bounds(Rect { x: x - 8.0, y: y - 8.0, w: 16.0, h: 16.0 }, k));
            }
            n.set_selected(p == v.page);
            n.add_action(Action::Click);
            nodes.push((dot_id(p), n));
            kids.push(dot_id(p));
        }
    }
    if let Some(c) = &v.card {
        let mut n = Node::new(Role::Group);
        n.set_label(if c.text.is_empty() { c.title.to_string() } else { format!("{}: {}", c.title, c.text) });
        n.set_bounds(bounds(c.panel, k));
        let mut card_kids = Vec::new();
        for (i, (label, r)) in c.buttons.iter().enumerate().take(10) {
            nodes.push((card_button_id(i), button(label.clone(), *r, k)));
            card_kids.push(card_button_id(i));
        }
        n.set_children(card_kids);
        nodes.push((CARD, n));
        kids.push(CARD);
    }
    let mut root = Node::new(Role::Window);
    root.set_label("Groovy".to_string());
    root.set_bounds(bounds(Rect { x: 0.0, y: 0.0, w: layout::W, h: layout::H }, k));
    root.set_children(kids);
    nodes.push((ROOT, root));
    TreeUpdate { nodes, tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus: ROOT }
}

#[cfg(test)]
mod tests {
    use super::super::face::{add_face, face, Facts};
    use super::super::model::{tile, Kind};
    use super::*;

    #[test]
    fn every_tile_and_button_has_a_name_and_a_place() {
        let cells = vec![face(&tile(Kind::Music, "", "", false), &Facts::default()), face(&tile(Kind::System, "", "", false), &Facts::default()), add_face()];
        let actions = vec!["Dictate".to_string(), "Call".into(), "Record".into()];
        let buttons = layout::actions(&[60.0, 44.0, 62.0], false);
        let v = View { scale: 1.5, rtl: false, muted: false, next: ("UP NEXT", "Good morning", "Nothing urgent."), actions: &actions, buttons: &buttons, cells: &cells, add: Some(2), page: 1, pages: 3, card: None };
        let u = tree(&v);
        let by = |id: NodeId| &u.nodes.iter().find(|(i, _)| *i == id).unwrap().1;
        assert_eq!(by(nav_id(1)).label(), Some("Ask"));
        assert_eq!(by(nav_id(4)).label(), Some("Mute"));
        assert_eq!(by(cell_id(0)).label(), Some("Spotify, Get Spotify"));
        assert_eq!(by(cell_id(2)).label(), Some("Add a tile"));
        assert_eq!(by(action_id(2)).label(), Some("Record"));
        assert_eq!(by(dot_id(1)).label(), Some("Page 2"));
        assert!(by(dot_id(1)).is_selected().unwrap_or(false));
        assert_eq!(by(ROOT).children().len(), 5 + 1 + 3 + 3);
        let b = by(cell_id(1)).bounds().unwrap();
        let c = layout::cell(1, false);
        assert!((b.x0 - (c.x * 1.5) as f64).abs() < 0.01, "device px");
        for (id, n) in &u.nodes {
            assert!(n.label().is_some_and(|l| !l.is_empty()), "{id:?} has a name");
            if *id != ROOT && *id != NEXT && *id != CARD {
                assert_eq!(target(*id).is_some(), true, "{id:?} acts");
            }
        }
    }

    #[test]
    fn a_grown_cards_buttons_are_in_the_tree_and_act() {
        let f = Facts { mail_list: vec![("Sam".into(), "Lunch?".into())], ..Facts::default() };
        let card = super::super::card::card(super::super::model::Grown::Mail, &f, 0);
        let panel = super::super::card::panel(card.kind, false);
        let rects = super::super::card::buttons(panel, &vec![60.0; card.buttons.len()], false);
        let buttons: Vec<(String, Rect)> = card.buttons.iter().map(|b| b.0.clone()).zip(rects).collect();
        let text = card.rows.iter().map(|r| format!("{} {}", r.text, r.detail)).collect::<Vec<_>>().join(". ");
        let v = View { scale: 1.0, rtl: false, muted: false, next: ("", "", ""), actions: &[], buttons: &[], cells: &[], add: None, page: 0, pages: 1, card: Some(GrownView { title: &card.title, text, panel, buttons: &buttons }) };
        let u = tree(&v);
        let by = |id: NodeId| &u.nodes.iter().find(|(i, _)| *i == id).unwrap().1;
        assert!(by(CARD).label().unwrap().contains("Lunch?"), "the card reads its rows");
        assert_eq!(by(CARD).children().len(), buttons.len());
        assert_eq!(by(card_button_id(0)).label(), Some(buttons[0].0.as_str()));
        assert_eq!(target(card_button_id(1)), Some(Target::CardButton(1)));
        assert!(by(ROOT).children().contains(&CARD));
    }
}
