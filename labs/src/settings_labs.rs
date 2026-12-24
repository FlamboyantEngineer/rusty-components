//! The settings dialog lab: the dialog applying at once and on Save, and the view's states,
//! narrow and wide, over neutral sample settings.

use egui::{Frame, Response, Stroke, Ui, vec2};
use rusty_components::{
    Button, Glyph, SegmentedChoice, Select, SettingsApplyMode, SettingsDialog, SettingsDialogState,
    SettingsError, SettingsItem, SettingsPage, SettingsPane, SettingsSection, SettingsView,
    SettingsViewState, Size, Switch, Theme,
};

use crate::section::{caption, cycled, section};

/// The sample's values, which the controls edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SampleValues {
    theme: String,
    density: String,
    reduce_motion: bool,
    email_digest: bool,
    mentions: bool,
    share_usage: bool,
    wrap_lines: bool,
    tab_size: String,
    auto_format: String,
    review_reminders: bool,
}

impl Default for SampleValues {
    fn default() -> Self {
        Self {
            theme: "system".to_owned(),
            density: "default".to_owned(),
            reduce_motion: false,
            email_digest: true,
            mentions: true,
            share_usage: false,
            wrap_lines: true,
            tab_size: "2".to_owned(),
            auto_format: "off".to_owned(),
            review_reminders: false,
        }
    }
}

impl SampleValues {
    fn describe(&self) -> String {
        format!(
            "theme={} density={} reduceMotion={} emailDigest={} mentions={} shareUsage={} \
             wrapLines={} tabSize={} autoFormat={} reviewReminders={}",
            self.theme,
            self.density,
            self.reduce_motion,
            self.email_digest,
            self.mentions,
            self.share_usage,
            self.wrap_lines,
            self.tab_size,
            self.auto_format,
            self.review_reminders,
        )
    }
}

/// The view states of the matrix: a page, a nested section, a custom page, results and none.
const STATES: [(&str, Option<&str>, &str); 5] = [
    ("page", Some("appearance"), ""),
    ("nested", Some("editor"), ""),
    ("custom", Some("privacy"), ""),
    ("results", None, "motion"),
    ("no-results", None, "quince"),
];

/// What the lab keeps between frames.
#[derive(Debug)]
pub struct SettingsState {
    sections: Vec<SettingsSection>,
    immediate: SettingsDialogState<SampleValues>,
    immediate_values: SampleValues,
    save: SettingsDialogState<SampleValues>,
    save_values: SampleValues,
    saves: usize,
    views: Vec<(SettingsViewState, SampleValues)>,
}

impl Default for SettingsState {
    fn default() -> Self {
        let sections = sample_sections();
        let views = STATES
            .iter()
            .flat_map(|(_, current, query)| {
                [0, 1].map(|_| {
                    let mut state = SettingsViewState::default();
                    // A current section as the host sets it: a narrow view still starts on the
                    // tree, as ui-components' `defaultCurrentKey` does.
                    if let Some(current) = current {
                        state.open(&sections, current);
                        state.pane = SettingsPane::Nav;
                    }
                    (*query).clone_into(&mut state.query);
                    (state, SampleValues::default())
                })
            })
            .collect();
        Self {
            sections,
            immediate: SettingsDialogState::default(),
            immediate_values: SampleValues::default(),
            save: SettingsDialogState::default(),
            save_values: SampleValues::default(),
            saves: 0,
            views,
        }
    }
}

/// The neutral sample: sections, groups, a nested branch and a custom page.
fn sample_sections() -> Vec<SettingsSection> {
    vec![
        SettingsSection::new("account", "Account")
            .icon(Glyph::Users)
            .description("Your profile and sign-in.")
            .settings(vec![
                SettingsItem::new("profile", "Profile").description("Name, photo and email."),
                SettingsItem::new("sign-ins", "Sign-ins").keywords(["password", "devices"]),
            ]),
        SettingsSection::new("usage", "Usage")
            .icon(Glyph::Clock)
            .settings(vec![
                SettingsItem::new("shareUsage", "Share usage data")
                    .description("Helps improve the product. No content is shared.")
                    .keywords(["telemetry", "analytics"]),
            ]),
        SettingsSection::new("appearance", "Appearance")
            .icon(Glyph::ComputerDesktop)
            .category("Workspace")
            .settings(vec![
                SettingsItem::new("theme", "Theme").keywords(["dark", "light"]),
                SettingsItem::new("density", "Density"),
                SettingsItem::new("reduceMotion", "Reduce motion")
                    .description("Turns off animations and transitions.")
                    .keywords(["animation", "accessibility"])
                    .group("Accessibility"),
            ]),
        SettingsSection::new("notifications", "Notifications")
            .icon(Glyph::Bell)
            .category("Workspace")
            .settings(vec![
                SettingsItem::new("emailDigest", "Daily email digest").keywords(["mail"]),
                SettingsItem::new("mentions", "Notify me of mentions"),
            ]),
        SettingsSection::new("privacy", "Privacy")
            .icon(Glyph::LockClosed)
            .category("Workspace")
            .custom_page(true)
            .settings(vec![
                SettingsItem::new("export", "Export your data").keywords(["download", "archive"]),
            ]),
        SettingsSection::new("tools", "Tools")
            .icon(Glyph::Wrench)
            .category("Advanced")
            .children(vec![
                SettingsSection::new("editor", "Editor")
                    .icon(Glyph::CodeBracket)
                    .settings(vec![
                        SettingsItem::new("wrapLines", "Wrap long lines"),
                        SettingsItem::new("tabSize", "Tab size").keywords(["indent", "spaces"]),
                        SettingsItem::new("autoFormat", "Format on save")
                            .description("Formats each file before it is written.")
                            .group("Saving"),
                    ]),
                SettingsSection::new("reviews", "Reviews").settings(vec![
                    SettingsItem::new("reviewReminders", "Remind me of open reviews")
                        .description("A reminder each morning while reviews wait for you."),
                ]),
            ]),
    ]
}

