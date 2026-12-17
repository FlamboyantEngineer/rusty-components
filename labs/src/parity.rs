//! The pixel parity cases (`tools/pixel-parity/`): each draws one layout of components exactly
//! as `tools/pixel-parity/ui/cases.tsx` draws it with ui-components, so the two can be compared
//! pixel for pixel. `?parity=<case>` on the web labs (or `--parity <case>` natively) shows a case
//! alone on the canvas color, 16 pixels from the top left, with no lab bar (RC-LABS-1.5).

use egui::Ui;
use rusty_components::{
    Avatar, Badge, BadgeVariant, Banner, Breadcrumb, Button, ButtonGroup, Card, Checkbox, Choice,
    ChoiceGroup, Cluster, Crumb, EmptyState, Glyph, InlineError, Link, NumberField, Pagination,
    PickerOption, ProgressBar, SearchField, SegmentedChoice, SelectField, Separator, Shortcut,
    Size, Space, Stack, Switch, Tabs, TextField, Tone, Underline, Variant,
};

/// Every case the tool compares, in `tools/pixel-parity/cases.json` order.
pub const CASES: &[&str] = &[
    "button-variants",
    "button-sizes",
    "button-icons",
    "button-disabled",
    "button-group",
    "badge-tones",
    "badge-solid",
    "badge-counts",
    "checkbox-states",
    "radio-column",
    "switch-sizes",
    "segmented-sizes",
    "tabs",
    "progress",
    "avatar-sizes",
    "text-field",
    "text-field-invalid",
    "select-field",
    "search-field",
    "number-field",
    "banner-tones",
    "card",
    "inline-error",
    "shortcut",
    "separator",
    "empty-state",
    "breadcrumb",
    "pagination",
    "link",
    "form-stack",
];

/// The case named `id`, if there is one.
pub fn find(id: &str) -> Option<&'static str> {
    CASES.iter().copied().find(|case| *case == id)
}

/// Draws the case `id`.
pub fn show(ui: &mut Ui, id: &str) {
    match id {
        "button-variants" | "button-sizes" | "button-icons" | "button-disabled"
        | "button-group" => buttons(ui, id),
        "badge-tones" | "badge-solid" | "badge-counts" => badges(ui, id),
        "checkbox-states" | "radio-column" | "switch-sizes" | "segmented-sizes" | "tabs"
        | "progress" => choices(ui, id),
        "text-field" | "text-field-invalid" | "select-field" | "search-field" | "number-field"
        | "form-stack" => fields(ui, id),
        _ => display(ui, id),
    }
}

/// A column `width` pixels wide, as the ui-components case's `<div style={{ width }}>`.
fn width(ui: &mut Ui, width: f32, content: impl FnOnce(&mut Ui)) {
    let _ = ui.allocate_ui_with_layout(
        egui::vec2(width, 0.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(width);
            content(ui);
        },
    );
}

fn cluster(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let _ = Cluster::new().space(Space::Md).show(ui, content);
}

fn stack(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let _ = Stack::new().space(Space::Md).show(ui, content);
}

fn buttons(ui: &mut Ui, id: &str) {
    match id {
        "button-variants" => cluster(ui, |ui| {
            for variant in [
                Variant::Primary,
                Variant::Secondary,
                Variant::Outline,
                Variant::Tertiary,
                Variant::Destructive,
                Variant::Ghost,
                Variant::Accent,
                Variant::Chip,
                Variant::Link,
            ] {
                let _ = ui.add(Button::new(variant.name()).variant(variant));
            }
        }),
        "button-sizes" => stack(ui, |ui| {
            for variant in [Variant::Secondary, Variant::Primary] {
                cluster(ui, |ui| {
                    for size in Size::ALL {
                        let _ = ui.add(
                            Button::new(format!("Size {}", size.name()))
                                .variant(variant)
                                .size(size)
                                .start_glyph(Glyph::Plus),
                        );
                    }
                });
            }
        }),
        "button-icons" => cluster(ui, |ui| {
            for size in Size::ALL {
                let _ = ui.add(Button::icon(Glyph::AdjustmentsHorizontal, "Settings").size(size));
            }
            for size in Size::ALL {
                let _ = ui.add(
                    Button::icon(Glyph::EllipsisHorizontal, "More actions")
                        .variant(Variant::Ghost)
                        .size(size),
                );
            }
        }),
        "button-disabled" => cluster(ui, |ui| {
            let _ = ui.add(Button::new("Disabled").enabled(false));
            let _ = ui.add(
                Button::new("Disabled primary")
                    .variant(Variant::Primary)
                    .enabled(false),
            );
            let _ = ui.add(Button::new("Next").end_glyph(Glyph::ArrowRight));
            let _ = ui.add(
                Button::new("Delete")
                    .start_glyph(Glyph::Trash)
                    .variant(Variant::Destructive),
            );
        }),
        _ => {
            let _ = ButtonGroup::new()
                .attached(true)
                .button(Button::new("Day"))
                .button(Button::new("Week"))
                .button(Button::new("Month"))
                .show(ui);
        }
    }
}

