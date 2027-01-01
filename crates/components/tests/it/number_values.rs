//! A number field over values of other types than a decimal: floats, integers and a caller's own
//! length, in units, typed as calculations and taken while they are typed. Driven by role and
//! label, as a user would.

use egui::{Key, Role};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    ANGLE_UNITS, Decimal, DecimalError, LENGTH_UNITS, NumberField, NumberFieldResponse, NumberUnit,
    NumberValue, ValidationStatus,
};

use super::support::{Drive as _, page_of};

/// A value and what its field reported.
struct One<V> {
    value: V,
    commits: u32,
    status: ValidationStatus,
    message: Option<String>,
    readable: bool,
}

fn field<'a, V: NumberValue + 'a>(
    value: V,
    show: impl Fn(&mut egui::Ui, &mut V) -> NumberFieldResponse<V> + 'a,
) -> Harness<'a, One<V>> {
    let one = One {
        value,
        commits: 0,
        status: ValidationStatus::default(),
        message: None,
        readable: true,
    };
    let mut harness = page_of(one, move |ui, one: &mut One<V>| {
        let edit = show(ui, &mut one.value);
        one.commits += u32::from(edit.committed);
        one.status = edit.validation.status;
        one.message.clone_from(&edit.validation.message);
        one.readable = edit.typed.is_ok();
    });
    harness.run();
    harness
}

/// Replaces the text of the field named Size.
fn typed<S>(harness: &mut Harness<'_, S>, text: &str) {
    harness.focus(Role::SpinButton, "Size").run();
    harness.press_with(egui::Modifiers::COMMAND, Key::A).run();
    harness.type_in(Role::SpinButton, "Size", text).run();
}

fn shown<S>(harness: &Harness<'_, S>) -> String {
    harness
        .value_of(Role::SpinButton, "Size")
        .unwrap_or_default()
}

fn enter<S>(harness: &mut Harness<'_, S>, text: &str) {
    typed(harness, text);
    harness.press(Key::Enter).run();
}

// RC-NUMBER-FIELD-7.1, RC-NUMBER-FIELD-7.5: floats and integers are edited as they are; an integer rounds what is typed
// and ends where its type does.
#[test]
fn edits_floats_and_integers() {
    let mut harness = field(1.5_f64, |ui, value| NumberField::of("Size", value).show(ui));
    assert_eq!(shown(&harness), "1.5");
    enter(&mut harness, "0.1");
    assert_eq!(harness.state().value.to_bits(), 0.1_f64.to_bits());
    assert_eq!(harness.state().commits, 1);

    let mut harness = field(7_u8, |ui, value| NumberField::of("Size", value).show(ui));
    enter(&mut harness, "12.6");
    assert_eq!(
        (harness.state().value, shown(&harness).as_str()),
        (13, "13")
    );
    enter(&mut harness, "300");
    assert_eq!(harness.state().value, 255);
    harness.press(Key::ArrowUp).run();
    assert_eq!(harness.state().value, 255);
    enter(&mut harness, "-4");
    assert_eq!(harness.state().value, 0);

    let mut harness = field(3_i8, |ui, value| {
        NumberField::of("Size", value).step(10).show(ui)
    });
    enter(&mut harness, "-34");
    assert_eq!(harness.state().value, -30, "steps count from zero");
    enter(&mut harness, "-500");
    assert_eq!(harness.state().value, -30);
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Enter -128 or more.")
    );
}

// RC-NUMBER-FIELD-7.2, RC-NUMBER-FIELD-7.3: digits the field does not show stay in the value until
// the reader changes the number.
#[test]
fn an_unedited_value_keeps_its_digits() {
    let noise = 0.1_f64 + 0.2;
    let mut harness = field(noise, |ui, value| NumberField::of("Size", value).show(ui));
    assert_eq!(shown(&harness), "0.3");
    assert_eq!(harness.state().status, ValidationStatus::Valid);
    // Leaving, and typing the number that shows already, change nothing.
    harness.focus(Role::SpinButton, "Size").run();
    harness.press(Key::Tab).run();
    enter(&mut harness, "0.3");
    assert_eq!(harness.state().value.to_bits(), noise.to_bits());
    assert_eq!(harness.state().commits, 0);

    let mut harness = field(Some(1.234_56_f64), |ui, value| {
        NumberField::of("Size", value)
            .scale(2)
            .max_fraction_digits(2)
            .show(ui)
    });
    assert_eq!(shown(&harness), "1.23");
    assert_eq!(harness.state().status, ValidationStatus::Valid);
    enter(&mut harness, "1.24");
    assert_eq!(harness.state().value, Some(1.24));

    let harness = field(1.234_567e-14_f64, |ui, value| {
        NumberField::of("Size", value)
            .significant_digits(3)
            .show(ui)
    });
    assert_eq!(shown(&harness), "0.0000000000000123");
}

