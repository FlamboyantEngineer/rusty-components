//! What every field does alike: its place in a row that wraps, and how a disabled one is drawn.

use egui::{Rect, Role, Ui, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    Avatar, AvatarGroup, BooleanField, BooleanVariant, Button, ButtonGroup, Checkbox, Choice,
    ChoiceGroup, CodeField, ColorField, Combobox, CopyButton, Decimal, ExpressionField, Input,
    InputGroup, Issue, MaskedTextField, MultiChoiceGroup, NumberField, PinInput, RatingField,
    RichTextDocument, RichTextEditor, SearchField, SelectField, SignaturePad, Size, Switch,
    TagsInput, TextField, Textarea, Theme, UserIdentity, ZoomControl,
};

use super::{drawing::painted_texts, selection_fill::painted, support::fruits};

/// Draws the widget 160 px wide, disabled by itself unless told to be enabled.
type Draw = fn(&mut Ui, bool);

const WIDTH: f32 = 160.0;

fn text() -> String {
    "Oak".to_owned()
}

fn fields() -> Vec<(&'static str, Draw)> {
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

/// The controls that dim their own drawing while disabled, as `.ui-button`, `.ui-checkbox` and a
/// code editor's highlight do; the others are text controls, which are muted.
const DIMMED: [&str; 11] = [
    "button",
    "checkbox",
    "switch",
    "boolean",
    "rating",
    "choice",
    "choices",
    "tags",
    "code field",
    "expression",
    // Its choice of modes.
    "signature",
];

// RC-THEME-2.5, RC-FIELD-1.13: a widget is dimmed to the disabled opacity once, whether it is
// disabled itself, in a disabled `Ui`, or both; a text control is not dimmed at all.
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
        let look = |region: bool, own: bool| {
            let harness = disabled_look(rusty_theme::Flavor::Reference, draw, region, own);
            let opacity = Theme::of_ctx(&harness.ctx).tokens.disabled_opacity;
            (faintest(&harness), opacity)
        };
        // Some parts are translucent while enabled too, such as a signature's line.
        let (enabled, opacity) = look(true, true);
        let expected = if DIMMED.contains(&name) {
            enabled * opacity
        } else {
            enabled
        };
        for (region, own) in [(true, false), (false, true), (false, false)] {
            let (drawn, _) = look(region, own);
            assert!(
                (drawn - expected).abs() < 0.02,
                "{name}, region {region}, own {own}: {drawn} for {expected}"
            );
        }
    }
}

/// `draw` in `flavor`, in a region that is enabled or not and enabled itself or not.
fn disabled_look(
    flavor: rusty_theme::Flavor,
    draw: Draw,
    region: bool,
    own: bool,
) -> Harness<'static> {
    let mut harness = Harness::new_ui(move |ui| {
        rusty_theme::install(ui.ctx(), flavor);
        ui.add_enabled_ui(region, |ui| draw(ui, own));
    });
    harness.run_steps(4);
    harness
}

// RC-FIELD-1.13, 2.1: a disabled field keeps its label at full strength, and its text control the
// border over the inactive fill, with muted text; the shadcn look of an input fades the control as
// a whole and leaves the label.
#[test]
fn a_disabled_field_keeps_its_label_and_frame() {
    use rusty_theme::Flavor;
    let labels = [
        "Name", "Count", "Pin", "Tree", "Color", "Tags", "Kind", "Rating",
    ];
    let framed = [
        "text", "number", "search", "color", "select", "input", "group",
    ];
    for (name, draw) in fields() {
        for (region, own) in [(true, false), (false, true)] {
            let harness = disabled_look(Flavor::Reference, draw, region, own);
            let theme = Theme::of_ctx(&harness.ctx);
            let texts = painted_texts(&harness);
            for text in texts
                .iter()
                .filter(|run| labels.contains(&run.text.as_str()))
            {
                assert_eq!(text.color, theme.text(), "{name}: the label");
            }
            for text in texts.iter().filter(|run| run.text == "Oak") {
                if !DIMMED.contains(&name) {
                    assert_eq!(text.color, theme.muted(), "{name}: the text");
                }
            }
            if framed.contains(&name) {
                let (fills, borders) = painted(&harness);
                let fill = theme.tokens.field_fill_inactive.color();
                assert!(fills.contains(&fill), "{name}: the inactive fill");
                let edge = theme.tokens.field_border.color();
                assert!(borders.contains(&edge), "{name}: the whole border");
            }
        }
    }
    let text = fields()[0].1;
    for (region, own) in [(true, false), (false, true), (false, false)] {
        let harness = disabled_look(Flavor::Shadcn, text, region, own);
        let theme = Theme::of_ctx(&harness.ctx);
        let color = |wanted: &str| {
            let texts = painted_texts(&harness);
            let run = texts.into_iter().find(|run| run.text == wanted);
            run.map(|run| run.color)
        };
        assert_eq!(color("Name"), Some(theme.text()), "the label");
        let ink = color("Oak").expect("the text");
        let faded = theme.disabled(theme.text());
        assert!(ink.a().abs_diff(faded.a()) <= 1, "{ink:?} for {faded:?}");
        let (_, borders) = painted(&harness);
        let edge = theme.disabled(theme.tokens.field_border.color());
        assert!(
            borders
                .iter()
                .any(|color| color.a().abs_diff(edge.a()) <= 1),
            "{borders:?}"
        );
    }
}

