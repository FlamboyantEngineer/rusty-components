//! The number field lab: exact decimals typed into a draft, read on Enter or on leaving, stepped
//! by keys and buttons; bounds, scale, units, states and two independent fields with an explicit
//! Apply beside each.

use egui::Ui;
use rusty_components::{
    ANGLE_UNITS, Button, CommitBehavior, Decimal, LENGTH_UNITS, LabelLayout, NumberField,
    NumberUnit, Rounding, SegmentedChoice, Size, Stepper, Switch, Variant,
};

use crate::section::{caption, log, row, section};

/// Fields side by side, top-aligned so their labels share a line, wrapping when narrow.
fn fields(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let layout = egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true);
    ui.with_layout(layout, |ui| {
        ui.spacing_mut().item_spacing = egui::vec2(16.0, 12.0);
        content(ui);
    });
}

/// What the number field samples keep between frames.
#[derive(Debug)]
pub struct NumberFieldState {
    levels: [Option<Decimal>; 2],
    applied: [Option<Decimal>; 2],
    submissions: u32,
    available: bool,
    rejected_port: Decimal,
    port: Option<Decimal>,
    gain: Option<Decimal>,
    limit: Option<Decimal>,
    exact: Option<Decimal>,
    offset: [Option<Decimal>; 2],
    sizes: [Option<Decimal>; 4],
    empty: Option<Decimal>,
    states: [Option<Decimal>; 3],
    /// A length in whole nanometres, and the unit it shows in.
    width: i64,
    width_unit: NumberUnit<'static>,
    /// Degrees.
    turn: f64,
    /// A fraction of 1.
    share: f32,
    copies: u8,
    /// The sides of a rectangle, taken while they are typed.
    sides: [Option<f64>; 2],
}

impl Default for NumberFieldState {
    fn default() -> Self {
        let d = |text: &str| text.parse().ok();
        Self {
            levels: [d("250"), d("1200")],
            applied: [d("250"), d("1200")],
            submissions: 0,
            available: true,
            rejected_port: Decimal::from(8080),
            port: d("8080"),
            gain: d("1.25"),
            limit: d("12.5"),
            exact: d("9007199254740993.000000000001"),
            offset: [d("12.7"), d("0")],
            sizes: [d("12"), d("12"), d("12"), d("12")],
            empty: None,
            states: [d("42.5"), d("42.5"), d("42.5")],
            width: 1_270_000,
            width_unit: NumberUnit::MM,
            turn: 45.0,
            share: 0.35,
            copies: 3,
            sides: [Some(12.5), Some(4.0)],
        }
    }
}

fn text(value: Option<Decimal>) -> String {
    value.map_or_else(|| "empty".to_owned(), |value| value.to_string())
}

/// Draws the lab.
pub fn number_field(ui: &mut Ui, state: &mut NumberFieldState) {
    explicit_apply(ui, state);
    section(
        ui,
        "Bounds, step and units",
        "The arrows and buttons step by 0.05 between 0 and 10; typed values snap onto the grid when read. The unit is literal text the field never reads.",
        |ui| {
            fields(ui, |ui| {
                let edit = NumberField::new("Gain", &mut state.gain)
                    .min(0)
                    .max(10)
                    .step(Decimal::from_scaled(5, 2))
                    .min_fraction_digits(2)
                    .end_adornment("dB")
                    .show_stepper(true)
                    .description("0 to 10 in steps of 0.05")
                    .show(ui);
                if edit.committed {
                    let value = text(state.gain);
                    log(ui, format!("Gain committed {value}"));
                }
                let edit = NumberField::new("Limit", &mut state.limit)
                    .min(0)
                    .max(50)
                    .scale(1)
                    .commit_behavior(CommitBehavior::Validate)
                    .end_adornment("A")
                    .description("Validate: kept as typed and reported")
                    .show(ui);
                if edit.committed {
                    let value = text(state.limit);
                    log(ui, format!("Limit committed {value}"));
                }
            });
        },
    );
    section(
        ui,
        "Caller errors and exact values",
        "The caller rejects a port in use; the field holds digits no float can.",
        |ui| {
            fields(ui, |ui| {
                let taken = state.port == Some(state.rejected_port);
                let edit = NumberField::new("Port", &mut state.port)
                    .min(1)
                    .max(65535)
                    // Whole ports are reachable even when the raw grid has 39 fraction digits.
                    .step(Decimal::from_scaled(1, 39))
                    .scale(0)
                    .grouping(false)
                    .required(true)
                    .error(taken.then_some("Port 8080 is in use."))
                    .show(ui);
                if edit.committed {
                    let value = text(state.port);
                    log(ui, format!("Port committed {value}"));
                }
                let _ = NumberField::new("Exact", &mut state.exact)
                    .rounding(Rounding::HalfEven)
                    .description("Typing and stepping stay exact")
                    .show(ui);
            });
        },
    );
    increments(ui, state);
    values(ui, state);
    live(ui, state);
    section(ui, "Sizes", "xs, sm, md and lg, with step buttons.", |ui| {
        fields(ui, |ui| {
            for (size, value) in Size::ALL.into_iter().zip(&mut state.sizes) {
                let _ = NumberField::new(format!("Size {}", size.name()), value)
                    .size(size)
                    .show_stepper(true)
                    .width(200.0)
                    .end_adornment("px")
                    .show(ui);
            }
        });
    });
    section(
        ui,
        "States",
        "Empty with a placeholder, read-only, disabled; a label beside the control.",
        |ui| {
            let [read_only, disabled, beside] = &mut state.states;
            fields(ui, |ui| {
                let _ = NumberField::new("Empty", &mut state.empty)
                    .placeholder("No value")
                    .show(ui);
                let _ = NumberField::new("Read-only", read_only)
                    .read_only(true)
                    .show_stepper(true)
                    .show(ui);
                let _ = NumberField::new("Disabled", disabled)
                    .enabled(false)
                    .show_stepper(true)
                    .show(ui);
            });
            let _ = NumberField::new("Beside", beside)
                .label_layout(LabelLayout::LabelColonControl)
                .show(ui);
        },
    );
}

