//! Number field (`specs/NUMBER-FIELD.md`): ui-components' `NumberField` with
//! `valueType="decimal"`, a number of any type in a [`crate::Field`], typed into a draft that
//! becomes the value on Enter, Tab or focus leaving, and stepped by the arrow keys and optional
//! buttons.

mod control;
mod decimal;
mod expression;
mod rules;
mod stepper;
pub(crate) mod text;
mod unit;
mod value;

use egui::{Id, Response, Ui};
use rusty_theme::Size;

pub use decimal::{Decimal, DecimalError, Rounding};
pub use expression::{
    NumberExpressionError, NumberExpressionProblem, NumberReader, read_number_expression,
};
pub use rules::CommitBehavior;
pub use stepper::Stepper;
pub use unit::{ANGLE_UNITS, LENGTH_UNITS, NumberUnit};
pub use value::NumberValue;

use crate::common::{memory, setters};
use crate::{
    field::{Density, Issue, LabelLayout, Validation, Validity},
    field_value::{FieldOptions, Saved},
};
use control::{Control, Drawn, EmptyText, Link, Reader};
use rules::Rules;
use text::Format;
use unit::Conversion;
use value::is_same;

/// What [`NumberField::show`] returns.
#[derive(Debug)]
pub struct NumberFieldResponse<V = Option<Decimal>> {
    /// The input's response. `changed()` when the value changed this frame (`onChange`).
    pub response: Response,
    /// The field committed its value this frame (`onCommit`): Enter, a step or focus leaving
    /// the field, when the value differs from the committed value.
    pub committed: bool,
    /// Enter was pressed in the input on readable text, which a form reads as its implicit
    /// submission (RC-NUMBER-FIELD-2.1). The field has read the draft first.
    pub entered: bool,
    /// The field's validation: the draft's, the rules' and the caller's issues.
    pub validation: Validation,
    /// The value differs from the committed value.
    pub dirty: bool,
    /// The value the field takes when its text is read as it stands now, so a caller can judge a
    /// number while it is typed (RC-NUMBER-FIELD-2.8). An error while the text spells no number.
    pub typed: Result<V, DecimalError>,
}

/// A field for a number. [`NumberField::new`] edits an exact decimal, `&mut Option<Decimal>`,
/// `None` while empty: `9007199254740993` and `0.1 + 0.2` stay exact (RC-NUMBER-FIELD-1).
/// [`NumberField::of`] edits any [`NumberValue`]: a float, an integer, their options and a type of
/// the application's own (RC-NUMBER-FIELD-7).
///
/// The text being typed stays apart from the value until Enter, Tab or focus leaving reads it;
/// partial text such as `-` or `1.` stays in the input and reports `decimalUnreadable` meanwhile
/// (RC-NUMBER-FIELD-2). A value outside the bounds, step or scale snaps onto them when read, or
/// with [`CommitBehavior::Validate`] stays and reports (RC-NUMBER-FIELD-3).
///
/// A press elsewhere reads the draft as well, so a button drawn before the field acts on the
/// number typed. A release that reaches the same frame as its press comes too early for that:
/// read the values after drawing the fields where it matters.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::{Decimal, NumberField};
/// let mut value = Some(Decimal::from(250));
/// let edit = NumberField::new("Level", &mut value)
///     .min(10).max(6000).step(10)
///     .end_adornment("mV")
///     .show_stepper(true)
///     .show(ui);
/// if edit.committed {
///     // The reader pressed Enter, stepped or left the field with a new value.
/// }
/// # });
/// ```
///
/// A length kept in millimetres as a float, shown in mils, typed also as `2in + 3mm`:
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::{LENGTH_UNITS, NumberField, NumberUnit};
/// let mut width = 0.254_f64;
/// NumberField::of("Width", &mut width)
///     .unit(NumberUnit::MIL)
///     .units(&LENGTH_UNITS)
///     .show(ui);
/// # });
/// ```
#[must_use = "draw it with `.show(ui)`"]
pub struct NumberField<'a, V = Option<Decimal>> {
    value: &'a mut V,
    committed: Option<V>,
    value_unit: NumberUnit<'a>,
    min_value: Option<V>,
    max_value: Option<V>,
    while_invalid: Option<V>,
    control: Control<'a>,
}