// RC-NUMBER-FIELD-7.4: an emptied field is no value, a number of the caller's, or refused where the
// type always is a number.
#[test]
fn an_emptied_field() {
    let mut harness = field(Some(4_i32), |ui, value| {
        NumberField::of("Size", value).show(ui)
    });
    enter(&mut harness, " ");
    assert_eq!(harness.state().value, None);

    let mut harness = field(4_i32, |ui, value| {
        NumberField::of("Size", value).empty_as(0).show(ui)
    });
    enter(&mut harness, " ");
    assert_eq!((harness.state().value, shown(&harness).as_str()), (0, "0"));

    let mut harness = field(4_i32, |ui, value| NumberField::of("Size", value).show(ui));
    enter(&mut harness, " ");
    assert_eq!(harness.state().value, 4);
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
    assert_eq!(
        harness.state().message.as_deref(),
        Some("A value is required.")
    );
}

/// A length kept in whole nanometres, as an application may have one.
#[derive(Clone, Debug, PartialEq)]
struct Nanometres(i64);

impl NumberValue for Nanometres {
    const SCALE: Option<u32> = Some(0);

    fn to_number(&self) -> Result<Option<Decimal>, DecimalError> {
        self.0.to_number()
    }

    fn from_number(number: Decimal) -> Option<Self> {
        i64::from_number(number).map(Self)
    }
}

// RC-NUMBER-FIELD-7.1, RC-NUMBER-FIELD-8.1, RC-NUMBER-FIELD-9.1: a caller's type in a unit of its
// own shows in another, which the reader types in, and takes other units by name.
#[test]
fn a_length_of_the_caller_in_other_units() {
    let mut harness = field(Nanometres(2_540_000), |ui, value| {
        NumberField::of("Size", value)
            .value_unit(NumberUnit::NM)
            .unit(NumberUnit::MIL)
            .units(&LENGTH_UNITS)
            .max_value(Nanometres(25_400_000))
            .show(ui)
    });
    assert_eq!(shown(&harness), "100");
    enter(&mut harness, "0.5");
    assert_eq!(harness.state().value, Nanometres(12_700));
    enter(&mut harness, "0.1in + 0.254mm");
    assert_eq!(harness.state().value, Nanometres(2_794_000));
    assert_eq!(shown(&harness), "110");
    harness.press(Key::ArrowUp).run();
    assert_eq!(harness.state().value, Nanometres(2_819_400));
    enter(&mut harness, "2 in");
    assert_eq!(harness.state().value, Nanometres(25_400_000));
    enter(&mut harness, "1 mm");
    assert_eq!(harness.state().value, Nanometres(1_000_000));
    assert_eq!(shown(&harness), "39.37007874");
    // Leaving a number that has no end in this unit keeps the value.
    harness.press(Key::Tab).run();
    assert_eq!(harness.state().value, Nanometres(1_000_000));
    enter(&mut harness, "3 miles");
    assert_eq!(harness.state().value, Nanometres(1_000_000));
    let message = harness.state().message.clone().unwrap_or_default();
    assert!(
        message.starts_with("“miles” is not a unit here."),
        "{message}"
    );
}

// RC-NUMBER-FIELD-8.1: a fraction shows as a percentage, and a bound of the value follows the unit.
#[test]
fn a_fraction_shows_as_a_percentage() {
    let mut harness = field(0.35_f32, |ui, value| {
        NumberField::of("Size", value)
            .unit(NumberUnit::PERCENT)
            .max_value(1.0)
            .show_stepper(true)
            .increment(10)
            .show(ui)
    });
    assert_eq!(shown(&harness), "35");
    harness.click(Role::Button, "Increase Size").run();
    assert_eq!(harness.state().value.to_bits(), 0.45_f32.to_bits());
    enter(&mut harness, "250");
    assert_eq!(harness.state().value.to_bits(), 1.0_f32.to_bits());
}

// RC-NUMBER-FIELD-8.2, RC-NUMBER-FIELD-9.2: an angle by its fraction of pi.
#[test]
fn an_angle_from_radians() {
    let mut harness = field(0.0_f64, |ui, value| {
        NumberField::of("Size", value)
            .unit(NumberUnit::DEGREE)
            .units(&ANGLE_UNITS)
            .show(ui)
    });
    enter(&mut harness, "pi/2 rad");
    assert_eq!(harness.state().value.to_bits(), 90.0_f64.to_bits());
    assert_eq!(shown(&harness), "90");
}