/// The mock host's reader: a sum in millimetres of terms in mm or in.
fn millimetres(text: &str) -> Result<Decimal, String> {
    let mut sum = 0_i128;
    for term in text.split('+').map(str::trim) {
        let (number, tenths) = term.strip_suffix("in").map_or_else(
            || (term.strip_suffix("mm").unwrap_or(term), 10),
            |number| (number, 254),
        );
        let number = number.trim().parse::<i32>().ok();
        let number = number.ok_or("Enter a sum such as 2in + 3mm")?;
        sum += i128::from(number) * tenths;
    }
    Ok(Decimal::from_scaled(sum, 1))
}

/// Steps apart from the grid, finer with Shift, for a length and for an angle.
fn increments(ui: &mut Ui, state: &mut NumberFieldState) {
    section(
        ui,
        "Increments",
        "The arrows and buttons move the value from where it is, less far while Shift is held. Typed values are not rounded. The angle's buttons turn counterclockwise, which is up, and clockwise.",
        |ui| {
            let [offset, angle] = &mut state.offset;
            fields(ui, |ui| {
                let edit = NumberField::new("Offset", offset)
                    .increment(1)
                    .fine_increment(Decimal::from_scaled(1, 1))
                    .end_adornment("mm")
                    .show_stepper(true)
                    .expression(&millimetres)
                    .description("1 mm, or 0.1 mm with Shift. Takes a sum such as 2in + 3mm")
                    .show(ui);
                if edit.committed {
                    let value = text(*offset);
                    log(ui, format!("Offset committed {value}"));
                }
                let edit = NumberField::new("Angle", angle)
                    .increment(90)
                    .fine_increment(5)
                    .end_adornment("°")
                    .show_stepper(true)
                    .stepper(Stepper::Turn)
                    .description("A quarter turn, or 5° with Shift")
                    .show(ui);
                if edit.committed {
                    let value = text(*angle);
                    log(ui, format!("Angle committed {value}"));
                }
            });
        },
    );
}

/// Numbers of other types than a decimal, in units.
fn values(ui: &mut Ui, state: &mut NumberFieldState) {
    section(
        ui,
        "Any number, with units",
        "The width is a whole number of nanometres shown in the unit picked. Type 2in + 3mm, 1 1/2 in or 1e-3 m. Changing the unit, or leaving the field, never changes the value. The angle takes pi/2 rad, the share is a fraction of 1, and the copies end where their type does, at 255.",
        |ui| {
            let units = [NumberUnit::MM, NumberUnit::MIL, NumberUnit::INCH];
            ui.horizontal(|ui| {
                ui.add(
                    SegmentedChoice::new(
                        &mut state.width_unit,
                        units.map(|unit| (unit, unit.symbol())),
                    )
                    .label("Unit of the width"),
                );
            });
            ui.add_space(8.0);
            fields(ui, |ui| {
                let kept = format!("{} nm", state.width);
                let edit = NumberField::of("Width", &mut state.width)
                    .value_unit(NumberUnit::NM)
                    .unit(state.width_unit)
                    .units(&LENGTH_UNITS)
                    .min(0)
                    .description(kept)
                    .show(ui);
                if edit.committed {
                    log(ui, format!("Width committed {} nm", state.width));
                }
                NumberField::of("Direction", &mut state.turn)
                    .unit(NumberUnit::DEGREE)
                    .units(&ANGLE_UNITS)
                    .show(ui);
            });
            ui.add_space(8.0);
            fields(ui, |ui| {
                NumberField::of("Share", &mut state.share)
                    .unit(NumberUnit::PERCENT)
                    .min(0)
                    .max(100)
                    .increment(10)
                    .show_stepper(true)
                    .show(ui);
                NumberField::of("Copies", &mut state.copies)
                    .show_stepper(true)
                    .show(ui);
            });
        },
    );
}

