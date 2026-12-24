//! What the behaviour tests share: acting on a widget by its role and name and reading it back, as
//! a reader does, and the input events and helpers more than one file needs.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, accesskit::Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

/// Acts on the one widget a role and a name (or a name alone) find and returns the harness, so
/// that a test says how many frames follow; and reads what that widget shows.
pub(super) trait Drive {
    fn click(&mut self, role: Role, label: &str) -> &mut Self;
    fn click_label(&mut self, label: &str) -> &mut Self;
    fn focus(&mut self, role: Role, label: &str) -> &mut Self;
    fn focus_label(&mut self, label: &str) -> &mut Self;
    fn type_in(&mut self, role: Role, label: &str, text: &str) -> &mut Self;
    fn press(&mut self, key: Key) -> &mut Self;
    fn press_with(&mut self, modifiers: Modifiers, key: Key) -> &mut Self;
    /// Whether it is there; two of one name fail the test.
    fn shows(&self, role: Role, label: &str) -> bool;
    fn shows_label(&self, label: &str) -> bool;
    /// These fail the test when it is not there.
    fn has_focus(&self, role: Role, label: &str) -> bool;
    fn is_disabled(&self, role: Role, label: &str) -> bool;
    fn value_of(&self, role: Role, label: &str) -> Option<String>;
    fn rect_of(&self, role: Role, label: &str) -> Rect;
    fn rect_of_label(&self, label: &str) -> Rect;
}

impl<S> Drive for Harness<'_, S> {
    #[track_caller]
    fn click(&mut self, role: Role, label: &str) -> &mut Self {
        self.get_by_role_and_label(role, label).click();
        self
    }

    #[track_caller]
    fn click_label(&mut self, label: &str) -> &mut Self {
        self.get_by_label(label).click();
        self
    }

    #[track_caller]
    fn focus(&mut self, role: Role, label: &str) -> &mut Self {
        self.get_by_role_and_label(role, label).focus();
        self
    }

    #[track_caller]
    fn focus_label(&mut self, label: &str) -> &mut Self {
        self.get_by_label(label).focus();
        self
    }

    #[track_caller]
    fn type_in(&mut self, role: Role, label: &str, text: &str) -> &mut Self {
        self.get_by_role_and_label(role, label).type_text(text);
        self
    }

    fn press(&mut self, key: Key) -> &mut Self {
        self.key_press(key);
        self
    }

    fn press_with(&mut self, modifiers: Modifiers, key: Key) -> &mut Self {
        self.key_press_modifiers(modifiers, key);
        self
    }

    #[track_caller]
    fn shows(&self, role: Role, label: &str) -> bool {
        self.query_by_role_and_label(role, label).is_some()
    }

    #[track_caller]
    fn shows_label(&self, label: &str) -> bool {
        self.query_by_label(label).is_some()
    }

    #[track_caller]
    fn has_focus(&self, role: Role, label: &str) -> bool {
        self.get_by_role_and_label(role, label).is_focused()
    }

    #[track_caller]
    fn is_disabled(&self, role: Role, label: &str) -> bool {
        let node = self.get_by_role_and_label(role, label);
        node.accesskit_node().is_disabled()
    }

    #[track_caller]
    fn value_of(&self, role: Role, label: &str) -> Option<String> {
        self.get_by_role_and_label(role, label).value()
    }

    #[track_caller]
    fn rect_of(&self, role: Role, label: &str) -> Rect {
        self.get_by_role_and_label(role, label).rect()
    }

    #[track_caller]
    fn rect_of_label(&self, label: &str) -> Rect {
        self.get_by_label(label).rect()
    }
}

/// `button` going down or up at `pos`, no modifier held.
pub(super) fn button_event(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// The primary button going down or up at `pos`.
pub(super) fn primary(pos: Pos2, pressed: bool) -> Event {
    button_event(pos, PointerButton::Primary, pressed)
}

/// A wheel turned by `delta` points.
pub(super) fn wheel_event(delta: Vec2) -> Event {
    Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    }
}

/// `key` going down.
pub(super) fn key_event(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}