// RC-NUMBER-FIELD-2.9: a decimal comma, where the caller asks for one.
#[test]
fn a_decimal_comma() {
    let mut harness = field(1234.5_f64, |ui, value| {
        NumberField::of("Size", value).decimal_comma(true).show(ui)
    });
    assert_eq!(shown(&harness), "1234.5");
    enter(&mut harness, "1,250");
    assert_eq!(harness.state().value.to_bits(), 1.25_f64.to_bits());
}

fn live(ui: &mut egui::Ui, value: &mut Option<f64>) -> NumberFieldResponse<Option<f64>> {
    NumberField::of("Size", value)
        .units(&[])
        .live(true)
        .while_invalid(Some(f64::NAN))
        .show(ui)
}

// RC-NUMBER-FIELD-10.1: a live field's number counts with each key, and Escape puts back the value
// from before, to its last digit.
#[test]
fn a_live_field_counts_while_it_is_typed() {
    let before = 0.1_f64 + 0.2;
    let mut harness = field(Some(before), live);
    typed(&mut harness, "12");
    assert_eq!(harness.state().value, Some(12.0));
    assert_eq!(shown(&harness), "12");
    harness.type_in(Role::SpinButton, "Size", ".50").run();
    assert_eq!(harness.state().value, Some(12.5));
    assert_eq!(shown(&harness), "12.50", "the text stays as typed");
    assert_eq!(harness.state().commits, 0);
    harness.press(Key::Escape).run();
    let back = harness.state().value.map(f64::to_bits);
    assert_eq!(back, Some(before.to_bits()));
    assert_eq!(shown(&harness), "0.3");
    typed(&mut harness, "8");
    harness.press(Key::Tab).run();
    assert_eq!(harness.state().value, Some(8.0));
    assert_eq!(harness.state().commits, 1);
}

// RC-NUMBER-FIELD-10.2: text that is no number is invalid at once, and never counts as the number
// from before.
#[test]
fn invalid_live_text_is_not_the_old_number() {
    let mut harness = field(Some(5.0), live);
    typed(&mut harness, "5 +");
    assert!(harness.state().value.is_some_and(f64::is_nan));
    assert!(!harness.state().readable);
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
    assert_eq!(shown(&harness), "5 +", "the text is kept to go on with");
    harness.type_in(Role::SpinButton, "Size", " 2").run();
    assert_eq!(harness.state().value, Some(7.0));
    assert!(harness.state().readable);
    // Another value from the caller ends the edit, also where the text is no number.
    typed(&mut harness, "x");
    harness.press(Key::Tab).run();
    assert!(harness.state().value.is_some_and(f64::is_nan));
    harness.state_mut().value = Some(5.0);
    harness.run();
    assert_eq!(shown(&harness), "5");
    assert_eq!(harness.state().status, ValidationStatus::Valid);

    // Without a value for it, the last number stays and the response tells.
    let mut harness = field(5_u32, |ui, value| {
        NumberField::of("Size", value).live(true).show(ui)
    });
    typed(&mut harness, "6x");
    assert_eq!(harness.state().value, 5);
    assert!(!harness.state().readable);
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
}

// RC-NUMBER-FIELD-7.1: a float that is no number shows as an invalid empty text and is kept.
#[test]
fn a_value_that_is_no_number() {
    let harness = field(f64::NAN, |ui, value| {
        NumberField::of("Size", value).show(ui)
    });
    assert_eq!(shown(&harness), "");
    assert!(harness.state().value.is_nan());
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
    assert!(harness.query_by_label("Enter a decimal number.").is_some());
}

// RC-NUMBER-FIELD-2.5, RC-NUMBER-FIELD-2.7, RC-NUMBER-FIELD-7.5: at the least number a signed
// type holds the decrement button is disabled, as the increment one is at the most, and assistive
// technology reads both ends.
#[test]
fn rc_number_field_7_5_a_signed_type_ends_the_steps() {
    let stepped = |value: i8| {
        field(value, |ui, value| {
            NumberField::of("Size", value).show_stepper(true).show(ui)
        })
    };
    let least = stepped(-128);
    assert!(least.is_disabled(Role::Button, "Decrease Size"));
    assert!(!least.is_disabled(Role::Button, "Increase Size"));
    assert_eq!(
        super::assistive::reach(&least, Role::SpinButton, "Size")[1..3],
        [Some(-128.0), Some(127.0)]
    );
    let most = stepped(127);
    assert!(most.is_disabled(Role::Button, "Increase Size"));
    assert!(!most.is_disabled(Role::Button, "Decrease Size"));
}
