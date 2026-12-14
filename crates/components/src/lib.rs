//! Basic egui widgets drawn after ui-components: buttons, links, badges, checkboxes, switches,
//! radios, segmented choices, tabs, tooltips, menus and dropdowns.
//!
//! Every widget reads its colors, type, sizes and radii from the [`rusty_theme`] tokens, so call
//! [`rusty_theme::install`] once at startup. Each widget's behaviour is specified in `specs/` and
//! shown in its lab (`cargo run -p rusty-labs -- <widget>`).

mod button;
mod choice;
mod common;
pub mod glyph;
mod menu;
mod progress;
mod text;
mod tooltip;

pub use button::{Button, ButtonGroup, ToggleButton, Variant};
pub use choice::{Checkbox, Radio, SegmentedChoice, Switch, Tabs};
pub use common::{Tone, focus_visible};
pub use glyph::Glyph;
pub use menu::{DropdownMenu, Menu, MenuItem, Menubar, MenubarUi, Select, context_menu};
pub use progress::{ProgressBar, Spinner};
pub use rusty_theme::{self as theme, Flavor, Size, Theme};
pub use text::{Badge, BadgeVariant, Link, Separator, Shortcut, Underline};
pub use tooltip::{TooltipExt, TooltipVariant, tooltip, tooltip_with};
