//! Every lab: what it shows and the state its samples keep between frames.

use egui::{RichText, Ui};
use rusty_components::{
    Badge, BadgeVariant, Button, ButtonGroup, Checkbox, DropPosition, DropdownMenu, Glyph, Link,
    Menu, MenuItem, Menubar, ProgressBar, Radio, SegmentedChoice, Select, Separator, Shortcut,
    Size, Spinner, Switch, Tabs, Theme, ToggleButton, Tone, TooltipExt as _, TooltipVariant,
    Underline, Variant, context_menu, theme::Weight, tooltip_with,
};

use crate::arrange_labs::{self, ArrangeState};
use crate::asset_lab;
use crate::attribution_lab::{self, AttributionState};
use crate::canvas_labs::{self, CanvasState};
use crate::card_labs::{self, CardState};
use crate::character_labs::{self, CharacterState};
use crate::chart_labs::{self, ChartState};
use crate::code_editor_labs;
use crate::code_labs::{self, CodeState};
use crate::collection_labs::{self, CollectionState};
use crate::conversation_labs::{self, ConversationState};
use crate::data_view_labs;
use crate::display_labs::{self, DisplayState};
use crate::editing_labs::{self, EditingState};
use crate::emoji_labs::{self, EmojiState};
use crate::expression_labs;
use crate::field_labs::{self, FieldState};
use crate::file_labs::{self, FileState};
use crate::form_labs::{self, FormState};
use crate::layout_labs::{self, LayoutState};
use crate::list_labs::{self, ListState};
use crate::navigation_labs::{self, NavigationState};
use crate::number_field_lab::{self, NumberFieldState};
use crate::overlay_labs::{self, OverlayState};
use crate::pdf_labs::{self, PdfState};
use crate::people_labs::{self, PeopleState};
use crate::picker_labs::{self, PickerState};
use crate::rich_text_labs::{self, RichTextState};
use crate::scroll_labs::{self, ScrollState};
use crate::section::{caption, row, section};
use crate::settings_labs;
use crate::simple_field_labs::{self, SimpleFieldState};
use crate::text_labs::{self, TextState};

/// One lab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lab {
    /// Buttons, icon buttons, toggles and groups.
    #[default]
    Button,
    /// Links.
    Link,
    /// Badges.
    Badge,
    /// Checkboxes and radios.
    Checkbox,
    /// Switches.
    Switch,
    /// Segmented choices.
    SegmentedChoice,
    /// Tabs.
    Tabs,
    /// Every transition and loop, with a reduced-motion switch.
    Motion,
    /// Tooltips.
    Tooltip,
    /// Menu rows, drawn in place.
    Menu,
    /// Dropdown menus.
    DropdownMenu,
    /// Context menus.
    ContextMenu,
    /// Menubars.
    Menubar,
    /// Select dropdowns.
    Select,
    /// Plain text inputs.
    Input,
    /// Text fields.
    TextField,
    /// Plain multiline inputs.
    Textarea,
    /// Inputs with addons.
    InputGroup,
    /// Text edited in place.
    InlineTextField,
    /// Search boxes.
    SearchField,
    /// Comboboxes.
    Combobox,
    /// Combobox fields.
    ComboboxField,
    /// Select fields.
    SelectField,
    /// Tree select fields.
    SelectTreeField,
    /// Date time fields.
    DateTimeField,
    /// Sets of dates.
    MultiDateField,
    /// Dates from relative presets.
    RelativeDateField,
    /// Months and years.
    PeriodField,
    /// IANA time zones.
    TimeZoneField,
    /// Colors picked or typed.
    ColorField,
    /// A leaf of a hierarchy chosen level by level.
    CascaderField,
    /// People and groups found by searching.
    PeoplePicker,
    /// Files chosen or dropped, checked and listed with their uploads.
    FileUpload,
    /// A field holding a list of stored files.
    FileField,
    /// A signature drawn, typed or given as an image.
    SignaturePad,
    /// Pictures browsed and searched as thumbnails, one inserted.
    AssetPicker,
    /// Rows of bars and milestones over time.
    Timeline,
    /// Events on a month, week or day grid or in an agenda.
    CalendarView,
    /// Cards in columns and lanes, moved by drag and keys.
    Board,
    /// Tiles on a grid of columns and rows.
    DashboardGrid,
    /// Two sets of items against each other, with coverage counts.
    RelationMatrix,
    /// Records in sortable, searchable, selectable columns.
    Table,
    /// A table's rows grouped, pinned and revealed by key.
    TableRows,
    /// Records summarized by row and column fields, with totals.
    PivotTable,
    /// Highlight marks over anchored content with comment cards stacked in a margin.
    AnnotationLayer,
    /// Nodes joined by edges on a pannable, zoomable surface, editable, with an outline view.
    DiagramCanvas,
    /// States and transitions laid out in layers on a diagram canvas, with initial, final and current states.
    StateMachineView,
    /// True, false or unset values.
    BooleanField,
    /// Radio and checkbox groups.
    ChoiceGroup,
    /// Ratings with glyphs.
    RatingField,
    /// Codes with one cell per character.
    PinInput,
    /// Text fields with a token mask.
    MaskedTextField,
    /// Color swatches, swatch pickers and swatch buttons.
    ColorSwatch,
    /// A table size picked from a grid.
    GridSizePicker,
    /// A value read in place that turns into its editor.
    InlineEdit,
    /// Focusable, removable, selectable tags.
    TagGroup,
    /// A field for a list of free-text values.
    TagsInput,
    /// A find row with stepping and replacing.
    FindBar,
    /// A search pane with results as snippets.
    SearchPane,
    /// Fields validated together on submit.
    Form,
    /// A summary of validation problems.
    ProblemList,
    /// A nested form layout and its designer.
    FormLayout,
    /// The property panel: sections, groups, cards, rows and a filter.
    PropertyPanel,
    /// Settings: a searchable tree of sections beside pages of label and control rows.
    SettingsDialog,
    /// The four-side property strip.
    FourSidePropertyStrip,
    /// The wizard.
    Wizard,
    /// The questionnaire.
    Questionnaire,
    /// The filter bar.
    FilterBar,
    /// The condition builder.
    ConditionBuilder,
    /// The floating toolbar.
    FloatingToolbar,
    /// The command palette.
    CommandPalette,
    /// Code blocks.
    CodeBlock,
    /// The code editor.
    CodeEditor,
    /// The completion list.
    CompletionList,
    /// The expression field.
    ExpressionField,
    /// LaTeX typeset as math, and the math field.
    MathPreview,
    /// Attachments, their lists and composed attachments.
    Attachment,
    /// Hotspot buttons over a zoomable image.
    ImageHotspots,
    /// A lightbox over a set of pictures and files.
    MediaViewer,
    /// A PDF reader.
    PdfViewer,
    /// Two texts compared line by line.
    TextDiff,
    /// Two hierarchies aligned row by row.
    TreeCompare,
    /// A three-way merge of two texts.
    MergeView,
    /// Two rich documents compared block by block.
    RedlineCompare,
    /// Markdown drawn as prose.
    Markdown,
    /// A field for formatted text.
    RichTextEditor,
    /// A comment box with submit, cancel and mentions.
    CommentComposer,
    /// A comment thread with replies, resolve, reactions and activity.
    CommentThread,
    /// A chat transcript with messages, grouping and conversation parts.
    ChatTranscript,
    /// A message scroller with anchor and follow modes and jump buttons.
    MessageScroller,
    /// A message composer with controls, editing, recall and a pending state.
    MessageComposer,
    /// Chat activity.
    ChatActivity,
    /// Chat tool call.
    ChatToolCall,
    /// Chat parts.
    ChatParts,
    /// Chat question.
    ChatQuestion,
    /// Chat message actions.
    ChatMessageActions,
    /// Chat model picker.
    ChatModelPicker,
    /// Chat stream.
    ChatStream,
    /// Chat controller.
    ChatController,
    /// Chat reply scroll.
    ChatReplyScroll,
    /// The chat.
    Chat,
    /// The chat list.
    ChatList,
    /// Number fields.
    NumberField,
    /// Spinners and progress bars.
    Progress,
    /// Keyboard shortcuts.
    Shortcut,
    /// Separators.
    Separator,
    /// Stacks, clusters and grids.
    Layout,
    /// Toolbar rows and status bars.
    ToolbarRow,
    /// Resizable and fixed split views.
    SplitView,
    /// Tabs in split views, dragged between them.
    SplitTabs,
    /// Dock panels.
    DockPanel,
    /// Bar, line, donut and scatter charts.
    Chart,
    /// Calendar heatmaps.
    CalendarHeatmap,
    /// Sparklines.
    Sparkline,
    /// Event charts on a numeric viewport.
    EventChart,
    /// Linked line charts with cursors.
    LinkedLineChart,
    /// Location trails.
    Breadcrumb,
    /// Rows that keep what fits.
    OverflowList,
    /// Site navigation.
    NavigationMenu,
    /// Rows of actions.
    ActionRow,
    /// Zoom controls.
    ZoomControl,
    /// Drag handles.
    DragHandle,
    /// Agent steps.
    Trace,
    /// Reaction chips.
    ReactionBar,
    /// Lists of rows.
    ListRow,
    /// Grid lists of rows.
    ListView,
    /// Cards.
    Card,
    /// Card grids.
    CardGrid,
    /// Attributions.
    Attribution,
    /// Markers.
    Marker,
    /// Skeletons.
    Skeleton,
    /// Labels.
    Label,
    /// Meta lines.
    MetaLine,
    /// Bubbles.
    Bubble,
    /// Messages.
    Message,
    /// Expand toggles.
    ExpandToggle,
    /// Copy buttons.
    CopyButton,
    /// Save statuses.
    SaveStatus,
    /// Inline errors.
    InlineError,
    /// Banners.
    Banner,
    /// Empty states.
    EmptyState,
    /// Section headers and sections.
    SectionHeader,
    /// Avatars.
    Avatar,
    /// Avatar groups.
    AvatarGroup,
    /// User identities.
    UserIdentity,
    /// Steps.
    Steps,
    /// Description lists.
    DescriptionList,
    /// Relative times.
    RelativeTime,
    /// Prose tables.
    ProseTable,
    /// Segmented bars.
    SegmentedBar,
    /// Pagination.
    Pagination,
    /// Load more buttons.
    LoadMore,
    /// Images.
    Image,
    /// Text matches.
    TextMatch,
    /// Scroll regions.
    ScrollRegion,
    /// Outlines.
    Outline,
    /// Navigation rails.
    NavigationRail,
    /// Carousels.
    Carousel,
    /// Trees.
    Tree,
    /// Transfer lists.
    TransferList,
    /// Facet lists.
    FacetList,
    /// Relation columns.
    RelationColumns,
    /// Step list editors.
    StepListEditor,
    /// Character grids.
    CharacterGrid,
    /// Emoji pickers.
    EmojiPicker,
    /// QR codes.
    QrCode,
    /// Linear barcodes.
    Barcode,
    /// Disclosures and accordions.
    Disclosure,
    /// Popovers.
    Popover,
    /// Hover cards.
    HoverCard,
    /// Dialogs, confirmations and the unsaved-changes guard.
    Dialog,
    /// Drawers.
    Drawer,
    /// Toasts.
    Toast,
    /// Loading cards, overlays and regions.
    LoadingOverlay,
    /// Tours.
    Tour,
    /// The design tokens.
    Tokens,
    /// The built-in glyphs.
    Glyphs,
}