fn badges(ui: &mut Ui, id: &str) {
    match id {
        "badge-tones" | "badge-solid" => {
            let variant = if id == "badge-solid" {
                BadgeVariant::Solid
            } else {
                BadgeVariant::Subtle
            };
            cluster(ui, |ui| {
                for tone in Tone::ALL {
                    let _ = ui.add(Badge::new(tone.name()).tone(tone).variant(variant));
                }
            });
        }
        _ => cluster(ui, |ui| {
            for size in [Size::Sm, Size::Md, Size::Lg] {
                let _ = ui.add(Badge::count(3).size(size));
            }
            let _ = ui.add(
                Badge::count(12)
                    .variant(BadgeVariant::Solid)
                    .tone(Tone::Danger),
            );
            let _ = ui.add(Badge::count(240).max(99));
        }),
    }
}

fn choices(ui: &mut Ui, id: &str) {
    match id {
        "checkbox-states" => cluster(ui, |ui| {
            let _ = ui.add(Checkbox::new(&mut false, "Unchecked"));
            let _ = ui.add(Checkbox::new(&mut true, "Checked"));
            let _ = ui.add(Checkbox::new(&mut false, "Mixed").indeterminate(true));
            let _ = ui.add(Checkbox::new(&mut false, "Invalid").invalid(true));
            ui.add_enabled(false, Checkbox::new(&mut false, "Disabled"));
        }),
        "radio-column" => {
            let _ = ChoiceGroup::new("Notify", &mut Some(1))
                .choices([
                    Choice::new(0, "Every change"),
                    Choice::new(1, "Daily digest"),
                    Choice::new(2, "Never"),
                ])
                .show(ui);
        }
        "switch-sizes" => cluster(ui, |ui| {
            for (size, mut on) in Size::ALL.into_iter().zip([true, false, true, false]) {
                let _ = ui.add(Switch::new(&mut on, format!("Size {}", size.name())).size(size));
            }
        }),
        "segmented-sizes" => stack(ui, |ui| {
            for size in Size::ALL {
                let _ = ui.add(
                    SegmentedChoice::new(&mut 0, [(0, "List"), (1, "Board"), (2, "Calendar")])
                        .size(size),
                );
            }
        }),
        "tabs" => {
            let _ = ui.add(Tabs::new(
                &mut 0,
                [
                    (0, "Overview"),
                    (1, "Activity"),
                    (2, "Settings"),
                    (3, "Members"),
                ],
            ));
        }
        _ => width(ui, 320.0, |ui| {
            stack(ui, |ui| {
                ui.add(ProgressBar::new(0.4).label("Uploading"));
                ui.add(ProgressBar::new(1.0).label("Complete"));
            });
        }),
    }
}

