//! Settings: a tree of sections, which may nest, under a search box beside the current
//! section's page of label and control rows, alone or in a dialog (`specs/SETTINGS-DIALOG.md`,
//! after ui-components' `SettingsView` and `SettingsDialog`).

mod dialog;
mod model;
mod view;

pub use dialog::{
    SettingsApplyMode, SettingsDialog, SettingsDialogResponse, SettingsDialogState, SettingsError,
};
pub use model::{
    SettingsItem, SettingsResultGroup, SettingsSearch, SettingsSection, search_settings,
};
pub use view::{
    SETTINGS_WIDE, SettingsPage, SettingsPane, SettingsView, SettingsViewResponse,
    SettingsViewState,
};