impl Lab {
    /// Every lab, in the picker's order.
    pub const ALL: &'static [Self] = &[
        Self::Button,
        Self::Link,
        Self::Badge,
        Self::Checkbox,
        Self::Switch,
        Self::SegmentedChoice,
        Self::Tabs,
        Self::Motion,
        Self::Tooltip,
        Self::Menu,
        Self::DropdownMenu,
        Self::ContextMenu,
        Self::Menubar,
        Self::Select,
        Self::Input,
        Self::TextField,
        Self::Textarea,
        Self::InputGroup,
        Self::InlineTextField,
        Self::SearchField,
        Self::Combobox,
        Self::ComboboxField,
        Self::SelectField,
        Self::SelectTreeField,
        Self::DateTimeField,
        Self::MultiDateField,
        Self::RelativeDateField,
        Self::PeriodField,
        Self::TimeZoneField,
        Self::ColorField,
        Self::CascaderField,
        Self::PeoplePicker,
        Self::FileUpload,
        Self::FileField,
        Self::SignaturePad,
        Self::AssetPicker,
        Self::Timeline,
        Self::CalendarView,
        Self::Board,
        Self::DashboardGrid,
        Self::RelationMatrix,
        Self::Table,
        Self::TableRows,
        Self::PivotTable,
        Self::AnnotationLayer,
        Self::DiagramCanvas,
        Self::StateMachineView,
        Self::BooleanField,
        Self::ChoiceGroup,
        Self::RatingField,
        Self::PinInput,
        Self::MaskedTextField,
        Self::ColorSwatch,
        Self::GridSizePicker,
        Self::InlineEdit,
        Self::TagGroup,
        Self::TagsInput,
        Self::FindBar,
        Self::SearchPane,
        Self::Form,
        Self::ProblemList,
        Self::FormLayout,
        Self::PropertyPanel,
        Self::SettingsDialog,
        Self::FourSidePropertyStrip,
        Self::Wizard,
        Self::Questionnaire,
        Self::FilterBar,
        Self::ConditionBuilder,
        Self::FloatingToolbar,
        Self::CommandPalette,
        Self::CodeBlock,
        Self::CodeEditor,
        Self::CompletionList,
        Self::ExpressionField,
        Self::MathPreview,
        Self::Attachment,
        Self::ImageHotspots,
        Self::MediaViewer,
        Self::PdfViewer,
        Self::TextDiff,
        Self::TreeCompare,
        Self::MergeView,
        Self::RedlineCompare,
        Self::Markdown,
        Self::RichTextEditor,
        Self::CommentComposer,
        Self::CommentThread,
        Self::ChatTranscript,
        Self::MessageScroller,
        Self::MessageComposer,
        Self::ChatActivity,
        Self::ChatToolCall,
        Self::ChatParts,
        Self::ChatQuestion,
        Self::ChatMessageActions,
        Self::ChatModelPicker,
        Self::ChatStream,
        Self::ChatController,
        Self::ChatReplyScroll,
        Self::Chat,
        Self::ChatList,
        Self::NumberField,
        Self::Progress,
        Self::Shortcut,
        Self::Separator,
        Self::Layout,
        Self::ToolbarRow,
        Self::SplitView,
        Self::SplitTabs,
        Self::DockPanel,
        Self::Chart,
        Self::CalendarHeatmap,
        Self::Sparkline,
        Self::EventChart,
        Self::LinkedLineChart,
        Self::Breadcrumb,
        Self::OverflowList,
        Self::NavigationMenu,
        Self::ActionRow,
        Self::ZoomControl,
        Self::DragHandle,
        Self::Trace,
        Self::ReactionBar,
        Self::ListRow,
        Self::ListView,
        Self::Card,
        Self::CardGrid,
        Self::Attribution,
        Self::Marker,
        Self::Skeleton,
        Self::Label,
        Self::MetaLine,
        Self::Bubble,
        Self::Message,
        Self::ExpandToggle,
        Self::CopyButton,
        Self::SaveStatus,
        Self::InlineError,
        Self::Banner,
        Self::EmptyState,
        Self::SectionHeader,
        Self::Avatar,
        Self::AvatarGroup,
        Self::UserIdentity,
        Self::Steps,
        Self::DescriptionList,
        Self::RelativeTime,
        Self::ProseTable,
        Self::SegmentedBar,
        Self::Pagination,
        Self::LoadMore,
        Self::Image,
        Self::TextMatch,
        Self::ScrollRegion,
        Self::Outline,
        Self::NavigationRail,
        Self::Carousel,
        Self::Tree,
        Self::TransferList,
        Self::FacetList,
        Self::RelationColumns,
        Self::StepListEditor,
        Self::CharacterGrid,
        Self::EmojiPicker,
        Self::QrCode,
        Self::Barcode,
        Self::Disclosure,
        Self::Popover,
        Self::HoverCard,
        Self::Dialog,
        Self::Drawer,
        Self::Toast,
        Self::LoadingOverlay,
        Self::Tour,
        Self::Tokens,
        Self::Glyphs,
    ];

    /// The lab's id: its command-line name and its `?lab=` value.
    pub fn id(self) -> &'static str {
        match self {
            Self::Button => "button",
            Self::Link => "link",
            Self::Badge => "badge",
            Self::Checkbox => "checkbox",
            Self::Switch => "switch",
            Self::SegmentedChoice => "segmented-choice",
            Self::Tabs => "tabs",
            Self::Motion => "motion",
            Self::Tooltip => "tooltip",
            Self::Menu => "menu",
            Self::DropdownMenu => "dropdown-menu",
            Self::ContextMenu => "context-menu",
            Self::Menubar => "menubar",
            Self::Select => "select",
            Self::Input => "input",
            Self::TextField => "text-field",
            Self::Textarea => "textarea",
            Self::InputGroup => "input-group",
            Self::InlineTextField => "inline-text-field",
            Self::SearchField => "search-field",
            Self::Combobox => "combobox",
            Self::ComboboxField => "combobox-field",
            Self::SelectField => "select-field",
            Self::SelectTreeField => "select-tree-field",
            Self::DateTimeField => "date-time-field",
            Self::MultiDateField => "multi-date-field",
            Self::RelativeDateField => "relative-date-field",
            Self::PeriodField => "period-field",
            Self::TimeZoneField => "time-zone-field",
            Self::ColorField => "color-field",
            Self::CascaderField => "cascader-field",
            Self::PeoplePicker => "people-picker",
            Self::FileUpload => "file-upload",
            Self::FileField => "file-field",
            Self::SignaturePad => "signature-pad",
            Self::AssetPicker => "asset-picker",
            Self::Timeline => "timeline",
            Self::CalendarView => "calendar-view",
            Self::Board => "board",
            Self::DashboardGrid => "dashboard-grid",
            Self::RelationMatrix => "relation-matrix",
            Self::Table => "table",
            Self::TableRows => "table-rows",
            Self::PivotTable => "pivot-table",
            Self::AnnotationLayer => "annotation-layer",
            Self::DiagramCanvas => "diagram-canvas",
            Self::StateMachineView => "state-machine-view",
            Self::BooleanField => "boolean-field",
            Self::ChoiceGroup => "choice-group",
            Self::RatingField => "rating-field",
            Self::PinInput => "pin-input",
            Self::MaskedTextField => "masked-text-field",
            Self::ColorSwatch => "color-swatch",
            Self::GridSizePicker => "grid-size-picker",
            Self::InlineEdit => "inline-edit",
            Self::TagGroup => "tag-group",
            Self::TagsInput => "tags-input",
            Self::FindBar => "find-bar",
            Self::SearchPane => "search-pane",
            Self::Form => "form",
            Self::ProblemList => "problem-list",
            Self::FormLayout => "form-layout",
            Self::PropertyPanel => "property-panel",
            Self::SettingsDialog => "settings-dialog",
            Self::FourSidePropertyStrip => "four-side-property-strip",
            Self::Wizard => "wizard",
            Self::Questionnaire => "questionnaire",
            Self::FilterBar => "filter-bar",
            Self::ConditionBuilder => "condition-builder",
            Self::FloatingToolbar => "floating-toolbar",
            Self::CommandPalette => "command-palette",
            Self::CodeBlock => "code-block",
            Self::CodeEditor => "code-editor",
            Self::CompletionList => "completion-list",
            Self::ExpressionField => "expression-field",
            Self::MathPreview => "math-preview",
            Self::Attachment => "attachment",
            Self::ImageHotspots => "image-hotspots",
            Self::MediaViewer => "media-viewer",
            Self::PdfViewer => "pdf-viewer",
            Self::TextDiff => "text-diff",
            Self::TreeCompare => "tree-compare",
            Self::MergeView => "merge-view",
            Self::RedlineCompare => "redline-compare",
            Self::Markdown => "markdown",
            Self::RichTextEditor => "rich-text-editor",
            Self::CommentComposer => "comment-composer",
            Self::CommentThread => "comment-thread",
            Self::ChatTranscript => "chat-transcript",
            Self::MessageScroller => "message-scroller",
            Self::MessageComposer => "message-composer",
            Self::ChatActivity => "chat-activity",
            Self::ChatToolCall => "chat-tool-call",
            Self::ChatParts => "chat-parts",
            Self::ChatQuestion => "chat-question",
            Self::ChatMessageActions => "chat-message-actions",
            Self::ChatModelPicker => "chat-model-picker",
            Self::ChatStream => "chat-stream",
            Self::ChatController => "chat-controller",
            Self::ChatReplyScroll => "chat-reply-scroll",
            Self::Chat => "chat",
            Self::ChatList => "chat-list",
            Self::NumberField => "number-field",
            Self::Progress => "progress",
            Self::Shortcut => "shortcut",
            Self::Separator => "separator",
            Self::Layout => "layout",
            Self::ToolbarRow => "toolbar-row",
            Self::SplitView => "split-view",
            Self::SplitTabs => "split-tabs",
            Self::DockPanel => "dock-panel",
            Self::Chart => "chart",
            Self::CalendarHeatmap => "calendar-heatmap",
            Self::Sparkline => "sparkline",
            Self::EventChart => "event-chart",
            Self::LinkedLineChart => "linked-line-chart",
            Self::Breadcrumb => "breadcrumb",
            Self::OverflowList => "overflow-list",
            Self::NavigationMenu => "navigation-menu",
            Self::ActionRow => "action-row",
            Self::ZoomControl => "zoom-control",
            Self::DragHandle => "drag-handle",
            Self::Trace => "trace",
            Self::ReactionBar => "reaction-bar",
            Self::ListRow => "list-row",
            Self::ListView => "list-view",
            Self::Card => "card",
            Self::CardGrid => "card-grid",
            Self::Attribution => "attribution",
            Self::Marker => "marker",
            Self::Skeleton => "skeleton",
            Self::Label => "label",
            Self::MetaLine => "meta-line",
            Self::Bubble => "bubble",
            Self::Message => "message",
            Self::ExpandToggle => "expand-toggle",
            Self::CopyButton => "copy-button",
            Self::SaveStatus => "save-status",
            Self::InlineError => "inline-error",
            Self::Banner => "banner",
            Self::EmptyState => "empty-state",
            Self::SectionHeader => "section-header",
            Self::Avatar => "avatar",
            Self::AvatarGroup => "avatar-group",
            Self::UserIdentity => "user-identity",
            Self::Steps => "steps",
            Self::DescriptionList => "description-list",
            Self::RelativeTime => "relative-time",
            Self::ProseTable => "prose-table",
            Self::SegmentedBar => "segmented-bar",
            Self::Pagination => "pagination",
            Self::LoadMore => "load-more",
            Self::Image => "image",
            Self::TextMatch => "text-match",
            Self::ScrollRegion => "scroll-region",
            Self::Outline => "outline",
            Self::NavigationRail => "navigation-rail",
            Self::Carousel => "carousel",
            Self::Tree => "tree",
            Self::TransferList => "transfer-list",
            Self::FacetList => "facet-list",
            Self::RelationColumns => "relation-columns",
            Self::StepListEditor => "step-list-editor",
            Self::CharacterGrid => "character-grid",
            Self::EmojiPicker => "emoji-picker",
            Self::QrCode => "qr-code",
            Self::Barcode => "barcode",
            Self::Disclosure => "disclosure",
            Self::Popover => "popover",
            Self::HoverCard => "hover-card",
            Self::Dialog => "dialog",
            Self::Drawer => "drawer",
            Self::Toast => "toast",
            Self::LoadingOverlay => "loading-overlay",
            Self::Tour => "tour",
            Self::Tokens => "tokens",
            Self::Glyphs => "glyphs",
        }
    }

    /// The lab named `id`.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|lab| lab.id() == id)
    }

    /// The lab's title.
    pub fn title(self) -> &'static str {
        match self {
            Self::Button => "Button",
            Self::Link => "Link",
            Self::Badge => "Badge",
            Self::Checkbox => "Checkbox and radio",
            Self::Switch => "Switch",
            Self::SegmentedChoice => "Segmented choice",
            Self::Tabs => "Tabs",
            Self::Motion => "Motion",
            Self::Tooltip => "Tooltip",
            Self::Menu => "Menu",
            Self::DropdownMenu => "Dropdown menu",
            Self::ContextMenu => "Context menu",
            Self::Menubar => "Menubar",
            Self::Select => "Select",
            Self::Input => "Input",
            Self::TextField => "Text field",
            Self::Textarea => "Textarea",
            Self::InputGroup => "Input group",
            Self::InlineTextField => "Inline text field",
            Self::SearchField => "Search field",
            Self::Combobox => "Combobox",
            Self::ComboboxField => "Combobox field",
            Self::SelectField => "Select field",
            Self::SelectTreeField => "Tree select field",
            Self::DateTimeField => "Date time field",
            Self::MultiDateField => "Multi date field",
            Self::RelativeDateField => "Relative date field",
            Self::PeriodField => "Period field",
            Self::TimeZoneField => "Time zone field",
            Self::ColorField => "Color field",
            Self::CascaderField => "Cascader field",
            Self::PeoplePicker => "People picker",
            Self::FileUpload => "File upload",
            Self::FileField => "File field",
            Self::SignaturePad => "Signature pad",
            Self::AssetPicker => "Asset picker",
            Self::Timeline => "Timeline",
            Self::CalendarView => "Calendar view",
            Self::Board => "Board",
            Self::DashboardGrid => "Dashboard grid",
            Self::RelationMatrix => "Relation matrix",
            Self::Table => "Table",
            Self::TableRows => "Table rows",
            Self::PivotTable => "Pivot table",
            Self::AnnotationLayer => "Annotation layer",
            Self::DiagramCanvas => "Diagram canvas",
            Self::StateMachineView => "State machine view",
            Self::BooleanField => "Boolean field",
            Self::ChoiceGroup => "Choice group",
            Self::RatingField => "Rating field",
            Self::PinInput => "Pin input",
            Self::MaskedTextField => "Masked text field",
            Self::ColorSwatch => "Color swatch",
            Self::GridSizePicker => "Grid size picker",
            Self::InlineEdit => "Inline edit",
            Self::TagGroup => "Tag group",
            Self::TagsInput => "Tags input",
            Self::FindBar => "Find bar",
            Self::SearchPane => "Search pane",
            Self::Form => "Form",
            Self::ProblemList => "Problem list",
            Self::FormLayout => "Form layout",
            Self::PropertyPanel => "Property panel",
            Self::SettingsDialog => "Settings dialog",
            Self::FourSidePropertyStrip => "Four-side property strip",
            Self::Wizard => "Wizard",
            Self::Questionnaire => "Questionnaire",
            Self::FilterBar => "Filter bar",
            Self::ConditionBuilder => "Condition builder",
            Self::FloatingToolbar => "Floating toolbar",
            Self::CommandPalette => "Command palette",
            Self::CodeBlock => "Code block",
            Self::CodeEditor => "Code editor",
            Self::CompletionList => "Completion list",
            Self::ExpressionField => "Expression field",
            Self::MathPreview => "Math preview",
            Self::Attachment => "Attachment",
            Self::ImageHotspots => "Image hotspots",
            Self::MediaViewer => "Media viewer",
            Self::PdfViewer => "PDF viewer",
            Self::TextDiff => "Text diff",
            Self::TreeCompare => "Tree compare",
            Self::MergeView => "Merge view",
            Self::RedlineCompare => "Redline compare",
            Self::Markdown => "Markdown",
            Self::RichTextEditor => "Rich text editor",
            Self::CommentComposer => "Comment composer",
            Self::CommentThread => "Comment thread",
            Self::ChatTranscript => "Chat transcript",
            Self::MessageScroller => "Message scroller",
            Self::MessageComposer => "Message composer",
            Self::ChatActivity => "Chat activity",
            Self::ChatToolCall => "Chat tool call",
            Self::ChatParts => "Chat parts",
            Self::ChatQuestion => "Chat question",
            Self::ChatMessageActions => "Chat message actions",
            Self::ChatModelPicker => "Chat model picker",
            Self::ChatStream => "Chat stream",
            Self::ChatController => "Chat controller",
            Self::ChatReplyScroll => "Chat reply scroll",
            Self::Chat => "Chat",
            Self::ChatList => "Chat list",
            Self::NumberField => "Number field",
            Self::Progress => "Spinner and progress bar",
            Self::Shortcut => "Shortcut",
            Self::Separator => "Separator",
            Self::Layout => "Layout",
            Self::ToolbarRow => "Toolbar row and status bar",
            Self::SplitView => "Split view",
            Self::SplitTabs => "Split tabs",
            Self::DockPanel => "Dock panel",
            Self::Chart => "Chart",
            Self::CalendarHeatmap => "Calendar heatmap",
            Self::Sparkline => "Sparkline",
            Self::EventChart => "Event chart",
            Self::LinkedLineChart => "Linked line chart",
            Self::Breadcrumb => "Breadcrumb",
            Self::OverflowList => "Overflow list",
            Self::NavigationMenu => "Navigation menu",
            Self::ActionRow => "Action row",
            Self::ZoomControl => "Zoom control",
            Self::DragHandle => "Drag handle",
            Self::Trace => "Trace",
            Self::ReactionBar => "Reaction bar",
            Self::ListRow => "List row",
            Self::ListView => "List view",
            Self::Card => "Card",
            Self::CardGrid => "Card grid",
            Self::Attribution => "Attribution",
            Self::Marker => "Marker",
            Self::Skeleton => "Skeleton",
            Self::Label => "Label",
            Self::MetaLine => "Meta line",
            Self::Bubble => "Bubble",
            Self::Message => "Message",
            Self::ExpandToggle => "Expand toggle",
            Self::CopyButton => "Copy button",
            Self::SaveStatus => "Save status",
            Self::InlineError => "Inline error",
            Self::Banner => "Banner",
            Self::EmptyState => "Empty state",
            Self::SectionHeader => "Section header",
            Self::Avatar => "Avatar",
            Self::AvatarGroup => "Avatar group",
            Self::UserIdentity => "User identity",
            Self::Steps => "Steps",
            Self::DescriptionList => "Description list",
            Self::RelativeTime => "Relative time",
            Self::ProseTable => "Prose table",
            Self::SegmentedBar => "Segmented bar",
            Self::Pagination => "Pagination",
            Self::LoadMore => "Load more",
            Self::Image => "Image",
            Self::TextMatch => "Text match",
            Self::ScrollRegion => "Scroll region",
            Self::Outline => "Outline",
            Self::NavigationRail => "Navigation rail",
            Self::Carousel => "Carousel",
            Self::Tree => "Tree",
            Self::TransferList => "Transfer list",
            Self::FacetList => "Facet list",
            Self::RelationColumns => "Relation columns",
            Self::StepListEditor => "Step list editor",
            Self::CharacterGrid => "Character grid",
            Self::EmojiPicker => "Emoji picker",
            Self::QrCode => "QR code",
            Self::Barcode => "Barcode",
            Self::Disclosure => "Disclosure",
            Self::Popover => "Popover",
            Self::HoverCard => "Hover card",
            Self::Dialog => "Dialog",
            Self::Drawer => "Drawer",
            Self::Toast => "Toast",
            Self::LoadingOverlay => "Loading overlay",
            Self::Tour => "Tour",
            Self::Tokens => "Tokens",
            Self::Glyphs => "Glyphs",
        }
    }

    /// One line on what the lab shows.
    pub fn description(self) -> &'static str {
        match self {
            Self::Button => {
                "Labelled and icon-only commands, visual variants, sizes, pending states, toggles and groups."
            }
            Self::Link => {
                "Inline and standalone links, underline modes and links that leave the app."
            }
            Self::Badge => "Short statuses and counts in every tone, variant and size.",
            Self::Checkbox => {
                "Checkboxes with mixed and invalid states, and radios picking one value."
            }
            Self::Switch => "On and off settings at every size.",
            Self::SegmentedChoice => {
                "One value picked from a few, in one frame; arrow keys move the choice."
            }
            Self::Tabs => "A row of tabs over the selected tab's panel.",
            Self::Motion => {
                "Transitions and loops: sliding indicators, hover fades, turning chevrons, entrances, panels, fills and loops, with reduced motion."
            }
            Self::Tooltip => "Short labels on hover or keyboard focus, and longer info tooltips.",
            Self::Menu => {
                "Menu rows drawn in place: glyphs, shortcuts, checks, descriptions and sections."
            }
            Self::DropdownMenu => "Menus opened from a button, with checkable rows and submenus.",
            Self::ContextMenu => "Menus opened with a right click at the pointer.",
            Self::Menubar => {
                "A row of menus; hovering another title while one is open switches to it."
            }
            Self::Select => "A dropdown that picks one option, with a check on the current one.",
            Self::Input => "A plain framed text input: states and sizes.",
            Self::TextField => {
                "Labelled free text: commit on Enter or leaving, Escape to revert, rules, masked text, adornments and layouts."
            }
            Self::Textarea => "A framed multiline input: states, rows and scrolling.",
            Self::InputGroup => {
                "Text and buttons along an input's or a textarea's edges, framed as one control."
            }
            Self::InlineTextField => {
                "Short text edited where it is read: Enter and leaving commit, Escape cancels."
            }
            Self::SearchField => {
                "Query boxes with a search glyph, a busy indicator and a clear button, in four sizes."
            }
            Self::Combobox => {
                "A text input with a list of suggestions: filtering, sections, chips for several values, adding options and inline completion."
            }
            Self::ComboboxField => {
                "A combobox with the field's label, description, validation and dirty state."
            }
            Self::SelectField => {
                "A field that picks one or several options from a list, with search, chips, a limit and the field states."
            }
            Self::SelectTreeField => {
                "A select field that chooses among nested nodes, with search, paths and propagation through branches."
            }
            Self::DateTimeField => {
                "Dates, times, dates and times and ranges of dates, typed into segments or picked in a calendar."
            }
            Self::MultiDateField => {
                "A set of independent dates picked in an inline calendar, shown as removable tags."
            }
            Self::RelativeDateField => {
                "Dates set from presets that read relative to now, such as Tomorrow or Last 7 days, with an optional calendar."
            }
            Self::PeriodField => "A calendar month or a year chosen from a page of twelve.",
            Self::TimeZoneField => {
                "An IANA time zone chosen from a searchable list, each zone with its offset from UTC."
            }
            Self::ColorField => {
                "A color picked from an area, sliders, inputs and swatches, or typed in any CSS form."
            }
            Self::CascaderField => {
                "One leaf of a hierarchy chosen through adjacent panels, one per level."
            }
            Self::PeoplePicker => {
                "One person or several, searched by name, with the current user and recent people first."
            }
            Self::FileUpload => {
                "Files chosen or dropped, checked against types and limits, listed with their uploads."
            }
            Self::FileField => {
                "A field of stored files: uploads, download links, added and removed files."
            }
            Self::SignaturePad => {
                "A signature drawn with the pointer, typed as a name, or given as an image."
            }
            Self::AssetPicker => "Browse and search pictures as thumbnails, then insert one.",
            Self::Timeline => {
                "Rows of bars and milestones over time, with dependencies, moves and resizes."
            }
            Self::CalendarView => {
                "Events on a month, week or day grid or in an agenda, moved by drag and keys."
            }
            Self::Board => {
                "Cards in columns and lanes, counted against limits and moved by drag and keys."
            }
            Self::DashboardGrid => {
                "Tiles on a column grid, moved and resized by drag and keys, reflowed when narrow."
            }
            Self::RelationMatrix => {
                "Rows against columns with a mark per relation, coverage counts and cell actions."
            }
            Self::Table => {
                "Records in columns, sorted, searched, selected, resized, paged and windowed."
            }
            Self::TableRows => {
                "A table's rows grouped under headings, pinned to its edges and revealed by key."
            }
            Self::PivotTable => {
                "Records summarized by row and column fields, with totals, nested groups and sorts."
            }
            Self::AnnotationLayer => {
                "Highlight marks over anchored content with comment cards stacked in a margin."
            }
            Self::DiagramCanvas => {
                "Nodes joined by edges on a pannable, zoomable surface, editable, with an outline view."
            }
            Self::StateMachineView => {
                "States and transitions laid out in layers on a diagram canvas, with initial, final and current states."
            }
            Self::BooleanField => {
                "A true-or-false value as a checkbox, switch, segments, dropdown or toggle button."
            }
            Self::ChoiceGroup => {
                "Radios picking one value and checkboxes picking several, with descriptions and select all."
            }
            Self::RatingField => {
                "Rating with stars in whole or half steps, and scores shown as filled glyphs."
            }
            Self::PinInput => {
                "A short code with one cell per character: typing advances, paste fills, completion commits."
            }
            Self::MaskedTextField => {
                "Phone numbers and codes typed through a fixed mask, kept as their raw characters."
            }
            Self::ColorSwatch => {
                "Colors named for assistive technology, a swatch list to pick from and color buttons."
            }
            Self::GridSizePicker => "Rows and columns chosen from a growing grid of cells.",
            Self::InlineEdit => "A value read in place that opens its editor, saves and cancels.",
            Self::TagGroup => "Tags with one tab stop, removal by key or button, and selection.",
            Self::FindBar => {
                "A find row: the count, previous and next match, options, replace and close."
            }
            Self::SearchPane => "A find row over a document with its results as one-line snippets.",
            Self::Form => "Fields validated together when the form is submitted.",
            Self::ProblemList => "A summary of problems, each leading to its field.",
            Self::SettingsDialog => {
                "Settings in a dialog or a view: a searchable tree of sections beside pages of label and control rows."
            }
            Self::PropertyPanel => {
                "The labelled settings of one subject in sections, groups and cards, filtered by a query."
            }
            Self::FourSidePropertyStrip => {
                "A value for each side of a box, with sides linked by pair or all four."
            }
            Self::Wizard => {
                "A task in steps, each checked before the next, with Back, Skip and Finish."
            }
            Self::Questionnaire => {
                "A few questions with choices or a line of text, one at a time or all at once."
            }
            Self::FilterBar => {
                "Structured filters as chips that each open an editor, with an add menu."
            }
            Self::ConditionBuilder => {
                "A boolean expression as nested groups of rules that match all or any."
            }
            Self::FloatingToolbar => {
                "A row of controls floating over a selection, which never takes focus as it opens."
            }
            Self::CommandPalette => {
                "A modal search over commands, opened from anywhere by Ctrl+K, with pages."
            }
            Self::CodeBlock => {
                "Code to read and reuse: highlighting, line numbers, terminals, Copy and Apply."
            }
            Self::CodeEditor => {
                "Source to edit: highlighting, line numbers, indentation keys, bracket pairs."
            }
            Self::CompletionList => {
                "Completions under a caret: kinds, descriptions, groups, documentation, footers."
            }
            Self::ExpressionField => {
                "Expression text kept as typed, with the host's unit, actions and evaluation."
            }
            Self::MathPreview => {
                "LaTeX typeset as math through a MathML allow-list, and a field that previews it."
            }
            Self::Attachment => {
                "Files attached to a message: thumbnails, chips, upload progress, errors, removal."
            }
            Self::ImageHotspots => {
                "Pressable parts of an image that stay in place as the reader zooms and scrolls."
            }
            Self::MediaViewer => {
                "A lightbox that pages through pictures and files, and zooms and turns pictures."
            }
            Self::PdfViewer => {
                "A PDF reader: pages drawn near the view, zoom and fits, page navigation, passwords."
            }
            Self::TextDiff => {
                "Two texts compared line by line, with word changes, folds and line notes."
            }
            Self::TreeCompare => {
                "Two hierarchies side by side, marked added, removed, changed or moved."
            }
            Self::MergeView => {
                "A three-way merge: both sides and their base, and a result with conflicts to resolve."
            }
            Self::RedlineCompare => {
                "Two documents compared block by block: words, kinds, formatting and moves, with decisions."
            }
            Self::Markdown => {
                "Markdown as prose: headings, lists, tasks, quotes, code, tables, links and images."
            }
            Self::RichTextEditor => {
                "Formatted text: headings, lists, tasks, quotes, code, marks and links, with shortcuts and Markdown shortcuts."
            }
            Self::CommentComposer => {
                "A comment box: post with Ctrl+Enter, cancel, pending and failed saves, compact states and @ mentions."
            }
            Self::CommentThread => {
                "Comments on an anchor: replies, resolve, edit and delete, reactions, activity rows and a reply box."
            }
            Self::ChatTranscript => {
                "A conversation that follows or anchors, loads history in place, jumps to the latest, the unread and a highlight, with message states and parts."
            }
            Self::MessageScroller => {
                "A scrolling message list that opens at an end or the last prompt, follows or anchors new prompts, keeps its place when history is prepended and offers jump buttons."
            }
            Self::MessageComposer => {
                "A message box that grows, sends on Enter, queues or sends at once while a reply runs, edits and recalls messages, with a row of menu, attach, emoji, select and toggle controls."
            }
            Self::ChatActivity => {
                "An assistant's reasoning, groups of steps, plan and status line, opening while the work goes on and collapsing once it ends."
            }
            Self::ChatToolCall => {
                "A call of a tool by an assistant: its status, label and duration over its arguments and result, with the reader's approval when it asks."
            }
            Self::ChatParts => {
                "The parts of one message: text with citations and pills, groups of steps, sources, files, code, diffs and approvals."
            }
            Self::ChatQuestion => {
                "A card of questions from an assistant: options with previews, Other, free text and tabs, then a summary of the answers."
            }
            Self::ChatMessageActions => {
                "A message's commands as a bar and a context menu: copy, ratings with feedback details, reply, react, edit and delete."
            }
            Self::ChatModelPicker => {
                "Choosing the model and its reasoning effort from a composer control."
            }
            Self::ChatStream => "A streamed reply folded event by event into a message's parts.",
            Self::ChatController => {
                "A chat whose conversation, replies, queue, approvals, history and uploads a controller keeps."
            }
            Self::ChatReplyScroll => {
                "A message sent to an idle chat glides to the top, leaving room for the reply, and the range ends at the conversation."
            }
            Self::Chat => {
                "A conversation in one widget: header, transcript, thinking line, composer and disclaimer."
            }
            Self::ChatList => {
                "The conversations to open: New chat, search, rows with avatars, last messages and unread counts, and Load more."
            }
            Self::FormLayout => {
                "A nested layout of sections, rows and grids, and the designer that edits it."
            }
            Self::TagsInput => {
                "Free-text values typed, pasted or edited as tags, with duplicates refused."
            }
            Self::NumberField => {
                "Exact decimals typed into a draft, read on Enter or on leaving, stepped by keys and buttons."
            }
            Self::Progress => {
                "The library spinner and determinate and indeterminate progress bars."
            }
            Self::Shortcut => "Keyboard shortcuts as keycaps or quiet text.",
            Self::Separator => "Rules between groups, with or without a label.",
            Self::Layout => "Stacks, wrapping clusters and grids on the layout spacing scale.",
            Self::ToolbarRow => {
                "Rows of controls with leading and trailing groups, and status bars."
            }
            Self::SplitTabs => {
                "Tabs in views side by side or stacked, dragged between views and onto an edge to split."
            }
            Self::SplitView => {
                "Panes resized by window splitters, by pointer and keyboard; fixed ratios; the handle on its own."
            }
            Self::DockPanel => {
                "Panels against a frame edge: tabs over panes, rails of launchers, resizing and a drawer in narrow frames."
            }
            Self::Chart => {
                "Bar, line, donut and scatter charts: legends, tooltips, keyboard values, references and a table view."
            }
            Self::CalendarHeatmap => "Daily values as shaded squares, a week per column.",
            Self::Sparkline => "Word-sized lines and areas with no axes, with gaps and markers.",
            Self::EventChart => "Points and intervals on a numeric axis that pans and zooms.",
            Self::LinkedLineChart => {
                "Channels on one shared axis with cursors, markers, placements and a readings table."
            }
            Self::Breadcrumb => {
                "Location trails: links to each container, menus of nearby places and a menu of hidden crumbs."
            }
            Self::OverflowList => {
                "One row that keeps as many items as fit, the rest counted at one end, with priorities."
            }
            Self::NavigationMenu => {
                "Site navigation: top-level links and items whose panels open on press or a resting mouse."
            }
            Self::ActionRow => {
                "Actions as data: icon buttons with tooltips, toggles, menus, a toolbar and a more menu."
            }
            Self::ZoomControl => {
                "Zoom out and in, a slider over the levels, the percentage, presets and a reset."
            }
            Self::DragHandle => "The drag button of a row that reorders, out of the tab sequence.",
            Self::Trace => "What an agent did, a line per step, with collapsible details.",
            Self::ReactionBar => {
                "Reaction chips that toggle the reader's reaction, read-only chips and a summary chip."
            }
            Self::ListRow => {
                "Lists of link, action and read-only rows with one tab stop, trailing controls and variants."
            }
            Self::ListView => {
                "Rows to select, act on, reorder and search by typing, in sections or thousands long."
            }
            Self::Card => {
                "Framed content with a header, body and footer, a whole-card action, collapse and adaptive presentations."
            }
            Self::CardGrid => {
                "Cards as a grid the arrow keys move through, with selection and actions."
            }
            Self::Attribution => {
                "Who did something and when, as one sentence: a template, a live time and a name that can open a card."
            }
            Self::Marker => {
                "Muted lines that set apart a point in a list: plain, between rules or over a rule."
            }
            Self::Skeleton => {
                "Placeholder blocks and text, and content hidden behind a placeholder while it loads."
            }
            Self::Label => {
                "A glyph and a text sized together, cut with a tooltip, or the glyph alone."
            }
            Self::MetaLine => "Muted metadata joined by middots, skipping blank entries.",
            Self::Bubble => {
                "Message surfaces in seven variants on either side, grouped and with reactions."
            }
            Self::Message => {
                "Articles with avatars, headers, bubbles and footers on both sides of a conversation."
            }
            Self::ExpandToggle => {
                "The chevron that expands rows; leaves keep its box, pending rows show a spinner."
            }
            Self::CopyButton => {
                "Copies a value, shows a check for two seconds and reads \"Copied\"."
            }
            Self::SaveStatus => {
                "Where an editor's changes stand: unsaved, saving, saved, failed with Retry, offline."
            }
            Self::InlineError => {
                "Compact feedback after a failed operation, with Retry and suggested actions as links."
            }
            Self::Banner => {
                "The state of a surface in place: tone glyphs, actions, dismiss, pending and inline."
            }
            Self::EmptyState => {
                "What a panel shows in place of content: nothing yet, loading, or a failure."
            }
            Self::SectionHeader => {
                "Titled sections with descriptions and actions, nested heading levels and collapsible sections."
            }
            Self::Avatar => {
                "Initials or a picture in a stable color, sizes, shapes, status dots and decorative use."
            }
            Self::AvatarGroup => "Overlapping avatars named together, with an overflow count.",
            Self::UserIdentity => {
                "An avatar beside a name and description, with a presence status."
            }
            Self::Steps => {
                "Ordered steps with statuses, optional steps, horizontal or vertical, pressable to go back."
            }
            Self::DescriptionList => {
                "Labelled values in one to four columns, stacked or side by side, with spans."
            }
            Self::RelativeTime => {
                "Dates and times in words that keep up with the clock, with the exact date on hover."
            }
            Self::ProseTable => {
                "A table in running text: headings, a caption, aligned figures, row headers, totals and a sticky header."
            }
            Self::SegmentedBar => {
                "One bar, donut or pie split into toned shares, with totals, legends, sizes and an entry sweep."
            }
            Self::Pagination => {
                "Previous and next around page buttons, with gaps where long runs of pages are skipped."
            }
            Self::LoadMore => {
                "Asks for the next page on press or as it scrolls into reach, with counts and a pending state."
            }
            Self::Image => {
                "Pictures that own their request: placeholders while loading, a backup address, a fallback and Reload image."
            }
            Self::TextMatch => {
                "A query's terms marked inside labels, folding case, separators and optionally accents."
            }
            Self::ScrollRegion => {
                "Areas that scroll on their own: overlay or native bars, edge fades, overview marks and stick to bottom."
            }
            Self::Outline => {
                "A document's headings as nested links that follow the reading position, number entries and collapse sections."
            }
            Self::NavigationRail => {
                "An application's side navigation: sections, counts, groups, a collapse button and a resize handle."
            }
            Self::Carousel => {
                "Slides a page at a time with previous and next, dots or thumbnails, arrow keys, swiping and rotation."
            }
            Self::CharacterGrid => {
                "Choose a character from headed sections: search, recently used first, arrow keys and a preview."
            }
            Self::EmojiPicker => {
                "Choose an emoji: search, category tabs, recently used and custom emoji, skin tones, inline or from a button."
            }
            Self::QrCode => {
                "Text as a QR code: byte mode, versions 1 to 40, four error correction levels, quiet zones and names."
            }
            Self::Barcode => {
                "Values as linear barcodes: Code 128, EAN-13, UPC-A and EAN-8, check digits, the human-readable value and invalid values."
            }
            Self::StepListEditor => {
                "Edit an ordered list of steps: a field per column, menus, handles, Alt+Arrow moves and dirty marks."
            }
            Self::RelationColumns => {
                "Walk an item's relations in columns: upstream before it, downstream after it, a trail of the chosen chain."
            }
            Self::FacetList => {
                "The values of one facet as checkboxes with counts: search, a fold past the limit and ticked values first."
            }
            Self::TransferList => {
                "Choose an ordered subset between two lists: filters, counts, multiple selection, move buttons and reordering."
            }
            Self::Tree => {
                "Hierarchies of rows: expansion, selection with propagation, keys, filtering, lazy children, renaming and sections."
            }
            Self::Disclosure => {
                "Collapsible sections and accordions: indicators, actions beside the trigger, arrow keys between triggers."
            }
            Self::Popover => {
                "Dialogs floating against their trigger: titles, close buttons, arrows, matched widths, non-modal."
            }
            Self::HoverCard => {
                "Extra content shown while the pointer rests on a trigger or focus reaches it."
            }
            Self::Dialog => {
                "Blocking dialogs at every size, sheets, non-modal dialogs, confirmations and the unsaved-changes question."
            }
            Self::Drawer => "Panels sliding in from a viewport edge over a page they block.",
            Self::Toast => {
                "Transient messages in a pile at the bottom end, with tones, actions, pending work and timers."
            }
            Self::LoadingOverlay => {
                "Status cards and regions that block their content while work runs."
            }
            Self::Tour => {
                "Steps against elements of the page, with a spotlight, Next, Back and Skip."
            }
            Self::Tokens => {
                "The ui-components tokens this theme resolves: colors, type, control heights and radii."
            }
            Self::Glyphs => {
                "Every glyph of ui-components by name, the full-color file glyphs and the animated tool glyphs."
            }
        }
    }

    /// Draws the lab.
    pub fn show(self, ui: &mut Ui, state: &mut State) {
        match self {
            Self::Button => button(ui, state),
            Self::Link => link(ui, state),
            Self::Badge => badge(ui),
            Self::Checkbox => checkbox(ui, state),
            Self::Switch => switch(ui, state),
            Self::SegmentedChoice => segmented(ui, state),
            Self::Tabs => tabs(ui, state),
            Self::Motion => crate::motion_lab::motion(ui, &mut state.motion),
            Self::Tooltip => tooltips(ui),
            Self::Menu => menu(ui, state),
            Self::DropdownMenu => dropdown(ui, state),
            Self::ContextMenu => context(ui, state),
            Self::Menubar => menubar(ui, state),
            Self::Select => select(ui, state),
            Self::Input => field_labs::input(ui, &mut state.fields),
            Self::TextField => field_labs::text_field(ui, &mut state.fields),
            Self::Textarea => simple_field_labs::textarea(ui, &mut state.simple_fields),
            Self::InputGroup => simple_field_labs::input_group(ui, &mut state.simple_fields),
            Self::InlineTextField => {
                simple_field_labs::inline_text_field(ui, &mut state.simple_fields);
            }
            Self::SearchField => simple_field_labs::search_field(ui, &mut state.simple_fields),
            Self::Combobox => picker_labs::combobox(ui, &mut state.pickers),
            Self::ComboboxField => picker_labs::combobox_field(ui, &mut state.pickers),
            Self::SelectField => picker_labs::select_field(ui, &mut state.pickers),
            Self::SelectTreeField => picker_labs::select_tree_field(ui, &mut state.pickers),
            Self::DateTimeField => picker_labs::date_time_field(ui, &mut state.pickers),
            Self::MultiDateField => picker_labs::multi_date_field(ui, &mut state.pickers),
            Self::RelativeDateField => picker_labs::relative_date_field(ui, &mut state.pickers),
            Self::PeriodField => picker_labs::period_field(ui, &mut state.pickers),
            Self::TimeZoneField => picker_labs::time_zone_field(ui, &mut state.pickers),
            Self::ColorField => picker_labs::color_field(ui, &mut state.pickers),
            Self::CascaderField => picker_labs::cascader_field(ui, &mut state.pickers),
            Self::PeoplePicker => picker_labs::people_picker(ui, &mut state.pickers),
            Self::FileUpload => file_labs::file_upload(ui, &mut state.files),
            Self::FileField => file_labs::file_field(ui, &mut state.files),
            Self::SignaturePad => file_labs::signature_pad(ui, &mut state.files),
            Self::AssetPicker => asset_lab::asset_picker(ui, &mut state.assets),
            Self::Timeline => data_view_labs::timeline(ui, &mut state.data_views),
            Self::CalendarView => data_view_labs::calendar_view(ui, &mut state.data_views),
            Self::Board => data_view_labs::board(ui, &mut state.data_views),
            Self::DashboardGrid => data_view_labs::dashboard_grid(ui, &mut state.data_views),
            Self::RelationMatrix => data_view_labs::relation_matrix(ui, &mut state.data_views),
            Self::Table => data_view_labs::table(ui, &mut state.data_views),
            Self::TableRows => data_view_labs::table_rows(ui, &mut state.data_views),
            Self::PivotTable => data_view_labs::pivot_table(ui, &mut state.data_views),
            Self::AnnotationLayer => canvas_labs::annotation_layer(ui, &mut state.canvas),
            Self::DiagramCanvas => canvas_labs::diagram_canvas(ui, &mut state.canvas),
            Self::StateMachineView => canvas_labs::state_machine_view(ui, &mut state.canvas),
            Self::BooleanField => simple_field_labs::boolean_field(ui, &mut state.simple_fields),
            Self::ChoiceGroup => simple_field_labs::choice_group(ui, &mut state.simple_fields),
            Self::RatingField => simple_field_labs::rating_field(ui, &mut state.simple_fields),
            Self::PinInput => simple_field_labs::pin_input(ui, &mut state.simple_fields),
            Self::MaskedTextField => {
                simple_field_labs::masked_text_field(ui, &mut state.simple_fields);
            }
            Self::ColorSwatch => simple_field_labs::color_swatch(ui, &mut state.simple_fields),
            Self::GridSizePicker => {
                simple_field_labs::grid_size_picker(ui, &mut state.simple_fields);
            }
            Self::InlineEdit => editing_labs::inline_edit(ui, &mut state.editing),
            Self::TagGroup => editing_labs::tag_group(ui, &mut state.editing),
            Self::TagsInput => editing_labs::tags_input(ui, &mut state.editing),
            Self::FindBar => form_labs::find_bar(ui, &mut state.forms),
            Self::SearchPane => form_labs::search_pane(ui, &mut state.forms),
            Self::Form => form_labs::form(ui, &mut state.forms),
            Self::ProblemList => form_labs::problem_list(ui, &mut state.forms),
            Self::FormLayout => form_labs::form_layout(ui, &mut state.forms),
            Self::PropertyPanel => form_labs::property_panel(ui, &mut state.forms),
            Self::SettingsDialog => settings_labs::settings_dialog(ui, &mut state.settings),
            Self::FourSidePropertyStrip => {
                form_labs::four_side_property_strip(ui, &mut state.forms);
            }
            Self::Wizard => form_labs::wizard(ui, &mut state.forms),
            Self::Questionnaire => form_labs::questionnaire(ui, &mut state.forms),
            Self::FilterBar => form_labs::filter_bar(ui, &mut state.forms),
            Self::ConditionBuilder => form_labs::condition_builder(ui, &mut state.forms),
            Self::FloatingToolbar => form_labs::floating_toolbar(ui, &mut state.forms),
            Self::CommandPalette => form_labs::command_palette(ui, &mut state.forms),
            Self::CodeBlock => text_labs::code_block(ui, &mut state.text),
            Self::CodeEditor => code_editor_labs::code_editor(ui, &mut state.code_editor),
            Self::ExpressionField => {
                expression_labs::expression_field(ui, &mut state.expression);
            }
            Self::CompletionList => {
                code_editor_labs::completion_list(ui, &mut state.code_editor);
            }
            Self::MathPreview => text_labs::math_preview(ui, &mut state.text),
            Self::Attachment => text_labs::attachment(ui, &mut state.text),
            Self::ImageHotspots => text_labs::image_hotspots(ui, &mut state.text),
            Self::MediaViewer => text_labs::media_viewer(ui, &mut state.text),
            Self::PdfViewer => pdf_labs::pdf_viewer(ui, &mut state.pdf),
            Self::TextDiff => text_labs::text_diff(ui, &mut state.text),
            Self::TreeCompare => text_labs::tree_compare(ui, &mut state.text),
            Self::MergeView => text_labs::merge_view(ui, &mut state.text),
            Self::RedlineCompare => text_labs::redline_compare(ui, &mut state.text),
            Self::Markdown => text_labs::markdown(ui, &mut state.text),
            Self::RichTextEditor => rich_text_labs::rich_text_editor(ui, &mut state.rich_text),
            Self::CommentComposer => {
                conversation_labs::comment_composer(ui, &mut state.conversation);
            }
            Self::CommentThread => {
                conversation_labs::comment_thread(ui, &mut state.conversation);
            }
            Self::ChatTranscript => {
                conversation_labs::chat_transcript(ui, &mut state.conversation);
            }
            Self::MessageScroller => {
                conversation_labs::message_scroller(ui, &mut state.conversation);
            }
            Self::MessageComposer => {
                conversation_labs::message_composer(ui, &mut state.conversation);
            }
            Self::ChatActivity => conversation_labs::chat_activity(ui, &mut state.conversation),
            Self::ChatToolCall => conversation_labs::chat_tool_call(ui, &mut state.conversation),
            Self::ChatParts => conversation_labs::chat_parts(ui, &mut state.conversation),
            Self::ChatQuestion => conversation_labs::chat_question(ui, &mut state.conversation),
            Self::ChatMessageActions => {
                conversation_labs::chat_message_actions(ui, &mut state.conversation);
            }
            Self::ChatModelPicker => {
                conversation_labs::chat_model_picker(ui, &mut state.conversation);
            }
            Self::ChatStream => conversation_labs::chat_stream(ui, &mut state.conversation),
            Self::ChatController => {
                crate::chat_controller_lab::chat_controller(ui, &mut state.conversation.controller);
            }
            Self::ChatReplyScroll => {
                crate::chat_reply_scroll_lab::chat_reply_scroll(
                    ui,
                    &mut state.conversation.reply_scroll,
                );
            }
            Self::Chat => conversation_labs::chat(ui, &mut state.conversation),
            Self::ChatList => conversation_labs::chat_list(ui, &mut state.conversation),
            Self::NumberField => number_field_lab::number_field(ui, &mut state.number_field),
            Self::Progress => progress(ui, state),
            Self::Shortcut => shortcut(ui),
            Self::Separator => separator(ui),
            Self::Layout => layout_labs::layout(ui, &mut state.layout),
            Self::ToolbarRow => layout_labs::toolbar_row(ui, &mut state.layout),
            Self::SplitView => layout_labs::split_view(ui, &mut state.layout),
            Self::SplitTabs => layout_labs::split_tabs(ui, &mut state.layout),
            Self::DockPanel => layout_labs::dock_panel(ui, &mut state.layout),
            Self::Chart => chart_labs::chart(ui, &mut state.chart),
            Self::CalendarHeatmap => chart_labs::heatmap(ui, &mut state.chart),
            Self::Sparkline => chart_labs::sparkline(ui),
            Self::EventChart => chart_labs::event_chart(ui, &mut state.chart),
            Self::LinkedLineChart => chart_labs::linked_line_chart(ui, &mut state.chart),
            Self::Breadcrumb => navigation_labs::breadcrumb(ui, &mut state.navigation),
            Self::OverflowList => navigation_labs::overflow_list(ui, &mut state.navigation),
            Self::NavigationMenu => navigation_labs::navigation_menu(ui, &mut state.navigation),
            Self::ActionRow => navigation_labs::action_row(ui, &mut state.navigation),
            Self::ZoomControl => navigation_labs::zoom_control(ui, &mut state.navigation),
            Self::DragHandle => navigation_labs::drag_handle(ui, &mut state.navigation),
            Self::Trace => navigation_labs::trace(ui, &mut state.navigation),
            Self::ReactionBar => navigation_labs::reaction_bar(ui, &mut state.navigation),
            Self::ListRow => list_labs::list_row(ui, &mut state.list),
            Self::ListView => list_labs::list_view(ui, &mut state.list),
            Self::Card => card_labs::card(ui, &mut state.card),
            Self::CardGrid => card_labs::card_grid(ui, &mut state.card),
            Self::Attribution => attribution_lab::attribution(ui, &mut state.attribution),
            Self::Marker => display_labs::marker(ui),
            Self::Skeleton => display_labs::skeleton(ui, &mut state.display),
            Self::Label => display_labs::label(ui),
            Self::MetaLine => display_labs::meta_line(ui),
            Self::Bubble => display_labs::bubble(ui),
            Self::Message => display_labs::message(ui, &mut state.display),
            Self::ExpandToggle => display_labs::expand_toggle(ui, &mut state.display),
            Self::CopyButton => display_labs::copy_button(ui, &mut state.display),
            Self::SaveStatus => display_labs::save_status(ui, &mut state.display),
            Self::InlineError => display_labs::inline_error(ui, &mut state.display),
            Self::Banner => display_labs::banner(ui, &mut state.display),
            Self::EmptyState => display_labs::empty_state(ui, &mut state.display),
            Self::SectionHeader => display_labs::section_header(ui, &mut state.display),
            Self::Avatar => people_labs::avatar(ui),
            Self::AvatarGroup => people_labs::avatar_group(ui),
            Self::UserIdentity => people_labs::user_identity(ui),
            Self::Steps => people_labs::steps(ui, &mut state.people),
            Self::DescriptionList => people_labs::description_list(ui, &mut state.people),
            Self::RelativeTime => people_labs::relative_time(ui),
            Self::ProseTable => collection_labs::prose_table(ui),
            Self::SegmentedBar => collection_labs::segmented_bar(ui, &mut state.collection),
            Self::Pagination => collection_labs::pagination(ui, &mut state.collection),
            Self::LoadMore => collection_labs::load_more(ui, &mut state.collection),
            Self::Image => collection_labs::image(ui, &mut state.collection),
            Self::TextMatch => collection_labs::text_match(ui, &mut state.collection),
            Self::ScrollRegion => scroll_labs::scroll_region(ui, &mut state.scroll),
            Self::Outline => scroll_labs::outline(ui, &mut state.scroll),
            Self::NavigationRail => scroll_labs::navigation_rail(ui, &mut state.scroll),
            Self::Carousel => scroll_labs::carousel(ui, &mut state.scroll),
            Self::Tree => scroll_labs::tree(ui, &mut state.scroll),
            Self::TransferList => arrange_labs::transfer_list(ui, &mut state.arrange),
            Self::FacetList => arrange_labs::facet_list(ui, &mut state.arrange),
            Self::RelationColumns => arrange_labs::relation_columns(ui, &mut state.arrange),
            Self::StepListEditor => arrange_labs::step_list_editor(ui, &mut state.arrange),
            Self::CharacterGrid => character_labs::character_grid(ui, &mut state.characters),
            Self::EmojiPicker => emoji_labs::emoji_picker(ui, &mut state.emoji),
            Self::QrCode => code_labs::qr_code(ui, &mut state.codes),
            Self::Barcode => code_labs::barcode(ui, &mut state.codes),
            Self::Disclosure => overlay_labs::disclosure(ui, &mut state.overlay),
            Self::Popover => overlay_labs::popover(ui, &mut state.overlay),
            Self::HoverCard => overlay_labs::hover_card(ui, &state.overlay),
            Self::Dialog => overlay_labs::dialog(ui, &mut state.overlay),
            Self::Drawer => overlay_labs::drawer(ui, &mut state.overlay),
            Self::Toast => overlay_labs::toast(ui, &mut state.overlay),
            Self::LoadingOverlay => overlay_labs::loading_overlay(ui, &mut state.overlay),
            Self::Tour => overlay_labs::tour(ui, &mut state.overlay),
            Self::Tokens => tokens(ui),
            Self::Glyphs => crate::glyph_labs::glyphs(ui),
        }
        let events: Vec<&String> = state
            .events
            .iter()
            .chain(state.layout.events())
            .chain(state.fields.events())
            .chain(state.simple_fields.events())
            .chain(state.editing.events())
            .chain(state.forms.events())
            .chain(state.number_field.events())
            .chain(state.navigation.events())
            .chain(state.list.events())
            .chain(state.card.events())
            .chain(state.chart.events())
            .chain(state.display.events())
            .chain(state.people.events())
            .chain(state.scroll.events())
            .chain(state.arrange.events())
            .chain(state.collection.events())
            .chain(state.overlay.events())
            .collect();
        if !events.is_empty() {
            section(
                ui,
                "Events",
                "What the samples reported, newest first.",
                |ui| {
                    for event in events.iter().rev().take(6) {
                        caption(ui, event);
                    }
                },
            );
        }
    }
}