fn fields(ui: &mut Ui, id: &str) {
    match id {
        "text-field" => {
            let _ = TextField::new("Name", &mut String::new())
                .placeholder("Your name")
                .description("Shown on your profile.")
                .width(280.0)
                .show(ui);
        }
        "text-field-invalid" => {
            let _ = TextField::new("Email", &mut "ada@".to_owned())
                .error(Some("Enter a full email address."))
                .width(280.0)
                .show(ui);
        }
        "select-field" => {
            let _ = SelectField::single("Fruit", &mut Some("apple".to_owned()))
                .options([
                    PickerOption::new("apple", "Apple"),
                    PickerOption::new("pear", "Pear"),
                ])
                .width(280.0)
                .show(ui);
        }
        "search-field" => {
            let _ = SearchField::new("Search files", &mut String::new())
                .placeholder("Search files")
                .show(ui);
        }
        "number-field" => {
            let _ = NumberField::new("Quantity", &mut Some(12.into()))
                .width(280.0)
                .show(ui);
        }
        _ => stack(ui, |ui| {
            let _ = TextField::new("First name", &mut "Ada".to_owned())
                .width(280.0)
                .show(ui);
            let _ = TextField::new("Last name", &mut "Lovelace".to_owned())
                .width(280.0)
                .show(ui);
            cluster(ui, |ui| {
                let _ = ui.add(Button::new("Cancel"));
                let _ = ui.add(Button::new("Save").variant(Variant::Primary));
            });
        }),
    }
}

fn display(ui: &mut Ui, id: &str) {
    match id {
        "avatar-sizes" => cluster(ui, |ui| {
            for size in Size::ALL {
                ui.add(Avatar::new("Ada Lovelace").size(size));
            }
        }),
        "banner-tones" => stack(ui, |ui| {
            for tone in [Tone::Info, Tone::Success, Tone::Warning, Tone::Danger] {
                let _ = Banner::new(tone.name())
                    .tone(tone)
                    .title("Sync resumed")
                    .description("Changes made offline are being uploaded.")
                    .show(ui);
            }
        }),
        "card" => width(ui, 320.0, |ui| {
            let _ = Card::new("card")
                .title("Orchard plan")
                .description("Updated today")
                .show(ui, |ui| {
                    ui.label("Plant the pear trees along the south wall.")
                });
        }),
        "inline-error" => stack(ui, |ui| {
            let _ = InlineError::new("The name is already taken.").show(ui);
            let _ = InlineError::new("Names over 40 characters are cut in lists.")
                .tone(Tone::Warning)
                .show(ui);
            let _ = InlineError::new("The name is available.")
                .tone(Tone::Success)
                .show(ui);
        }),
        "shortcut" => cluster(ui, |ui| {
            ui.add(Shortcut::new(["Ctrl", "K"]));
            ui.add(Shortcut::new(["Ctrl", "Shift", "P"]));
            ui.add(Shortcut::new(["Esc"]));
        }),
        "separator" => width(ui, 320.0, |ui| {
            stack(ui, |ui| {
                ui.label("Above");
                ui.add(Separator::horizontal());
                ui.label("Below");
            });
        }),
        "empty-state" => width(ui, 400.0, |ui| {
            let _ = EmptyState::new("No files yet")
                .description("Upload a file to see it here.")
                .glyph(Glyph::Document)
                .show(ui, |ui| {
                    let _ = ui.add(Button::new("Upload").variant(Variant::Primary));
                });
        }),
        "breadcrumb" => {
            let _ = Breadcrumb::new(vec![
                Crumb::new("Home").id("home"),
                Crumb::new("Projects").id("projects"),
                Crumb::new("Orchard plan").id("plan"),
            ])
            .show(ui);
        }
        "pagination" => {
            let _ = Pagination::new(&mut 3, 20).show(ui);
        }
        _ => cluster(ui, |ui| {
            let _ = ui.add(Link::new("Underlined on hover").underline(Underline::Hover));
            let _ = ui.add(Link::new("Always underlined").underline(Underline::Always));
            let _ = ui.add(Link::new("Secondary").secondary(true));
            let _ = ui.add(Link::new("Standalone").standalone(true));
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-LABS-1.5: every case the tool lists is drawn here, in the same order.
    #[test]
    fn lists_the_tool_cases() {
        let listed: Vec<&str> = include_str!("../../tools/pixel-parity/cases.json")
            .split("\"id\": \"")
            .skip(1)
            .filter_map(|rest| rest.split('"').next())
            .collect();
        assert_eq!(listed, CASES);
    }
}
