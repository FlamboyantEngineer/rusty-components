//! Basic egui widgets drawn after ui-components: buttons, links, badges, checkboxes, switches,
//! radios, segmented choices, tabs, tooltips, menus and dropdowns; inputs and text fields in their labelled field; and the layouts that hold
//! them: stacks, clusters, grids, toolbar rows, status bars, split views and dock panels; and
//! charts: bar, line, donut and scatter charts, calendar heatmaps and sparklines; and display
//! pieces: markers, skeletons, labels, meta lines, bubbles, messages, expand toggles, copy
//! buttons, save statuses, inline errors, banners, empty states and sections.
//!
//! Every widget reads its colors, type, sizes and radii from the [`rusty_theme`] tokens, so call
//! [`rusty_theme::install`] once at startup. Each widget's behaviour is specified in `specs/` and
//! shown in its lab (`cargo run -p rusty-labs -- <widget>`).

mod button;
mod chart;
mod choice;
mod common;
mod content;
mod conversation;
mod dock;
mod feedback;
mod field;
pub mod glyph;
pub mod heading;
mod layout;
mod menu;
mod progress;
mod section;
mod skeleton;
mod split;
pub mod strings;
mod text;
mod text_field;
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
pub use content::{
    Label, META_SEPARATOR, Marker, MarkerVariant, MetaItem, MetaLine, format_meta_line,
};
pub use conversation::{
    Bubble, BubbleVariant, Message, MessageAlign, ReactionSide, bubble_group, message_group,
};
pub use dock::{DockPane, DockPaneUi, DockPanel, DockPosition, DockResponse, DockState};
pub use feedback::{
    Banner, CopyButton, CopyResponse, EmptyState, EmptyVariant, FeedbackAction, FeedbackResponse,
    InlineError, SavePhase, SaveStatus,
};
pub use field::{
    Density, Field, FieldContext, FieldReport, FieldResponse, FrameState, Issue, LabelLayout,
    Severity, Validation, ValidationMode, ValidationStatus, Validity, control_frame_shapes,
    paint_control_frame,
};
pub use glyph::Glyph;
pub use heading::Heading;
pub use layout::{
    BarUi, Cluster, Columns, Grid, GridUi, Space, Stack, StatusBar, ToolbarRow, toolbar_separator,
};
pub use menu::{DropdownMenu, Menu, MenuItem, Menubar, MenubarUi, Select, context_menu};
pub use progress::{ProgressBar, Spinner};
pub use rusty_theme::{self as theme, Flavor, Size, Theme};
pub use section::{ExpandToggle, Section, SectionHeader, SectionResponse};
pub use skeleton::{Skeleton, SkeletonShape, SkeletonText};
pub use split::{
    Orientation, Pane, Ratio, ResizeHandle, SplitResponse, SplitState, SplitView, Unit, fixed_split,
};
pub use text::{Badge, BadgeVariant, Link, Separator, Shortcut, Underline};
pub use text_field::{Input, TextField, TextFieldResponse, TextFieldType};
pub use tooltip::{TooltipExt, TooltipVariant, tooltip, tooltip_with};