/// What the samples keep between frames.
#[derive(Debug)]
pub struct State {
    events: Vec<String>,
    layout: LayoutState,
    fields: FieldState,
    simple_fields: SimpleFieldState,
    editing: EditingState,
    forms: FormState,
    settings: settings_labs::SettingsState,
    pickers: PickerState,
    files: FileState,
    assets: asset_lab::AssetState,
    data_views: data_view_labs::DataViewState,
    canvas: CanvasState,
    number_field: NumberFieldState,
    navigation: NavigationState,
    list: ListState,
    card: CardState,
    attribution: AttributionState,
    chart: ChartState,
    display: DisplayState,
    people: PeopleState,
    collection: CollectionState,
    scroll: ScrollState,
    arrange: ArrangeState,
    codes: CodeState,
    text: TextState,
    pdf: PdfState,
    code_editor: code_editor_labs::CodeEditorState,
    expression: expression_labs::ExpressionState,
    rich_text: RichTextState,
    conversation: ConversationState,
    characters: CharacterState,
    motion: crate::motion_lab::MotionState,
    emoji: EmojiState,
    overlay: OverlayState,
    pending_until: f64,
    toggles: [bool; 4],
    checks: [bool; 6],
    radio: u8,
    switches: [bool; 4],
    view: u8,
    align: u8,
    density: u8,
    tab: u8,
    tab_small: u8,
    open_tabs: Vec<&'static str>,
    many_tab: usize,
    open_tab: &'static str,
    tab_note: String,
    word_wrap: bool,
    minimap: bool,
    sort: u8,
    fruit: Option<&'static str>,
    zoom: u8,
    progress: f32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            events: Vec::new(),
            layout: LayoutState::default(),
            fields: FieldState::default(),
            simple_fields: SimpleFieldState::default(),
            editing: EditingState::default(),
            forms: FormState::default(),
            settings: settings_labs::SettingsState::default(),
            pickers: PickerState::default(),
            files: FileState::default(),
            assets: asset_lab::AssetState::default(),
            data_views: data_view_labs::DataViewState::default(),
            canvas: CanvasState::default(),
            number_field: NumberFieldState::default(),
            navigation: NavigationState::default(),
            list: ListState::default(),
            card: CardState::default(),
            attribution: AttributionState::default(),
            chart: ChartState::default(),
            display: DisplayState::default(),
            people: PeopleState::default(),
            collection: CollectionState::default(),
            scroll: ScrollState::default(),
            arrange: ArrangeState::default(),
            codes: CodeState::default(),
            text: TextState::default(),
            pdf: PdfState::default(),
            code_editor: code_editor_labs::CodeEditorState::default(),
            expression: expression_labs::ExpressionState::default(),
            rich_text: RichTextState::default(),
            conversation: ConversationState::default(),
            characters: CharacterState::default(),
            motion: crate::motion_lab::MotionState::default(),
            emoji: EmojiState::default(),
            overlay: OverlayState::default(),
            pending_until: 0.0,
            toggles: [true, false, false, true],
            checks: [false, true, false, true, false, true],
            radio: 1,
            switches: [true, false, true, false],
            view: 0,
            align: 1,
            density: 1,
            tab: 0,
            tab_small: 1,
            open_tabs: OPEN_TABS.to_vec(),
            many_tab: 0,
            open_tab: "Drafts",
            tab_note: String::from("Every tab is open."),
            word_wrap: true,
            minimap: false,
            sort: 0,
            fruit: Some("Pear"),
            zoom: 2,
            progress: 0.62,
        }
    }
}