/// A live edit between frames: the caller's value holds what is typed so far.
#[derive(Clone, Debug)]
struct Edit<V> {
    /// The value before the edit, which Escape puts back.
    before: V,
    /// The value as the field left it.
    left: V,
    /// The number the field shows for it.
    shown: Option<Decimal>,
}

impl<'a> NumberField<'a> {
    /// A field named `label` holding the decimal `value`. [`NumberField::of`] takes other numbers.
    pub fn new(label: impl Into<String>, value: &'a mut Option<Decimal>) -> Self {
        Self::of(label, value)
    }
}

impl<'a, V: NumberValue> NumberField<'a, V> {
    /// A field named `label` holding `value`, a number of any type (RC-NUMBER-FIELD-7.1).
    ///
    /// ```no_run
    /// # egui::__run_test_ui(|ui| {
    /// # use rusty_components::NumberField;
    /// let (mut count, mut ratio) = (3_u32, Some(0.5_f64));
    /// NumberField::of("Count", &mut count).max(10).show(ui);
    /// NumberField::of("Ratio", &mut ratio).show(ui);
    /// # });
    /// ```
    pub fn of(label: impl Into<String>, value: &'a mut V) -> Self {
        Self {
            value,
            committed: None,
            value_unit: NumberUnit::default(),
            min_value: None,
            max_value: None,
            while_invalid: None,
            control: Control {
                options: FieldOptions::new(label.into()),
                committed: None,
                rules: Rules::default(),
                behavior: CommitBehavior::default(),
                format: Format::default(),
                reader: None,
                unit: NumberUnit::default(),
                decimal_comma: false,
                empty: if V::empty().is_some() {
                    EmptyText::None
                } else {
                    EmptyText::Refused
                },
                live: false,
                increment: None,
                fine_increment: None,
                show_stepper: false,
                stepper: Stepper::default(),
                start_adornment: None,
                end_adornment: None,
                placeholder: None,
                issues: Vec::new(),
            },
        }
    }