/// Fields that count while they are typed.
fn live(ui: &mut Ui, state: &mut NumberFieldState) {
    section(
        ui,
        "Live",
        "The area follows each key. Text that is no number is reported at once and gives no area, not the one from before. Escape puts the number back. A decimal comma is read too.",
        |ui| {
            let [width, height] = &mut state.sides;
            fields(ui, |ui| {
                for (label, side) in [
                    ("Rectangle width", &mut *width),
                    ("Rectangle height", &mut *height),
                ] {
                    NumberField::of(label, side)
                        .unit(NumberUnit::CM)
                        .value_unit(NumberUnit::CM)
                        .units(&LENGTH_UNITS)
                        .decimal_comma(true)
                        .live(true)
                        .while_invalid(Some(f64::NAN))
                        .show(ui);
                }
            });
            let area = width.zip(*height).map(|(width, height)| width * height);
            let area = area.filter(|area| area.is_finite());
            let area = area.map_or_else(|| "none".to_owned(), |area| format!("{area:.2} cm²"));
            caption(ui, &format!("Area: {area}"));
        },
    );
}

/// Two fields, each with an Apply button, where the caller sends only an explicit submission.
fn explicit_apply(ui: &mut Ui, state: &mut NumberFieldState) {
    section(
        ui,
        "Explicit apply",
        "Two fields keep their own drafts. Enter or Apply submits a valid value; typing, stepping and leaving never do. Leaving or stepping commits the field's value, which stays dirty against the applied one until submitted.",
        |ui| {
            row(ui, |ui| {
                let _ = ui.add(Switch::new(&mut state.available, "Available"));
                caption(ui, &format!("Submissions: {}", state.submissions));
            });
            ui.add_space(8.0);
            for index in 0..2 {
                ui.push_id(index, |ui| apply_row(ui, state, index));
            }
        },
    );
}

fn apply_row(ui: &mut Ui, state: &mut NumberFieldState, index: usize) {
    fields(ui, |ui| {
        let available = state.available;
        let Some(level) = state.levels.get_mut(index) else {
            return;
        };
        let applied = state.applied.get(index).copied().flatten();
        let edit = NumberField::new(format!("Level {}", index + 1), level)
            .id_salt(("level", index))
            .committed_value(applied)
            .min(10)
            .max(6000)
            .step(10)
            .commit_behavior(CommitBehavior::Validate)
            .end_adornment("mV")
            .show_stepper(true)
            .enabled(available)
            .description(if available {
                "10 to 6,000 in steps of 10"
            } else {
                "Unavailable: the source is offline"
            })
            .show(ui);
        let level = *level;
        let valid = available && !edit.validation.is_invalid() && level.is_some();
        // Apply and the applied value on the control's line, under the field's label.
        let label_line = ui.text_style_height(&egui::TextStyle::Body) + 4.0;
        let apply = ui
            .vertical(|ui| {
                ui.add_space(label_line);
                ui.horizontal(|ui| {
                    let apply = ui.add(
                        Button::new("Apply")
                            .variant(Variant::Primary)
                            .enabled(available),
                    );
                    caption(ui, &format!("Applied {} mV", text(applied)));
                    apply
                })
                .inner
            })
            .inner;
        if valid && (apply.clicked() || edit.entered) {
            if let Some(slot) = state.applied.get_mut(index) {
                *slot = level;
            }
            state.submissions += 1;
            let value = text(level);
            log(ui, format!("Level {} submitted {value} mV", index + 1));
        } else if apply.clicked() || edit.entered {
            log(ui, format!("Level {} not submitted: invalid", index + 1));
        }
    });
}
