//! Basic egui widgets drawn after ui-components: buttons, links, badges, checkboxes, switches,
//! radios, segmented choices, tabs, tooltips, menus and dropdowns; and the layouts that hold
//! them: stacks, clusters, grids, toolbar rows, status bars, split views and dock panels; and
//! charts: bar, line, donut and scatter charts, calendar heatmaps and sparklines; and overlays:
//! disclosures and accordions, popovers, hover cards, dialogs and confirmations, an unsaved
//! changes guard, drawers, toasts, a live-region announcer, loading overlays and tours.
//!
//! Every widget reads its colors, type, sizes and radii from the [`rusty_theme`] tokens, so call
//! [`rusty_theme::install`] once at startup. Each widget's behaviour is specified in `specs/` and
//! shown in its lab (`cargo run -p rusty-labs -- <widget>`).

mod button;
mod chart;
mod choice;
mod common;
mod dock;
pub mod glyph;
mod layout;
mod menu;
mod overlay;
mod progress;
mod split;
mod text;
mod tooltip;

pub use button::{Button, ButtonGroup, ToggleButton, Variant};
pub use chart::{
    AxisScale, BarChart, BarLayout, BarOrientation, BarSeries, CalendarHeatmap, ChartCursor,
    ChartEvent, ChartResponse, Date, DonutChart, DonutSegment, EventChart, LineChart, LineSeries,
    LineVariant, LinkedChannel, LinkedLayout, LinkedLineChart, LinkedResponse, Reference,
    ScatterChart, ScatterPoint, ScatterSeries, Sparkline, SparklineMarker, SparklineVariant,
    ValueRef, ViewResponse, XValue, series_color,
};
pub use choice::{Checkbox, Radio, SegmentedChoice, Switch, Tabs};
pub use common::{Tone, focus_visible};
pub use dock::{DockPane, DockPaneUi, DockPanel, DockPosition, DockResponse, DockState};
pub use glyph::Glyph;
pub use layout::{
    BarUi, Cluster, Columns, Grid, GridUi, Space, Stack, StatusBar, ToolbarRow, toolbar_separator,
};
pub use menu::{DropdownMenu, Menu, MenuItem, Menubar, MenubarUi, Select, context_menu};
pub use overlay::{
    Close, CloseReason, Edge, InitialFocus, Placement, PlacementAlign, Side,
    announcer::{Announcer, Politeness},
    dialog::{
        BodyLayout, ConfirmDialog, ConfirmOutcome, Dialog, DialogAction, DialogActionKind,
        DialogControl, DialogFocus, DialogResponse, DialogSize,
    },
    disclosure::{Accordion, AccordionUi, Disclosure, DisclosureResponse, IndicatorPosition},
    drawer::{Drawer, DrawerResponse, DrawerSize},
    hover_card::{HOVER_CARD_CLOSE_DELAY, HOVER_CARD_DELAY, HoverCard, HoverCardResponse},
    loading::{LoadingCard, LoadingPresentation, LoadingRegion, loading_overlay},
    popover::{POPOVER_ARROW_OFFSET, POPOVER_OFFSET, Popover, PopoverResponse},
    toast::{
        ToastContent, ToastKey, ToastList, ToastOptions, ToastQueue, ToastRegion,
        ToastRegionResponse,
    },
    tour::{Tour, TourResponse, TourStep, TourTarget},
    unsaved::{LeaveCheck, LeaveDecision, UnsavedChangesGuard, UnsavedEditor},
};
pub use progress::{ProgressBar, Spinner};
pub use rusty_theme::{self as theme, Flavor, Size, Theme};
pub use split::{
    Orientation, Pane, Ratio, ResizeHandle, SplitResponse, SplitState, SplitView, Unit, fixed_split,
};
pub use text::{Badge, BadgeVariant, Link, Separator, Shortcut, Underline};
pub use tooltip::{TooltipExt, TooltipVariant, tooltip, tooltip_with};