impl State {
    fn log(&mut self, event: impl Into<String>) {
        self.events.push(event.into());
    }
}

fn button(ui: &mut Ui, state: &mut State) {
    section(
        ui,
        "Variants",
        "Secondary is the default; primary marks the one main action of a view.",
        |ui| {
            row(ui, |ui| {
                for variant in Variant::ALL {
                    if ui
                        .add(Button::new(variant.name()).variant(variant))
                        .clicked()
                    {
                        state.log(format!("Clicked {}", variant.name()));
                    }
                }
            });
        },
    );
    section(
        ui,
        "Sizes",
        "xs, sm, md and lg: 20 to 32 pixels tall in the reference stylesheet.",
        |ui| {
            for variant in [Variant::Secondary, Variant::Primary, Variant::Ghost] {
                row(ui, |ui| {
                    for size in Size::ALL {
                        let _ = ui.add(
                            Button::new(format!("{} {}", variant.name(), size.name()))
                                .variant(variant)
                                .size(size)
                                .start_glyph(Glyph::Plus),
                        );
                    }
                });
            }
        },
    );
    section(
        ui,
        "Glyphs",
        "A glyph before or after the label, or an icon-only button named by its tooltip.",
        |ui| {
            row(ui, |ui| {
                let _ = ui.add(Button::new("New file").start_glyph(Glyph::Plus));
                let _ = ui.add(
                    Button::new("Download")
                        .start_glyph(Glyph::ArrowDownTray)
                        .variant(Variant::Primary),
                );
                let _ = ui.add(
                    Button::new("Next")
                        .end_glyph(Glyph::ArrowRight)
                        .variant(Variant::Outline),
                );
                let _ = ui.add(
                    Button::new("Delete")
                        .start_glyph(Glyph::Trash)
                        .variant(Variant::Destructive),
                );
            });
            row(ui, |ui| {
                for size in Size::ALL {
                    let _ =
                        ui.add(Button::icon(Glyph::AdjustmentsHorizontal, "Settings").size(size));
                }
                for size in Size::ALL {
                    let _ = ui.add(
                        Button::icon(Glyph::EllipsisHorizontal, "More actions")
                            .variant(Variant::Ghost)
                            .size(size),
                    );
                }
            });
        },
    );
    section(
        ui,
        "Pending and disabled",
        "Pending keeps the button's size and focus and ignores clicks; click Save to see it.",
        |ui| {
            let now = ui.input(|input| input.time);
            let pending = now < state.pending_until;
            if pending {
                ui.ctx().request_repaint();
            }
            row(ui, |ui| {
                if ui
                    .add(
                        Button::new("Save")
                            .variant(Variant::Primary)
                            .pending(pending),
                    )
                    .clicked()
                {
                    state.pending_until = now + 1.5;
                    state.log("Saving for 1.5 s");
                }
                let _ = ui.add(Button::new("Pending").pending(true));
                let _ = ui.add(Button::icon(Glyph::ArrowPath, "Refresh").pending(true));
                let _ = ui.add(Button::new("Disabled").enabled(false));
                let _ = ui.add(
                    Button::new("Disabled primary")
                        .variant(Variant::Primary)
                        .enabled(false),
                );
            });
        },
    );
    section(
        ui,
        "Toggle buttons",
        "A button that stays pressed while on.",
        |ui| {
            row(ui, |ui| {
                let [bold, italic, underline, pin] = &mut state.toggles;
                let _ = ui.add(ToggleButton::icon(bold, Glyph::Bold, "Bold"));
                let _ = ui.add(ToggleButton::icon(italic, Glyph::Italic, "Italic"));
                let _ = ui.add(ToggleButton::icon(underline, Glyph::Underline, "Underline"));
                let _ = ui.add(
                    ToggleButton::new(pin, "Pinned")
                        .button(|button| button.start_glyph(Glyph::Star)),
                );
            });
        },
    );
    section(
        ui,
        "Groups",
        "Spaced apart, or attached into one strip.",
        |ui| {
            let clicked = ButtonGroup::new()
                .button(Button::new("Cancel"))
                .button(Button::new("Save draft"))
                .button(Button::new("Publish").variant(Variant::Primary))
                .show(ui);
            for (response, name) in clicked.iter().zip(["Cancel", "Save draft", "Publish"]) {
                if response.clicked() {
                    state.log(format!("Clicked {name}"));
                }
            }
            ui.add_space(8.0);
            let _ = ButtonGroup::new()
                .attached(true)
                .button(Button::new("Day"))
                .button(Button::new("Week"))
                .button(Button::new("Month"))
                .show(ui);
            ui.add_space(8.0);
            let _ = ButtonGroup::new()
                .attached(true)
                .button(Button::icon(Glyph::ChevronLeft, "Previous"))
                .button(Button::new("Today"))
                .button(Button::icon(Glyph::ChevronRight, "Next"))
                .show(ui);
        },
    );
    section(ui, "Full width", "", |ui| {
        let _ = ui.add(
            Button::new("Continue")
                .variant(Variant::Primary)
                .full_width(true),
        );
    });
}

