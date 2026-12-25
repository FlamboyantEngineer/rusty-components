//! What every field does alike: its place in a row that wraps, and how a disabled one is drawn.

use egui::{Rect, Ui, vec2};
use egui_kittest::Harness;
use rusty_components::{
    BooleanField, Button, Checkbox, Choice, ChoiceGroup, CodeEditor, CodeField, ColorField,
    Decimal, ExpressionField, Input, InputGroup, MaskedTextField, MultiChoiceGroup, NumberField,
    PinInput, RatingField, RichTextDocument, RichTextEditor, SearchField, SelectField,
    SignaturePad, Switch, TagsInput, TextField, Textarea, Theme,
};

use super::{drawing::painted_texts, selection_fill::painted};

/// Draws the widget 160 px wide, disabled by itself unless told to be enabled.
type Draw = fn(&mut Ui, bool);

const WIDTH: f32 = 160.0;

fn fields() -> Vec<(&'static str, Draw)> {
    fn text() -> String {
        "Oak".to_owned()
    }
    vec![
        ("text", |ui, on| {
            let mut value = text();
            let field = TextField::new("Name", &mut value).width(WIDTH);
            let _ = field.enabled(on).show(ui);
        }),
        ("masked", |ui, on| {
            let mut value = "12".to_owned();
            let field = MaskedTextField::new("Code", &mut value, "0000").width(WIDTH);
            let _ = field.enabled(on).show(ui);
        }),
        ("number", |ui, on| {
            let mut value = Some(Decimal::from(3));
            let field = NumberField::new("Count", &mut value).width(WIDTH);
            let _ = field.enabled(on).show(ui);
        }),
        ("search", |ui, on| {
            let mut value = text();
            let field = SearchField::new("Find", &mut value).width(WIDTH);
            let _ = field.enabled(on).show(ui);
        }),
        ("boolean", |ui, on| {
            let mut value = Some(true);
            let field = BooleanField::new("Ready", &mut value).width(WIDTH);
            let _ = field.enabled(on).show(ui);
        }),
        ("rating", |ui, on| {
            let mut value = Some(2.0);
            let field = RatingField::new("Rating", &mut value).width(WIDTH);
            let _ = field.enabled(on).show(ui);
        }),
        ("choice", |ui, on| {
            let mut value = Some("a");
            let group = ChoiceGroup::new("Kind", &mut value)
                .choice(Choice::new("a", "Oak"))
                .choice(Choice::new("b", "Fir"));
            let _ = group.width(WIDTH).enabled(on).show(ui);
        }),
        ("choices", |ui, on| {
            let mut value = vec!["a"];
            let group = MultiChoiceGroup::new("Kinds", &mut value)
                .choice(Choice::new("a", "Oak"))
                .choice(Choice::new("b", "Fir"));
            let _ = group.width(WIDTH).enabled(on).show(ui);
        }),
        ("pin", |ui, on| {
            let mut value = "12".to_owned();
            let field = PinInput::new("Pin", &mut value, 4).width(WIDTH);
            let _ = field.enabled(on).show(ui);
        }),
        ("tags", |ui, on| {
            let mut value = vec![text()];
            let field = TagsInput::new("Tags", &mut value).width(WIDTH);
            let _ = field.enabled(on).show(ui);
        }),
        ("select", |ui, on| {
            let mut value = None;
            let field = SelectField::single("Tree", &mut value).width(WIDTH);
            let _ = field.enabled(on).show(ui);
        }),
        ("color", |ui, on| {
            let mut value = Some("#336699".to_owned());
            let field = ColorField::new("Color", &mut value).width(WIDTH);
            let _ = field.enabled(on).show(ui);
        }),
        ("expression", |ui, on| {
            let mut value = text();
            let field = ExpressionField::new("Sum", &mut value).width(WIDTH);
            let _ = field.enabled(on).show(ui);
        }),
        ("code field", |ui, on| {
            let mut value = text();
            let field = CodeField::new("Source", &mut value).width(WIDTH);
            let _ = field.enabled(on).show(ui);
        }),
        ("rich text", |ui, on| {
            let mut value = RichTextDocument::default();
            let field = RichTextEditor::new("Note", &mut value).width(WIDTH);
            let _ = field.enabled(on).show(ui);
        }),
        ("signature", |ui, on| {
            let mut value = None;
            let field = SignaturePad::new("Sign", &mut value).width(WIDTH);
            let _ = field.enabled(on).show(ui);
        }),
        ("input", |ui, on| {
            ui.add(
                Input::new(&mut text())
                    .label("Name")
                    .width(WIDTH)
                    .enabled(on),
            );
        }),
        ("textarea", |ui, on| {
            ui.add(
                Textarea::new(&mut text())
                    .label("Name")
                    .width(WIDTH)
                    .enabled(on),
            );
        }),
        ("group", |ui, on| {
            ui.add(
                InputGroup::input(&mut text())
                    .label("Name")
                    .width(WIDTH)
                    .enabled(on),
            );
        }),
    ]
}