// RC-COMBOBOX-1.2, RC-FIELD-1.12: `size` sets the height of a control's frame, and a row of small
// controls is no taller than they are.
#[test]
fn a_size_sets_the_height() {
    type Sized = fn(&mut Ui, Size);
    let controls: [(&str, Sized); 7] = [
        ("combobox", |ui, size| {
            let _ = Combobox::single("fruit", &mut None)
                .label("Fruit")
                .size(size)
                .show(ui);
        }),
        ("input group", |ui, size| {
            ui.add(InputGroup::input(&mut text()).label("Name").size(size));
        }),
        ("input", |ui, size| {
            ui.add(Input::new(&mut text()).label("Name").size(size));
        }),
        ("search", |ui, size| {
            let _ = SearchField::new("Find", &mut "oak".to_owned())
                .size(size)
                .show(ui);
        }),
        ("zoom", |ui, size| {
            let _ = ZoomControl::new(&mut 1.0).size(size).show(ui);
        }),
        ("copy", |ui, size| {
            let _ = CopyButton::new("oak").size(size).show(ui);
        }),
        ("buttons", |ui, size| {
            let _ = ButtonGroup::new()
                .button(Button::new("Oak").size(size))
                .button(Button::new("Fir").size(size))
                .show(ui);
        }),
    ];
    let people: [(&str, Sized); 2] = [
        ("avatars", |ui, size| {
            ui.add(AvatarGroup::new([Avatar::new("Ada Oak"), Avatar::new("Bo Fir")]).size(size));
        }),
        ("identity", |ui, size| {
            ui.add(UserIdentity::new(Avatar::new("Ada Oak")).size(size));
        }),
    ];
    let height = |draw: Sized, size: Size| {
        let mut harness = Harness::new_ui_state(
            move |ui, height: &mut f32| {
                *height = ui.vertical(|ui| draw(ui, size)).response.rect.height();
            },
            0.0,
        );
        harness.run_steps(3);
        *harness.state()
    };
    let sizes = [Size::Xs, Size::Sm, Size::Md, Size::Lg];
    for (name, draw) in controls {
        let heights = sizes.map(|size| height(draw, size));
        assert_eq!(heights, [20.0, 24.0, 28.0, 32.0], "{name}");
    }
    for (name, draw) in people {
        let heights = sizes.map(|size| height(draw, size));
        assert_eq!(heights, [20.0, 24.0, 32.0, 40.0], "{name}");
    }
}

// RC-COMBOBOX-1.2: chips keep a medium combobox 28 px tall, and the text typed beside them stands
// on their middle.
#[test]
fn a_chip_keeps_the_height_of_a_combobox() {
    let mut harness = Harness::new_ui_state(
        |ui, state: &mut (Vec<String>, f32)| {
            let (values, height) = state;
            let shown = ui.vertical(|ui| {
                Combobox::multiple("fruit", values)
                    .label("Fruit")
                    .default_items(fruits())
                    .show(ui)
            });
            *height = shown.response.rect.height();
        },
        (vec!["apple".to_owned()], 0.0),
    );
    harness.run_steps(3);
    assert_eq!(harness.state().1, 28.0);
    let chip = harness.get_by_label("Remove Apple").rect();
    let text = harness.get_by_role(Role::EditableComboBox).rect();
    assert!(
        (chip.center().y - text.center().y).abs() <= 1.0,
        "{chip:?} {text:?}"
    );
}

/// The borders a boolean field paints, saved as `false`, over `value` and with `issue`.
fn boolean_borders(
    variant: BooleanVariant,
    value: bool,
    issue: Option<Issue>,
) -> (Vec<egui::Color32>, &'static rusty_theme::Tokens) {
    let mut harness = Harness::new_ui(move |ui| {
        let issue = issue.clone();
        let _ = BooleanField::new("Ready", &mut Some(value))
            .variant(variant)
            .committed(Some(false))
            .validate(move |_| issue.clone().into_iter().collect())
            .show(ui);
    });
    harness.run_steps(4);
    let borders = painted(&harness).1;
    (borders, Theme::of_ctx(&harness.ctx).tokens)
}

// RC-BOOLEAN-FIELD-2.3: an unsaved value borders the control in the dirty tone, a warning the
// button and the dropdown in its own, and an error comes before both.
#[test]
fn a_boolean_field_shows_its_state_in_its_border() {
    for (variant, warns) in [
        (BooleanVariant::Checkbox, false),
        (BooleanVariant::Switch, false),
        (BooleanVariant::Dropdown, true),
        (BooleanVariant::ToggleButton, true),
    ] {
        let (clean, tokens) = boolean_borders(variant, false, None);
        let [dirty, warning, danger] =
            [&tokens.dirty, &tokens.warning, &tokens.danger].map(|token| token.color());
        assert!(!clean.contains(&dirty), "{variant:?}");
        let borders = |issue| boolean_borders(variant, true, issue).0;
        assert!(borders(None).contains(&dirty), "{variant:?}");
        let warned = borders(Some(Issue::warning("Check this")));
        assert_eq!(warned.contains(&warning), warns, "{variant:?}");
        assert_eq!(warned.contains(&dirty), !warns, "{variant:?}");
        let failed = borders(Some(Issue::error("Wrong")));
        assert!(failed.contains(&danger), "{variant:?}");
        assert!(!failed.contains(&dirty), "{variant:?}");
    }
    let segments = boolean_borders(BooleanVariant::Segmented, true, None);
    assert!(!segments.0.contains(&segments.1.dirty.color()));
}