fn link(ui: &mut Ui, state: &mut State) {
    section(
        ui,
        "Underline",
        "Hover underlines on hover and focus; none and hover keep a medium weight.",
        |ui| {
            row(ui, |ui| {
                for (underline, name) in [
                    (Underline::Hover, "Underlined on hover"),
                    (Underline::Always, "Always underlined"),
                    (Underline::None, "Never underlined"),
                ] {
                    if ui.add(Link::new(name).underline(underline)).clicked() {
                        state.log(format!("Followed {name}"));
                    }
                }
            });
        },
    );
    section(ui, "Kinds", "", |ui| {
        row(ui, |ui| {
            let _ = ui.add(Link::new("Secondary").secondary(true));
            let _ = ui.add(Link::new("Standalone").standalone(true));
            let _ = ui.add(
                Link::new("Documentation")
                    .external(true)
                    .url("https://www.egui.rs"),
            );
            ui.add_enabled(false, Link::new("Disabled"));
        });
    });
    section(ui, "In running text", "", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.label("Read the ");
            let _ = ui.add(Link::new("release notes"));
            ui.label(" before you update, or ");
            let _ = ui.add(Link::new("ask for help").underline(Underline::Always));
            ui.label(".");
        });
    });
}

fn badge(ui: &mut Ui) {
    section(ui, "Tones and variants", "", |ui| {
        egui::Grid::new("badges")
            .spacing([12.0, 10.0])
            .show(ui, |ui| {
                ui.label("");
                for tone in Tone::ALL {
                    caption(ui, tone.name());
                }
                ui.end_row();
                for variant in BadgeVariant::ALL {
                    caption(ui, variant.name());
                    for tone in Tone::ALL {
                        let _ = ui.add(Badge::new(tone.name()).tone(tone).variant(variant));
                    }
                    ui.end_row();
                }
            });
    });
    section(ui, "Sizes and glyphs", "", |ui| {
        row(ui, |ui| {
            for size in [Size::Sm, Size::Md, Size::Lg] {
                let _ = ui.add(
                    Badge::new(format!("Size {}", size.name()))
                        .size(size)
                        .tone(Tone::Info),
                );
            }
            let _ = ui.add(Badge::new("Passed").glyph(Glyph::Check).tone(Tone::Success));
            let _ = ui.add(
                Badge::new("3 warnings")
                    .glyph(Glyph::WarningTriangle)
                    .tone(Tone::Warning)
                    .variant(BadgeVariant::Solid),
            );
            let _ = ui.add(Badge::new("12").variant(BadgeVariant::Solid));
        });
    });
    section(
        ui,
        "Counts",
        "Count badges: subtle by default, capped with max, n+ with more, and zero shown unless show_zero(false).",
        |ui| {
            row(ui, |ui| {
                for size in [Size::Sm, Size::Md, Size::Lg] {
                    let _ = ui.add(Badge::count(3).size(size));
                }
                let _ = ui.add(Badge::count(7).tone(Tone::Info));
                let _ = ui.add(
                    Badge::count(12)
                        .variant(BadgeVariant::Solid)
                        .tone(Tone::Danger),
                );
                let _ = ui.add(Badge::count(1_250));
                let _ = ui.add(Badge::count(240).max(99));
                let _ = ui.add(Badge::count(40).more(true));
                let _ = ui.add(Badge::count(0));
                caption(ui, "zero hidden:");
                let _ = ui.add(Badge::count(0).show_zero(false));
            });
        },
    );
}