/// Where three of the field stand in a row that wraps 400 px wide.
fn places(draw: Draw) -> Vec<Rect> {
    let mut harness = Harness::builder()
        .with_size(vec2(400.0, 1200.0))
        .build_ui_state(
            move |ui, places: &mut Vec<Rect>| {
                places.clear();
                ui.horizontal_wrapped(|ui| {
                    for _ in 0..3 {
                        draw(ui, true);
                        places.push(ui.min_rect());
                    }
                });
            },
            Vec::new(),
        );
    harness.run_steps(3);
    harness.state().clone()
}

// RC-FIELD-1.9: two fields of 160 px fit a wrapping row of 400, and the third goes to the next line.
#[test]
fn a_field_without_room_goes_to_the_next_line() {
    for (name, draw) in fields() {
        let places = places(draw);
        let [one, two, three] = places.as_slice() else {
            panic!("{name}: three fields");
        };
        assert!(
            three.right() <= 400.0,
            "{name}: {three:?} runs out of the row"
        );
        assert!(
            two.right() > one.right() + 100.0,
            "{name}: two share a line"
        );
        assert!(
            three.bottom() > two.bottom() + 10.0,
            "{name}: the third is below"
        );
    }
}

/// The faintest color painted, from 0 to 1.
fn faintest(harness: &Harness<'_>) -> f32 {
    let (fills, borders) = painted(harness);
    fills
        .into_iter()
        .chain(borders)
        .chain(painted_texts(harness).into_iter().map(|text| text.color))
        .map(|color| f32::from(color.a()) / 255.0)
        .filter(|alpha| *alpha > 0.0)
        .fold(1.0, f32::min)
}

// RC-THEME-2.5: a widget is dimmed to the disabled opacity once, whether it is disabled itself, in
// a disabled `Ui`, or both.
#[test]
fn a_disabled_widget_is_dimmed_once() {
    let widgets: [(&str, Draw); 3] = [
        ("button", |ui, on| {
            ui.add(Button::new("Go").enabled(on));
        }),
        ("checkbox", |ui, on| {
            ui.add_enabled(on, Checkbox::new(&mut true, "Go"));
        }),
        ("switch", |ui, on| {
            ui.add_enabled(on, Switch::new(&mut true, "Go"));
        }),
    ];
    for (name, draw) in fields().into_iter().chain(widgets) {
        for (region, own) in [(true, false), (false, true), (false, false)] {
            let mut harness = Harness::new_ui(move |ui| {
                ui.add_enabled_ui(region, |ui| draw(ui, own));
            });
            harness.run_steps(4);
            let opacity = Theme::of_ctx(&harness.ctx).tokens.disabled_opacity;
            let faintest = faintest(&harness);
            assert!(
                (faintest - opacity).abs() < 0.02,
                "{name}, region {region}, own {own}: {faintest} for {opacity}"
            );
        }
    }
}
