//! Announcer: messages for screen readers in live regions (`specs/ANNOUNCER.md`).

use crate::common::access::{accesskit_node, info_labeled, widget_info};
use egui::{Context, Id, Rect, Sense, Ui, Vec2, WidgetInfo, accesskit::Live, accesskit::Role};

/// How urgently a message is read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Politeness {
    /// Read once the screen reader finishes what it is reading: the default.
    #[default]
    Polite,
    /// Read at once, interrupting.
    Assertive,
}

/// How long a message stays in its region, in seconds, as React Aria's announcer keeps it.
const LIFETIME: f64 = 7.0;

#[derive(Clone, Debug, Default)]
struct Messages {
    next: u64,
    items: Vec<(u64, String, Politeness, f64)>,
}

/// Speaks to screen readers without moving focus: [`Announcer::announce`] adds a message to one
/// of two live regions that [`Announcer::show`] keeps in the accessibility tree (RC-ANNOUNCER-1).
/// Each announcer, by its id, serves its own part of the interface.
#[derive(Clone, Copy, Debug)]
pub struct Announcer {
    id: Id,
}

impl Announcer {
    /// An announcer keyed by `id_salt`.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id: Id::unique(id_salt).with("announcer"),
        }
    }

    /// Adds `text` as a new message, also when the region holds the same text already, so it is
    /// read again (RC-ANNOUNCER-1.2, RC-ANNOUNCER-1.3).
    pub fn announce(self, ctx: &Context, text: impl Into<String>, politeness: Politeness) {
        let now = ctx.input(|input| input.time);
        ctx.data_mut(|data| {
            let messages = data.get_temp_mut_or_default::<Messages>(self.id);
            messages.next += 1;
            let key = messages.next;
            messages.items.push((key, text.into(), politeness, now));
        });
        ctx.request_repaint();
    }

    /// The messages in a region now, oldest first.
    pub fn messages(self, ctx: &Context, politeness: Politeness) -> Vec<String> {
        ctx.data(|data| {
            data.get_temp::<Messages>(self.id)
                .map(|messages| {
                    messages
                        .items
                        .iter()
                        .filter(|(_, _, kind, _)| *kind == politeness)
                        .map(|(_, text, _, _)| text.clone())
                        .collect()
                })
                .unwrap_or_default()
        })
    }

    /// Keeps the two live regions in the accessibility tree, invisible and taking no room; each
    /// message leaves its region seven seconds after it was added.
    pub fn show(self, ui: &mut Ui) {
        let now = ui.input(|input| input.time);
        let items = ui.data_mut(|data| {
            let messages = data.get_temp_mut_or_default::<Messages>(self.id);
            messages.items.retain(|(_, _, _, at)| now - at < LIFETIME);
            messages.items.clone()
        });
        if let Some(oldest) = items.iter().map(|(_, _, _, at)| *at).reduce(f64::min) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(
                    (oldest + LIFETIME - now).max(0.0),
                ));
        }
        let rect = Rect::from_min_size(ui.next_widget_position(), Vec2::ZERO);
        for (politeness, role, live) in [
            (Politeness::Polite, Role::Status, Live::Polite),
            (Politeness::Assertive, Role::Alert, Live::Assertive),
        ] {
            let region = self.id.with(role as u8);
            let response = ui.interact(rect, region, Sense::hover());
            widget_info(&response, &|| WidgetInfo::new(role));
            accesskit_node(ui.ctx(), region, &mut |node| node.set_live(live));
            for (key, text, kind, _) in &items {
                if *kind != politeness {
                    continue;
                }
                let message = ui.interact(rect, region.with(key), Sense::hover());
                info_labeled(&message, Role::Label, true, text);
                accesskit_node(ui.ctx(), message.id, &mut |node| {
                    node.set_live(live);
                    node.set_live_atomic();
                });
            }
        }
    }
}