fn checkbox(ui: &mut Ui, state: &mut State) {
    section(ui, "States", "", |ui| {
        row(ui, |ui| {
            let [unchecked, checked, mixed, invalid, disabled, _] = &mut state.checks;
            let _ = ui.add(Checkbox::new(unchecked, "Unchecked"));
            let _ = ui.add(Checkbox::new(checked, "Checked"));
            let _ = ui.add(Checkbox::new(mixed, "Mixed").indeterminate(true));
            let _ = ui.add(Checkbox::new(invalid, "Invalid").invalid(true));
            ui.add_enabled(false, Checkbox::new(disabled, "Disabled"));
        });
    });
    section(ui, "Sizes", "", |ui| {
        row(ui, |ui| {
            for size in Size::ALL {
                let checked = &mut state.checks[5];
                let _ = ui.add(Checkbox::new(checked, format!("Size {}", size.name())).size(size));
            }
        });
    });
    section(
        ui,
        "Radios",
        "Picks one value; a column or a row makes the group.",
        |ui| {
            for (value, label) in [(0, "Every change"), (1, "Daily digest"), (2, "Never")] {
                if ui.add(Radio::new(&mut state.radio, value, label)).changed() {
                    state.events.push(format!("Picked {label}"));
                }
            }
            ui.add_space(6.0);
            row(ui, |ui| {
                for size in Size::ALL {
                    let _ = ui.add(
                        Radio::new(&mut state.radio, 1, format!("Size {}", size.name())).size(size),
                    );
                }
                ui.add_enabled(false, Radio::new(&mut state.radio, 9, "Disabled"));
            });
        },
    );
}