/// Options as (value, label): the value is the label in lower case.
fn options(labels: &[&str]) -> Vec<(String, String)> {
    labels
        .iter()
        .map(|label| (label.to_lowercase(), (*label).to_owned()))
        .collect()
}

/// The sample's control for `setting`.
fn control(ui: &mut Ui, setting: &SettingsItem, values: &mut SampleValues) -> Response {
    let toggle = |ui: &mut Ui, on: &mut bool| ui.add(Switch::new(on, ""));
    match setting.id.as_str() {
        "shareUsage" => toggle(ui, &mut values.share_usage),
        "reduceMotion" => toggle(ui, &mut values.reduce_motion),
        "emailDigest" => toggle(ui, &mut values.email_digest),
        "mentions" => toggle(ui, &mut values.mentions),
        "wrapLines" => toggle(ui, &mut values.wrap_lines),
        "reviewReminders" => toggle(ui, &mut values.review_reminders),
        "theme" => ui.add(
            SegmentedChoice::new(&mut values.theme, options(&["Light", "Dark", "System"]))
                .label(setting.label.as_str())
                .equal(false),
        ),
        "tabSize" => ui.add(
            SegmentedChoice::new(&mut values.tab_size, options(&["2", "4", "8"]))
                .label(setting.label.as_str()),
        ),
        "density" => ui.add(
            Select::new(
                &mut values.density,
                options(&["Compact", "Default", "Comfortable"]),
            )
            .label(setting.label.as_str()),
        ),
        "autoFormat" => ui.add(
            Select::new(
                &mut values.auto_format,
                options(&["Off", "Changed lines", "Whole file"]),
            )
            .label(setting.label.as_str()),
        ),
        "profile" => ui.add(Button::new("Edit profile").size(Size::Sm)),
        "sign-ins" => ui.add(Button::new("Manage").size(Size::Sm)),
        "export" => ui.add(Button::new("Export").size(Size::Sm)),
        _ => ui.label(""),
    }
}

/// The Privacy page: a paragraph, then its setting as a standard row.
fn page(page: &mut SettingsPage<'_, '_, SampleValues>) {
    let ui = page.ui();
    let theme = Theme::of(ui);
    ui.label(
        egui::RichText::new(
            "Data you share stays in your workspace. Export or delete it at any time.",
        )
        .color(theme.text()),
    );
    page.setting("export");
}

/// The lab.
pub fn settings_dialog(ui: &mut Ui, state: &mut SettingsState) {
    section(
        ui,
        "Dialog",
        "Changes apply at once; the close button and Escape close the dialog.",
        |ui| {
            if ui.add(Button::new("Open settings")).clicked() {
                state.immediate.open = true;
            }
            let _ = SettingsDialog::new("settings-immediate", &state.sections).show_with_pages(
                ui.ctx(),
                &mut state.immediate,
                &mut state.immediate_values,
                control,
                page,
            );
            caption(ui, &state.immediate_values.describe());
        },
    );
    section(
        ui,
        "Save mode",
        "Controls edit a draft. Save hands it to the host, which refuses mentions without the \
         email digest; closing with changes asks first.",
        |ui| {
            if ui.add(Button::new("Open settings (save mode)")).clicked() {
                state.save.open = true;
            }
            let response = SettingsDialog::new("settings-save", &state.sections)
                .apply_mode(SettingsApplyMode::Save)
                .validate(|draft: &mut SampleValues| {
                    if draft.mentions && !draft.email_digest {
                        Err(SettingsError::new(
                            "notifications",
                            "Mentions are sent in the email digest. Turn the digest on first.",
                        ))
                    } else {
                        Ok(())
                    }
                })
                .show_with_pages(
                    ui.ctx(),
                    &mut state.save,
                    &mut state.save_values,
                    control,
                    page,
                );
            if response.saved {
                state.saves += 1;
            }
            caption(ui, &state.save_values.describe());
            caption(ui, &format!("Saves: {}", state.saves));
        },
    );
    section(
        ui,
        "View states",
        "A page, a nested section, a custom page, search results and a query with no match, \
         narrow and wide.",
        |ui| {
            let theme = Theme::of(ui);
            for (index, (view, values)) in state.views.iter_mut().enumerate() {
                let (name, _, _) = *cycled(&STATES, index / 2);
                let (width_name, width) = if index % 2 == 0 {
                    ("narrow", 340.0)
                } else {
                    ("wide", 720.0)
                };
                caption(ui, &format!("{name}, {width_name}"));
                Frame::new()
                    .stroke(Stroke::new(1.0, theme.border()))
                    .show(ui, |ui| {
                        ui.set_max_width(width);
                        let _ = ui.allocate_ui(vec2(width, 420.0), |ui| {
                            let _ = SettingsView::new(("settings-view", index), &state.sections)
                                .label(format!("Settings, {name}, {width_name}"))
                                .height(420.0)
                                .show_with_pages(ui, view, values, control, page);
                        });
                    });
                ui.add_space(12.0);
            }
        },
    );
}
