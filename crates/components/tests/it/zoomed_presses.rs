//! Presses in a zoomed layer: a control knows its own buttons and trigger there as it does in the
//! window. The scene is at 150%, moved by 400 and 75, clear of the popups: a press goes to the
//! place a rectangle of the layer has on the screen.

use egui::{
    Event, Modifiers, PointerButton, Pos2, Rect, Role, Scene, Sense, Ui, emath::TSTransform, vec2,
};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    Button, CascaderField, CascaderOption, ColorField, DateTimeField, Decimal, InlineEdit,
    NumberField, PeriodField, PickerOption, Popover, RelativeDateField, SelectField,
};

fn to_screen() -> TSTransform {
    TSTransform::new(vec2(400.0, 75.0), 1.5)
}

fn scene<S: 'static>(
    state: S,
    mut draw: impl FnMut(&mut Ui, &mut S) + 'static,
) -> Harness<'static, S> {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 700.0))
        .build_ui_state(
            move |ui, state: &mut S| {
                let mut shown = to_screen().inverse() * ui.max_rect();
                Scene::new()
                    .zoom_range(0.1..=4.0)
                    .sense(Sense::hover())
                    .max_inner_size(vec2(320.0, 380.0))
                    .show(ui, &mut shown, |ui| draw(ui, state));
            },
            state,
        );
    harness.run_steps(10);
    harness
}

fn press<S>(harness: &mut Harness<'_, S>, layer_rect: Rect) {
    let at: Pos2 = (to_screen() * layer_rect).center();
    harness.event(Event::PointerMoved(at));
    harness.run_steps(2);
    for pressed in [true, false] {
        harness.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        harness.run_steps(2);
    }
    harness.run_steps(4);
}

// RC-INLINE-EDIT-1.4: Cancel discards the draft; the press on it is no press elsewhere.
#[test]
fn cancel_discards_an_inline_edit() {
    let mut harness = scene((Vec::<String>::new(), 0_usize), |ui, (saves, cancels)| {
        let edit = InlineEdit::new("Title", "Plan").show_actions(true).show(ui);
        *cancels += usize::from(edit.cancelled);
        saves.extend(edit.save);
    });
    let read = harness.get_by_role(Role::Button).rect();
    press(&mut harness, read);
    harness.get_by_role(Role::TextInput).type_text("Gone");
    harness.run_steps(4);
    let cancel = harness.get_by_role_and_label(Role::Button, "Cancel").rect();
    press(&mut harness, cancel);
    assert_eq!(*harness.state(), (Vec::new(), 1));
}

// RC-POPOVER-2.3: a second press on the trigger closes a non-modal popover.
#[test]
fn a_second_press_closes_a_popover() {
    let mut harness = scene((), |ui, ()| {
        let trigger = ui.add(Button::new("Pick"));
        Popover::new("p")
            .label("P")
            .non_modal(true)
            .show(&trigger, |ui, _| {
                ui.label("Inside");
            });
    });
    let trigger = harness.get_by_label("Pick").rect();
    press(&mut harness, trigger);
    assert!(harness.query_by_label("Inside").is_some());
    press(&mut harness, trigger);
    assert!(harness.query_by_label("Inside").is_none());
}

/// Whether a field's popup is open after it drew.
type Field = fn(&mut Ui) -> bool;

// RC-OVERLAY-1.7: a second press on a field's trigger closes its popup.
#[test]
fn a_second_press_closes_a_fields_popup() {
    let fields: [(&str, &str, Field); 6] = [
        ("select", "Fruit", |ui| {
            let options = [
                PickerOption::new("a", "Apple"),
                PickerOption::new("b", "Pear"),
            ];
            SelectField::single("Fruit", &mut None)
                .options(options)
                .show(ui)
                .open
        }),
        ("cascader", "Place", |ui| {
            let options = [CascaderOption::new("a", "Attic")];
            CascaderField::new("Place", &mut None)
                .options(&options)
                .show(ui)
                .open
        }),
        ("color", "Fill", |ui| {
            ColorField::new("Fill", &mut None).show(ui).open
        }),
        ("period", "Month", |ui| {
            PeriodField::month("Month", &mut None).show(ui).open
        }),
        ("relative", "Due", |ui| {
            RelativeDateField::date("Due", &mut None)
                .now(0.0)
                .show(ui)
                .open
        }),
        ("date", "Calendar", |ui| {
            DateTimeField::date("Day", &mut None).now(0.0).show(ui).open
        }),
    ];
    for (name, label, show) in fields {
        let mut harness = scene(false, move |ui, open| *open = show(ui));
        let trigger = [Role::ComboBox, Role::Button]
            .into_iter()
            .flat_map(|role| harness.query_all_by_role(role))
            .find(|node| {
                use egui_kittest::kittest::NodeT as _;
                let named = node.accesskit_node().label().unwrap_or_default();
                named.contains(label)
            })
            .unwrap_or_else(|| panic!("{name}: a trigger"))
            .rect();
        press(&mut harness, trigger);
        assert!(*harness.state(), "{name}: the first press opens");
        press(&mut harness, trigger);
        assert!(!*harness.state(), "{name}: the second press closes");
    }
}

// RC-NUMBER-FIELD-2.5: a press on a step button keeps the focus in the input.
#[test]
fn a_step_button_keeps_focus_in_a_number_field() {
    let mut harness = scene(Some(Decimal::from(3)), |ui, value| {
        NumberField::new("Count", value).show_stepper(true).show(ui);
    });
    let input = harness.get_by_role(Role::TextInput).rect();
    press(&mut harness, input);
    assert!(harness.get_by_role(Role::TextInput).is_focused());
    let more = harness
        .query_all_by_role(Role::Button)
        .last()
        .expect("a step button")
        .rect();
    press(&mut harness, more);
    assert!(harness.get_by_role(Role::TextInput).is_focused());
    assert_eq!(*harness.state(), Some(Decimal::from(4)));
}