fn switch(ui: &mut Ui, state: &mut State) {
    section(
        ui,
        "Sizes",
        "The size scales the track and thumb too.",
        |ui| {
            row(ui, |ui| {
                for (size, on) in Size::ALL.into_iter().zip(state.switches.iter_mut()) {
                    let _ = ui.add(Switch::new(on, format!("Size {}", size.name())).size(size));
                }
            });
        },
    );
    section(ui, "Settings", "", |ui| {
        if ui
            .add(Switch::new(&mut state.word_wrap, "Wrap long lines"))
            .changed()
        {
            state
                .events
                .push(format!("Wrap long lines: {}", state.word_wrap));
        }
        let _ = ui.add(Switch::new(&mut state.minimap, "Show the minimap"));
        ui.add_enabled(false, Switch::new(&mut state.word_wrap, "Disabled"));
    });
}

fn segmented(ui: &mut Ui, state: &mut State) {
    section(ui, "Sizes", "", |ui| {
        for size in Size::ALL {
            let _ = ui.add(
                SegmentedChoice::new(
                    &mut state.view,
                    [(0, "List"), (1, "Board"), (2, "Calendar")],
                )
                .size(size),
            );
        }
    });
    section(ui, "Equal segments and disabled", "", |ui| {
        let _ = ui.add(
            SegmentedChoice::new(
                &mut state.align,
                [(0, "Left"), (1, "Center"), (2, "Right"), (3, "Justify")],
            )
            .equal(true),
        );
        ui.add_space(6.0);
        ui.add_enabled(
            false,
            SegmentedChoice::new(&mut state.density, [(0, "Compact"), (1, "Comfortable")]),
        );
    });
}

/// The tabs of the reorder and close sample.
const OPEN_TABS: [&str; 6] = ["Start", "Drafts", "Ideas", "Later", "Archive", "Shared"];

fn tabs(ui: &mut Ui, state: &mut State) {
    section(ui, "With a panel", "", |ui| {
        let _ = ui.add(Tabs::new(
            &mut state.tab,
            [
                (0, "Overview"),
                (1, "Activity"),
                (2, "Settings"),
                (3, "Members"),
            ],
        ));
        ui.add_space(8.0);
        let text = [
            "A summary of the project.",
            "Recent changes, newest first.",
            "Names, access and notifications.",
            "Who can see and edit.",
        ];
        ui.label(
            text.get(usize::from(state.tab))
                .copied()
                .unwrap_or_default(),
        );
    });
    section(
        ui,
        "Reorder, close and tab menu",
        "Drag a tab, or Alt+Left and Alt+Right. Close with its mark or Delete; right-click or Shift+F10 for Close, Close others and Close all. Start is pinned.",
        |ui| {
            let tabs: Vec<_> = state.open_tabs.iter().map(|tab| (*tab, *tab)).collect();
            let pinned = state.open_tabs.iter().map(|tab| *tab == "Start").collect();
            let note = &mut state.tab_note;
            let out = Tabs::new(&mut state.open_tab, tabs)
                .reorder(true)
                .closable(true)
                .pinned(pinned)
                .menu(|menu, tab| {
                    if menu.item("Duplicate").clicked() {
                        *note = format!("Duplicate asked for {tab}.");
                    }
                })
                .show(ui);
            if let Some(tab_move) = out.moved {
                let tabs = &mut state.open_tabs;
                if let Some(from) = tabs.iter().position(|tab| *tab == tab_move.key) {
                    let tab = tabs.remove(from);
                    let target = tabs
                        .iter()
                        .position(|other| *other == tab_move.target)
                        .unwrap_or(tabs.len());
                    let at = match tab_move.position {
                        DropPosition::Before => target,
                        DropPosition::After => (target + 1).min(tabs.len()),
                    };
                    tabs.insert(at, tab);
                    state.tab_note = format!(
                        "Moved {} {} {}.",
                        tab_move.key,
                        match tab_move.position {
                            DropPosition::Before => "before",
                            DropPosition::After => "after",
                        },
                        tab_move.target
                    );
                }
            }
            if let Some(removal) = out.removal {
                state.open_tabs.retain(|tab| !removal.keys.contains(tab));
                state.tab_note = format!("{:?}: {}.", removal.kind, removal.keys.join(", "));
            }
            ui.add_space(8.0);
            ui.label(format!("{} is open.", state.open_tab));
            caption(ui, &state.tab_note);
            if ui.add(Button::new("Reopen all")).clicked() {
                state.open_tabs = OPEN_TABS.to_vec();
                state.tab_note = String::from("Every tab is open.");
            }
        },
    );
    section(
        ui,
        "Too many to fit",
        "The tabs scroll sideways by wheel or trackpad; End, Home or a click brings the selected tab into view.",
        |ui| {
            ui.allocate_ui(egui::vec2(320.0, 40.0), |ui| {
                let _ = ui.add(Tabs::new(
                    &mut state.many_tab,
                    (1..=12).map(|index| (index - 1, format!("Chapter {index}"))),
                ));
            });
        },
    );
    section(ui, "Sizes", "", |ui| {
        for size in [Size::Sm, Size::Md, Size::Lg] {
            let _ = ui.add(
                Tabs::new(
                    &mut state.tab_small,
                    [(0, "Code"), (1, "Issues"), (2, "Pull requests")],
                )
                .size(size),
            );
            ui.add_space(4.0);
        }
    });
}

fn tooltips(ui: &mut Ui) {
    section(
        ui,
        "Label and info",
        "Hover a button, or Tab to it.",
        |ui| {
            row(ui, |ui| {
                let _ = ui.add(Button::icon(Glyph::DocumentDuplicate, "Copy"));
                let _hover_me = ui.add(Button::new("Hover me")).tooltip("A short label");
                let info = ui.add(Button::new("Info tooltip"));
                let _ = tooltip_with(
                    info,
                    "Info tooltips are raised cards for longer explanations that wrap over several lines.",
                    TooltipVariant::Info,
                );
            });
        },
    );
}

fn menu_rows(menu: &mut Menu<'_>, state: &mut State) {
    menu.section("Edit");
    let _ = menu.add(
        MenuItem::new("Cut")
            .glyph(Glyph::Scissors)
            .shortcut("Ctrl+X"),
    );
    let _ = menu.add(
        MenuItem::new("Copy")
            .glyph(Glyph::DocumentDuplicate)
            .shortcut("Ctrl+C"),
    );
    let _ = menu.add(
        MenuItem::new("Paste")
            .glyph(Glyph::Clipboard)
            .shortcut("Ctrl+V")
            .enabled(false),
    );
    menu.separator();
    menu.section("View");
    let _ = menu.checkbox(&mut state.word_wrap, "Word wrap");
    let _ = menu.checkbox(&mut state.minimap, "Minimap");
    menu.separator();
    let _ = menu.add(
        MenuItem::new("Share")
            .glyph(Glyph::Link)
            .description("Anyone with the link can view"),
    );
    let _ = menu.add(
        MenuItem::new("Delete")
            .glyph(Glyph::Trash)
            .tone(Tone::Danger)
            .shortcut("Del"),
    );
}

fn menu(ui: &mut Ui, state: &mut State) {
    section(
        ui,
        "Rows",
        "A menu drawn in place: sections, glyphs, shortcuts, checks, a description and a danger row.",
        |ui| {
            row(ui, |ui| {
                Menu::show_inline(ui, Size::Md, |menu| menu_rows(menu, state));
                Menu::show_inline(ui, Size::Sm, |menu| {
                    menu.section("Sort by");
                    for (value, label) in [(0, "Name"), (1, "Date modified"), (2, "Size")] {
                        let _ = menu.radio(&mut state.sort, value, label);
                    }
                    menu.separator();
                    let _ = menu.add(MenuItem::new("Inset row").inset(true).trailing("12"));
                });
            });
        },
    );
}

fn dropdown(ui: &mut Ui, state: &mut State) {
    section(
        ui,
        "Triggers",
        "Click a trigger; the menu closes on a choice, a click outside or Escape.",
        |ui| {
            row(ui, |ui| {
                let (_, picked) = DropdownMenu::new("Edit").show(ui, |menu| {
                    let mut picked = None;
                    for (label, glyph, keys) in [
                        ("Undo", Glyph::ArrowUturnLeft, "Ctrl+Z"),
                        ("Redo", Glyph::ArrowUturnRight, "Ctrl+Y"),
                    ] {
                        if menu
                            .add(MenuItem::new(label).glyph(glyph).shortcut(keys))
                            .clicked()
                        {
                            picked = Some(label);
                        }
                    }
                    menu.separator();
                    if menu
                        .add(MenuItem::new("Select all").inset(true).shortcut("Ctrl+A"))
                        .clicked()
                    {
                        picked = Some("Select all");
                    }
                    picked
                });
                if let Some(Some(label)) = picked {
                    state.log(format!("Chose {label}"));
                }
                let _ = DropdownMenu::from_button(Button::new("Options").variant(Variant::Primary))
                    .show(ui, |menu| menu_rows(menu, state));
                let _ = DropdownMenu::from_button(
                    Button::icon(Glyph::EllipsisHorizontal, "More actions").variant(Variant::Ghost),
                )
                .show(ui, |menu| {
                    let _ = menu.item("Rename");
                    let _ = menu.item("Duplicate");
                    let _ = menu.add(MenuItem::new("Archive").glyph(Glyph::Folder));
                });
            });
        },
    );
    section(
        ui,
        "Submenus and choices",
        "Hover a row with an arrow to open its submenu.",
        |ui| {
            row(ui, |ui| {
                let _ = DropdownMenu::new("View").show(ui, |menu| {
                    let _ = menu.checkbox(&mut state.word_wrap, "Word wrap");
                    let _ = menu.checkbox(&mut state.minimap, "Minimap");
                    menu.separator();
                    let _ = menu.submenu(MenuItem::new("Zoom").inset(true), |menu| {
                        for (value, label) in [(0, "50%"), (1, "75%"), (2, "100%"), (3, "150%")] {
                            let _ = menu.radio(&mut state.zoom, value, label);
                        }
                    });
                    let _ = menu.submenu(MenuItem::new("Go to page").inset(true), |menu| {
                        for page in 1..=60 {
                            if menu.item(format!("Page {page}")).clicked() {
                                state.log(format!("Chose page {page}"));
                            }
                        }
                    });
                    let _ = menu.submenu(MenuItem::new("Sort by").inset(true), |menu| {
                        for (value, label) in [(0, "Name"), (1, "Date modified"), (2, "Size")] {
                            let _ = menu.radio(&mut state.sort, value, label);
                        }
                    });
                });
                for size in [Size::Sm, Size::Lg] {
                    let _ = DropdownMenu::from_button(
                        Button::new(format!("Rows {}", size.name())).size(size),
                    )
                    .size(size)
                    .show(ui, |menu| {
                        let _ = menu.item("First");
                        let _ = menu.item("Second");
                        let _ = menu.item("Third");
                    });
                }
            });
        },
    );
}