    setters! {
        /// Names the field's state, which keeps the draft; the label names it by default.
        id_salt(id_salt: impl egui::AsIdSalt) => control.options.id_salt = Some(egui::IdSalt::new(id_salt));
        /// The committed value (`committedValue`), which the field is dirty against. Without it the
        /// field keeps its own, starting at the value and moving on each commit.
        committed_value(committed: V) => committed = Some(committed);
        /// The smallest value (`minValue`), also the origin of the step grid.
        min(min: impl Into<Decimal>) => control.rules.min = Some(min.into());
        /// The largest value (`maxValue`).
        max(max: impl Into<Decimal>) => control.rules.max = Some(max.into());
        /// The step of the arrow keys and buttons, and the grid values lie on, counted from the
        /// minimum or 0. Without one, values only keep within the bounds and the arrows add 1.
        step(step: impl Into<Decimal>) => control.rules.step = Some(step.into());
        /// The fraction digits the value keeps at most (`scale`); typed and stepped values round to
        /// it by the [`Rounding`].
        scale(scale: u32) => control.rules.scale = Some(scale);
        /// How a value with more fraction digits than the scale rounds (`roundingMode`).
        rounding(rounding: Rounding) => control.rules.rounding = rounding;
        /// What reading the draft does with a value outside the rules (`commitBehavior`).
        commit_behavior(behavior: CommitBehavior) => control.behavior = behavior;
        /// Groups the whole part by threes (`formatOptions.useGrouping`, on by default).
        grouping(grouping: bool) => control.format.grouping = grouping;
        /// The fraction digits shown at least, padded with zeros
        /// (`formatOptions.minimumFractionDigits`).
        min_fraction_digits(digits: u32) => control.format.min_fraction_digits = digits;
        /// Draws the decrement and increment buttons (`showStepper`); the arrow keys step without
        /// them.
        show_stepper(show: bool) => control.show_stepper = show;
        /// What the step buttons draw and which side steps up; minus and plus by default
        /// (RC-NUMBER-FIELD-5.4).
        stepper(stepper: Stepper) => control.stepper = stepper;
        /// How far one press of an arrow key or a step button moves the value, apart from the
        /// grid of [`Self::step`]: the value moves from where it is, and typed values settle as
        /// they would without it. The step buttons then say how far they go in a tooltip
        /// (RC-NUMBER-FIELD-5.1).
        increment(increment: impl Into<Decimal>) => control.increment = Some(increment.into());
        /// How far one press moves the value while Shift is held (RC-NUMBER-FIELD-5.2). Without
        /// one, Shift changes nothing.
        fine_increment(increment: impl Into<Decimal>) => control.fine_increment = Some(increment.into());
        /// Reads typed text that spells no decimal, such as `2in + 3mm`, where the caller works out
        /// the number or says what is wrong (RC-NUMBER-FIELD-6). The field then shows the number, as
        /// after typing it.
        expression(read: &'a dyn Fn(&str) -> Result<Decimal, String>) => control.reader =
            Some(Reader::Caller(read));
        /// The unit the number shows in and is typed in. Its symbol stands after the number, unless
        /// [`Self::end_adornment`] says something else. The value stays in [`Self::value_unit`]
        /// (RC-NUMBER-FIELD-8.1). Bounds, steps and the scale count in the unit shown.
        unit(unit: NumberUnit<'a>) => control.unit = unit;
        /// The unit the value is kept in: by default the reference unit of the table, such as
        /// millimetres for [`LENGTH_UNITS`].
        value_unit(unit: NumberUnit<'a>) = unit;
        /// Reads calculations, also with these units, such as `2in + 3mm` or `pi/2 rad`
        /// (RC-NUMBER-FIELD-9). A number without a unit is in [`Self::unit`]. With no units it
        /// reads sums, fractions and exponents alone.
        units(units: &'a [NumberUnit<'a>]) => control.reader = Some(Reader::Units(units));
        /// Reads a single `,` as the decimal sign, as `.` is, and groups no digits
        /// (RC-NUMBER-FIELD-2.9).
        decimal_comma(decimal_comma: bool) => control.decimal_comma = decimal_comma;
        /// The fraction digits shown at most. The value keeps the others until the reader edits it
        /// (RC-NUMBER-FIELD-7.3).
        max_fraction_digits(digits: u32) => control.format.max_fraction_digits = Some(digits);
        /// The significant digits shown at most, so that a small number shows as many as a large
        /// one. The whole part always shows, and the value keeps the others until the reader edits
        /// it (RC-NUMBER-FIELD-7.3).
        significant_digits(digits: u32) => control.format.significant_digits = Some(digits);
        /// The number an emptied field stands for, instead of no value (RC-NUMBER-FIELD-7.4).
        empty_as(number: impl Into<Decimal>) => control.empty = EmptyText::As(number.into());
        /// Takes the number while it is typed, for a form whose button or drawing follows each
        /// key: the value is what [`NumberFieldResponse::typed`] says, and Escape puts back the
        /// one from before (RC-NUMBER-FIELD-10).
        live(live: bool) => control.live = live;
        /// What a [`Self::live`] field's value holds while the text spells no number, such as a
        /// float that is no number, so that nothing goes on with the value from before
        /// (RC-NUMBER-FIELD-10.2). Without it the value stays and only the response says so.
        while_invalid(value: V) = Some(value);
        /// The smallest value, in the unit of the value: as [`Self::min`] for a field whose unit
        /// changes.
        min_value(value: V) = Some(value);
        /// The largest value, in the unit of the value.
        max_value(value: V) = Some(value);
        /// Literal text before the number, inside the frame (`startAdornment`).
        start_adornment(text: impl Into<String>) => control.start_adornment = Some(text.into());
        /// Literal text after the number at the frame's edge, such as a unit (`endAdornment`). The
        /// field reads it as nothing: a unit it converts and reads comes with [`Self::unit`].
        end_adornment(text: impl Into<String>) => control.end_adornment = Some(text.into());
        /// Text shown while the input is empty.
        placeholder(text: impl Into<String>) => control.placeholder = Some(text.into());
        /// Help under the control.
        description(text: impl Into<String>) => control.options.description = Some(text.into());
        /// Help for the control, inline under it unless [`Self::help_button`] puts it in a help
        /// button's tooltip (RC-FIELD-1.7).
        help(help: impl Into<String>) => control.options.help.text = Some(help.into());
        /// Shows the help from a help button after the control; off by default (RC-FIELD-1.7).
        help_button(show: bool) => control.options.help.button = show;
    }

    /// An issue of the caller's (its `validate` or an external error), shown after the field's
    /// own; an error makes the field invalid.
    pub fn issue(mut self, issue: Issue) -> Self {
        self.control.issues.push(issue);
        self
    }

    /// An error of the caller's, when there is one.
    pub fn error(self, message: Option<&str>) -> Self {
        match message {
            Some(message) => self.issue(Issue::error(message).with_validity(Validity::CustomError)),
            None => self,
        }
    }

    setters! {
        /// Requires a value: an empty field reports `valueRequired`.
        required(required: bool) => control.options.required = required;
        /// Keeps the value readable and selectable but refuses edits and steps.
        read_only(read_only: bool) => control.options.read_only = read_only;
        /// Disables the field: dimmed, unfocusable, refusing edits and steps. The draft is kept.
        enabled(enabled: bool) => control.options.enabled = enabled;
        /// The control size.
        size(size: Size) => control.options.size = size;
        /// Where the label sits.
        label_layout(layout: LabelLayout) => control.options.layout = layout;
        /// How much room the field keeps for its message.
        density(density: Density) => control.options.density = density;
        /// The field's width; 280 by default, as ui-components' `.ui-field`.
        width(width: f32) => control.options.width = crate::layout::bound(width);
    }

    /// Draws the field.
    pub fn show(mut self, ui: &mut Ui) -> NumberFieldResponse<V> {
        let (field, salt) = self.control.options.field(ui);
        let read_only = self.control.options.read_only;
        field
            .show(ui, salt, |ui, context| {
                let (out, actual) = self.edit(ui, context.id, context.control_id);
                let validation = out.validation.clone();
                let report =
                    crate::FieldReport::of(context.control_id, validation, read_only, actual);
                (out, report)
            })
            .inner
    }

    /// The conversion from the value's unit to the one shown.
    fn conversion(&self) -> Conversion<'a> {
        Conversion {
            value: self.value_unit,
            shown: self.control.unit,
        }
    }

    /// The number shown for `value`, and whether the value is one the field cannot show.
    fn shown_of(conversion: Conversion<'_>, value: &V) -> (Option<Decimal>, bool) {
        match value.to_number() {
            Ok(None) => (None, false),
            Ok(Some(number)) => {
                let shown = conversion.to_shown(number);
                (shown, shown.is_none())
            }
            Err(_) => (None, true),
        }
    }

    /// Bounds given as values, and what the type can hold, as rules of the number shown
    /// (RC-NUMBER-FIELD-7.5).
    fn set_rules(&mut self, conversion: Conversion<'_>) -> Option<Decimal> {
        let shown = |value: &Option<V>| {
            let value = value.as_ref()?;
            Self::shown_of(conversion, value).0
        };
        let (least, most) = V::limits();
        let least = least.and_then(|least| conversion.to_shown(least));
        let most = most.and_then(|most| conversion.to_shown(most));
        let min = shown(&self.min_value).max(self.control.rules.min);
        let max = [shown(&self.max_value), self.control.rules.max];
        let rules = &mut self.control.rules;
        // The minimum is where the steps count from: a type's own is one only at zero.
        rules.min = min.max(least.filter(|least| *least >= Decimal::ZERO));
        rules.max = max.into_iter().flatten().chain(most).min();
        if conversion.is_plain()
            && let Some(kept) = V::SCALE
        {
            rules.scale = Some(rules.scale.map_or(kept, |scale| scale.min(kept)));
        }
        least
    }

    /// Draws the control on the number shown, and takes what the reader made of it into the
    /// caller's value, which stays as it is, to its last digit, while they made nothing
    /// (RC-NUMBER-FIELD-7.2).
    fn edit(
        &mut self,
        ui: &mut Ui,
        id: Id,
        control_id: Id,
    ) -> (NumberFieldResponse<V>, Option<Validation>) {
        let conversion = self.conversion();
        let least = self.set_rules(conversion);
        let control = &mut self.control;
        control.format.converted = !conversion.is_plain();
        control.format.type_digits = V::SHOWN_DIGITS;
        control.format.grouping &= !control.decimal_comma;
        if control.end_adornment.is_none() && !control.unit.symbol().is_empty() {
            control.end_adornment = Some(control.unit.symbol().to_owned());
        }
        control.committed = self
            .committed
            .as_ref()
            .map(|committed| Saved(Self::shown_of(conversion, committed).0));

        let edit_id = id.with("live");
        let kept: Option<Edit<V>> = if control.live {
            memory::load(ui.ctx(), edit_id)
        } else {
            None
        };
        let was_editing = kept.is_some();
        // Another value than the field left comes from the caller, and ends the edit.
        let edit = kept.filter(|edit| is_same(&edit.left, self.value));
        let (start, unreadable) = edit.as_ref().map_or_else(
            || Self::shown_of(conversion, self.value),
            |edit| (edit.shown, false),
        );
        let link = Link {
            held: &|shown| {
                let value = V::from_number(conversion.to_value(shown)?)?;
                Self::shown_of(conversion, &value).0
            },
            least,
            unreadable,
            discard: was_editing && edit.is_none(),
        };
        let mut shown = start;
        let (mut out, actual) = control.draw(ui, &mut shown, &link, (id, control_id));

        let before = edit
            .as_ref()
            .map_or_else(|| self.value.clone(), |edit| edit.before.clone());
        let before_shown = Self::shown_of(conversion, &before);
        // The value of a number shown: the one from before the edit where it shows the same.
        let value_of = |shown: Option<Decimal>| {
            if before_shown == (shown, false) {
                return Some(before.clone());
            }
            match shown {
                Some(shown) => V::from_number(conversion.to_value(shown)?),
                None => V::empty(),
            }
        };
        let live_edit = self.control.live && out.editing;
        let next = if out.restored {
            Some(before.clone())
        } else if live_edit && out.typed.is_err() {
            self.while_invalid.clone()
        } else if shown != start || edit.is_some() {
            value_of(shown)
        } else {
            None
        };
        if let Some(next) = next
            && !is_same(&next, self.value)
        {
            *self.value = next;
            out.response.mark_changed();
        }
        let typed = if out.editing {
            out.typed
                .and_then(|typed| value_of(typed).ok_or(DecimalError::TooLong))
        } else {
            Ok(self.value.clone())
        };
        if live_edit {
            let edit = Edit {
                before,
                left: self.value.clone(),
                shown,
            };
            memory::store(ui.ctx(), edit_id, edit);
        } else if was_editing {
            ui.data_mut(|data| data.remove::<Edit<V>>(edit_id));
        }
        (Self::report(out, typed), actual)
    }

    fn report(out: Drawn, typed: Result<V, DecimalError>) -> NumberFieldResponse<V> {
        NumberFieldResponse {
            response: out.response,
            committed: out.committed,
            entered: out.entered,
            validation: out.validation,
            dirty: out.dirty,
            typed,
        }
    }
}