fn context(ui: &mut Ui, state: &mut State) {
    section(ui, "Right-click the area", "", |ui| {
        let theme = Theme::of(ui);
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), 140.0),
            egui::Sense::click(),
        );
        ui.painter().rect(
            rect,
            rusty_components::theme::radius(theme.tokens.radius),
            theme.surface(),
            egui::Stroke::new(1.0, theme.border()),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Right-click here",
            theme.font(theme.tokens.font_size_md, Weight::Regular),
            theme.muted(),
        );
        if let Some(Some(label)) = context_menu(&response, |menu| {
            let mut picked = None;
            for (label, glyph) in [("Back", Glyph::ArrowLeft), ("Reload", Glyph::ArrowPath)] {
                if menu.add(MenuItem::new(label).glyph(glyph)).clicked() {
                    picked = Some(label);
                }
            }
            menu.separator();
            let _ = menu.checkbox(&mut state.minimap, "Show the minimap");
            let _ = menu.submenu(MenuItem::new("Share").glyph(Glyph::Link), |menu| {
                let _ = menu.item("Copy link");
                let _ = menu.item("Email");
            });
            menu.separator();
            if menu
                .add(MenuItem::new("Inspect").inset(true).shortcut("F12"))
                .clicked()
            {
                picked = Some("Inspect");
            }
            picked
        }) {
            state.log(format!("Chose {label}"));
        }
    });
}

fn menubar(ui: &mut Ui, state: &mut State) {
    section(
        ui,
        "Application menus",
        "Open one, then hover the others.",
        |ui| {
            let _ = Menubar::new().show(ui, |bar| {
                let _ = bar.menu("File", |menu| {
                    let _ = menu.add(
                        MenuItem::new("New")
                            .glyph(Glyph::Document)
                            .shortcut("Ctrl+N"),
                    );
                    let _ = menu.add(
                        MenuItem::new("Open…")
                            .glyph(Glyph::Folder)
                            .shortcut("Ctrl+O"),
                    );
                    let _ = menu.submenu(MenuItem::new("Open recent").inset(true), |menu| {
                        let _ = menu.item("notes.md");
                        let _ = menu.item("budget.csv");
                    });
                    menu.separator();
                    let _ = menu.add(MenuItem::new("Quit").inset(true).shortcut("Ctrl+Q"));
                });
                let _ = bar.menu("Edit", |menu| {
                    let _ = menu.add(
                        MenuItem::new("Undo")
                            .glyph(Glyph::ArrowUturnLeft)
                            .shortcut("Ctrl+Z"),
                    );
                    let _ = menu.add(
                        MenuItem::new("Redo")
                            .glyph(Glyph::ArrowUturnRight)
                            .shortcut("Ctrl+Y"),
                    );
                });
                let _ = bar.menu("View", |menu| {
                    let _ = menu.checkbox(&mut state.word_wrap, "Word wrap");
                    let _ = menu.checkbox(&mut state.minimap, "Minimap");
                });
                let _ = bar.menu("Help", |menu| {
                    let _ = menu.item("Documentation");
                    let _ = menu.item("About");
                });
            });
        },
    );
}

fn select(ui: &mut Ui, state: &mut State) {
    let fruits = ["Apple", "Banana", "Cherry", "Pear", "Watermelon"];
    section(
        ui,
        "Sizes",
        "The button keeps the widest option's width.",
        |ui| {
            row(ui, |ui| {
                for size in Size::ALL {
                    if ui
                        .add(
                            Select::new(&mut state.fruit, fruits.map(|fruit| (Some(fruit), fruit)))
                                .size(size),
                        )
                        .changed()
                    {
                        state
                            .events
                            .push(format!("Picked {}", state.fruit.unwrap_or("none")));
                    }
                }
            });
        },
    );
    section(ui, "Placeholder and disabled", "", |ui| {
        row(ui, |ui| {
            let mut none: Option<&str> = None;
            let _ = ui.add(
                Select::new(&mut none, fruits.map(|fruit| (Some(fruit), fruit)))
                    .placeholder("Pick a fruit"),
            );
            ui.add_enabled(
                false,
                Select::new(&mut state.fruit, fruits.map(|fruit| (Some(fruit), fruit))),
            );
        });
    });
}

fn progress(ui: &mut Ui, state: &mut State) {
    section(
        ui,
        "Spinner",
        "Two eased turns per cycle while the arc grows and shrinks; the last one is still.",
        |ui| {
            row(ui, |ui| {
                let theme = Theme::of(ui);
                for size in [12.0, 14.0, 16.0, 20.0, 32.0] {
                    ui.add(Spinner::new().size(size));
                }
                ui.add(Spinner::new().size(20.0).color(theme.accent_ink()));
                ui.add(Spinner::new().size(20.0).still(true));
            });
        },
    );
    section(ui, "Progress bars", "", |ui| {
        ui.add(egui::Slider::new(&mut state.progress, 0.0..=1.0).text("Value"));
        ui.add_space(6.0);
        ui.add(ProgressBar::new(state.progress).label("Uploading"));
        ui.add_space(8.0);
        ui.add(ProgressBar::new(1.0).label("Complete"));
        ui.add_space(8.0);
        ui.add(
            ProgressBar::new(0.6)
                .label("Percentage hidden")
                .show_value(false),
        );
        ui.add_space(8.0);
        ui.add(ProgressBar::indeterminate().label("Preparing"));
        ui.add_space(8.0);
        for (tone, size) in [(Tone::Warning, Size::Sm), (Tone::Danger, Size::Lg)] {
            ui.add(ProgressBar::new(0.4).tone(tone).size(size));
            ui.add_space(8.0);
        }
    });
}

fn shortcut(ui: &mut Ui) {
    section(ui, "Keycaps and text", "", |ui| {
        row(ui, |ui| {
            ui.add(Shortcut::new(["Ctrl", "K"]).keycaps(true));
            ui.add(Shortcut::new(["Ctrl", "Shift", "P"]).keycaps(true));
            ui.add(Shortcut::new(["Esc"]).keycaps(true));
            ui.add(Shortcut::new(["Ctrl", "S"]));
        });
    });
}

fn separator(ui: &mut Ui) {
    section(ui, "Horizontal and vertical", "", |ui| {
        ui.label("Above");
        ui.add(Separator::horizontal());
        ui.label("Below");
        ui.add(Separator::horizontal().label("or"));
        ui.horizontal(|ui| {
            ui.label("Left");
            ui.add(Separator::vertical());
            ui.label("Middle");
            ui.add(Separator::vertical());
            ui.label("Right");
        });
    });
}

fn swatch(ui: &mut Ui, name: &str, color: egui::Color32) {
    let theme = Theme::of(ui);
    ui.vertical(|ui| {
        ui.set_width(96.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(96.0, 40.0), egui::Sense::hover());
        ui.painter().rect(
            rect,
            rusty_components::theme::radius(theme.tokens.radius),
            color,
            egui::Stroke::new(1.0, theme.border()),
            egui::StrokeKind::Inside,
        );
        caption(ui, name);
    });
}

/// Swatches in rows of eight, which fit the stage at the labs' width.
fn swatches(ui: &mut Ui, colors: &[(&str, egui::Color32)]) {
    for chunk in colors.chunks(8) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for (name, color) in chunk {
                swatch(ui, name, *color);
            }
        });
        ui.add_space(6.0);
    }
}

fn tokens(ui: &mut Ui) {
    let theme = Theme::of(ui);
    let t = theme.tokens;
    let source = format!(
        "From ui-components@{}.",
        rusty_components::theme::SOURCE_COMMIT
            .get(..7)
            .unwrap_or_default()
    );
    section(ui, "Surfaces and text", &source, |ui| {
        swatches(
            ui,
            &[
                ("text", t.text),
                ("muted", t.muted),
                ("canvas", t.canvas),
                ("surface", t.surface),
                ("raised", t.raised),
                ("border", t.border),
                ("border-strong", t.border_strong),
                ("hover", t.hover),
                ("pressed", t.pressed),
                ("selected", t.selected),
            ]
            .map(|(name, color)| (name, color.color())),
        );
    });
    section(ui, "Accent and tones", "", |ui| {
        swatches(
            ui,
            &[
                ("accent", t.accent),
                ("accent-ink", t.accent_ink),
                ("on-fill", t.on_fill),
                ("focus", t.focus),
                ("info", t.info),
                ("success", t.success),
                ("success-fill", t.success_fill),
                ("warning", t.warning),
                ("warning-fill", t.warning_fill),
                ("danger", t.danger),
                ("danger-fill", t.danger_fill),
            ]
            .map(|(name, color)| (name, color.color())),
        );
    });
    section(ui, "Categories", "", |ui| {
        let names: Vec<String> = (0..12)
            .map(|index| format!("category-{index}-fill"))
            .collect();
        let colors = [
            t.category_0_fill,
            t.category_1_fill,
            t.category_2_fill,
            t.category_3_fill,
            t.category_4_fill,
            t.category_5_fill,
            t.category_6_fill,
            t.category_7_fill,
            t.category_8_fill,
            t.category_9_fill,
            t.category_10_fill,
            t.category_11_fill,
        ];
        let pairs: Vec<(&str, egui::Color32)> = names
            .iter()
            .map(String::as_str)
            .zip(colors.map(rusty_components::theme::Rgba8::color))
            .collect();
        swatches(ui, &pairs);
    });
    section(
        ui,
        "Type scale",
        "Geist, with Geist Mono for code and keys.",
        |ui| {
            for (name, size) in [
                ("2xs", t.font_size_2xs),
                ("xs", t.font_size_xs),
                ("sm", t.font_size_sm),
                ("md", t.font_size_md),
                ("base", t.font_size),
                ("lg", t.font_size_lg),
                ("xl", t.font_size_xl),
                ("2xl", t.font_size_2xl),
            ] {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [60.0, 18.0],
                        egui::Label::new(RichText::new(name).color(theme.muted())),
                    );
                    ui.label(
                        RichText::new(format!("The quick brown fox · {size:.1}px"))
                            .font(theme.font(size, Weight::Regular)),
                    );
                });
            }
            ui.label(
                RichText::new("Medium 500 · Strong 600")
                    .font(theme.font(t.font_size, Weight::Medium)),
            );
            ui.label(RichText::new("let mono = \"Geist Mono\";").font(theme.mono(t.font_size_md)));
        },
    );
    section(ui, "Control heights and radii", "", |ui| {
        row(ui, |ui| {
            for size in Size::ALL {
                let height = size.control_height(t);
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(72.0, height), egui::Sense::hover());
                ui.painter().rect(
                    rect,
                    rusty_components::theme::radius(t.radius),
                    theme.surface(),
                    egui::Stroke::new(1.0, theme.border()),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("{} {height}", size.name()),
                    theme.font(t.font_size_xs, Weight::Regular),
                    theme.muted(),
                );
            }
        });
        row(ui, |ui| {
            for (name, radius) in [
                ("xs", t.radius_xs),
                ("sm", t.radius_sm),
                ("base", t.radius),
                ("lg", t.radius_lg),
                ("xl", t.radius_xl),
            ] {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(72.0, 48.0), egui::Sense::hover());
                ui.painter().rect(
                    rect,
                    rusty_components::theme::radius(radius),
                    theme.surface(),
                    egui::Stroke::new(1.0, theme.border_strong()),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("{name} {radius}"),
                    theme.font(t.font_size_xs, Weight::Regular),
                    theme.muted(),
                );
            }
        });
    });
}
