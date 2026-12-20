//! The categories of the lab picker: ui-components' lab index tiers and groups
//! (`scripts/lib/labs.mjs` `LAB_TIERS` there), each lab in the group its ui-components lab names
//! (RC-LABS-1.4).

use crate::labs::Lab;

/// A group of labs, in the order of ui-components' lab index: its tiers from the simplest up,
/// each with its groups in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LabGroup {
    /// Foundations: setup.
    Setup,
    /// Foundations: layout.
    Layout,
    /// Primitives: display.
    Display,
    /// Primitives: rendered content.
    RenderedContent,
    /// Primitives: people.
    People,
    /// Primitives: feedback and status.
    FeedbackAndStatus,
    /// Primitives: actions.
    Actions,
    /// Primitives: inputs.
    Inputs,
    /// Primitives: navigation.
    Navigation,
    /// Primitives: overlays.
    Overlays,
    /// Fields: the field base.
    Base,
    /// Fields: text and numbers.
    TextAndNumbers,
    /// Fields: dates.
    Dates,
    /// Fields: choice.
    Choice,
    /// Fields: rich values.
    RichValues,
    /// Assemblies: collections.
    Collections,
    /// Assemblies: records and properties.
    RecordsAndProperties,
    /// Assemblies: search and filtering.
    SearchAndFiltering,
    /// Assemblies: editing tools.
    EditingTools,
    /// Assemblies: collaboration.
    Collaboration,
    /// Assemblies: app structure.
    AppStructure,
    /// Widgets: media and pickers.
    MediaAndPickers,
    /// Widgets: charts and diagrams.
    ChartsAndDiagrams,
    /// Widgets: planning.
    Planning,
    /// Widgets: documents and code.
    DocumentsAndCode,
    /// Widgets: conversations.
    Conversations,
}

impl LabGroup {
    /// Every group, in the index's order.
    pub const ALL: &'static [Self] = &[
        Self::Setup,
        Self::Layout,
        Self::Display,
        Self::RenderedContent,
        Self::People,
        Self::FeedbackAndStatus,
        Self::Actions,
        Self::Inputs,
        Self::Navigation,
        Self::Overlays,
        Self::Base,
        Self::TextAndNumbers,
        Self::Dates,
        Self::Choice,
        Self::RichValues,
        Self::Collections,
        Self::RecordsAndProperties,
        Self::SearchAndFiltering,
        Self::EditingTools,
        Self::Collaboration,
        Self::AppStructure,
        Self::MediaAndPickers,
        Self::ChartsAndDiagrams,
        Self::Planning,
        Self::DocumentsAndCode,
        Self::Conversations,
    ];

    /// The group's heading.
    pub fn title(self) -> &'static str {
        match self {
            Self::Setup => "Setup",
            Self::Layout => "Layout",
            Self::Display => "Display",
            Self::RenderedContent => "Rendered content",
            Self::People => "People",
            Self::FeedbackAndStatus => "Feedback and status",
            Self::Actions => "Actions",
            Self::Inputs => "Inputs",
            Self::Navigation => "Navigation",
            Self::Overlays => "Overlays",
            Self::Base => "Base",
            Self::TextAndNumbers => "Text and numbers",
            Self::Dates => "Dates",
            Self::Choice => "Choice",
            Self::RichValues => "Rich values",
            Self::Collections => "Collections",
            Self::RecordsAndProperties => "Records and properties",
            Self::SearchAndFiltering => "Search and filtering",
            Self::EditingTools => "Editing tools",
            Self::Collaboration => "Collaboration",
            Self::AppStructure => "App structure",
            Self::MediaAndPickers => "Media and pickers",
            Self::ChartsAndDiagrams => "Charts and diagrams",
            Self::Planning => "Planning",
            Self::DocumentsAndCode => "Documents and code",
            Self::Conversations => "Conversations",
        }
    }

    /// The tier the group belongs to.
    pub fn tier(self) -> &'static str {
        match self {
            Self::Setup | Self::Layout => "Foundations",
            Self::Display
            | Self::RenderedContent
            | Self::People
            | Self::FeedbackAndStatus
            | Self::Actions
            | Self::Inputs
            | Self::Navigation
            | Self::Overlays => "Primitives",
            Self::Base | Self::TextAndNumbers | Self::Dates | Self::Choice | Self::RichValues => {
                "Fields"
            }
            Self::Collections
            | Self::RecordsAndProperties
            | Self::SearchAndFiltering
            | Self::EditingTools
            | Self::Collaboration
            | Self::AppStructure => "Assemblies",
            Self::MediaAndPickers
            | Self::ChartsAndDiagrams
            | Self::Planning
            | Self::DocumentsAndCode
            | Self::Conversations => "Widgets",
        }
    }

    /// The group's labs, by title.
    pub fn labs(self) -> Vec<Lab> {
        let mut labs: Vec<Lab> = Lab::ALL
            .iter()
            .copied()
            .filter(|lab| lab.group() == self)
            .collect();
        labs.sort_by_key(|lab| lab.title().to_lowercase());
        labs
    }
}

impl Lab {
    /// The group the lab is listed under: its ui-components lab's, or for a lab ui-components
    /// has no page of its own for, the group of the widget it shows.
    pub fn group(self) -> LabGroup {
        match self {
            Self::Button
            | Self::Link
            | Self::SegmentedChoice
            | Self::DropdownMenu
            | Self::ToolbarRow
            | Self::ActionRow
            | Self::ZoomControl
            | Self::ExpandToggle
            | Self::CopyButton
            | Self::LoadMore => LabGroup::Actions,
            Self::Badge
            | Self::ColorSwatch
            | Self::Shortcut
            | Self::Card
            | Self::Attribution
            | Self::Label
            | Self::MetaLine
            | Self::SectionHeader
            | Self::DescriptionList
            | Self::RelativeTime
            | Self::ProseTable
            | Self::Image => LabGroup::Display,
            Self::Checkbox
            | Self::Switch
            | Self::Select
            | Self::Input
            | Self::Textarea
            | Self::InputGroup
            | Self::SearchField
            | Self::Combobox
            | Self::FileUpload
            | Self::GridSizePicker
            | Self::CompletionList => LabGroup::Inputs,
            Self::Tabs | Self::Breadcrumb | Self::Steps | Self::Pagination | Self::Disclosure => {
                LabGroup::Navigation
            }
            Self::Tooltip
            | Self::Menu
            | Self::ContextMenu
            | Self::Menubar
            | Self::FloatingToolbar
            | Self::Popover
            | Self::HoverCard
            | Self::Dialog
            | Self::Drawer => LabGroup::Overlays,
            Self::TextField
            | Self::InlineTextField
            | Self::PinInput
            | Self::MaskedTextField
            | Self::TagsInput
            | Self::ExpressionField
            | Self::MathPreview
            | Self::NumberField => LabGroup::TextAndNumbers,
            Self::ComboboxField
            | Self::SelectField
            | Self::SelectTreeField
            | Self::TimeZoneField
            | Self::ColorField
            | Self::CascaderField
            | Self::BooleanField
            | Self::ChoiceGroup
            | Self::RatingField => LabGroup::Choice,
            Self::DateTimeField
            | Self::MultiDateField
            | Self::RelativeDateField
            | Self::PeriodField => LabGroup::Dates,
            Self::PeoplePicker | Self::FilterBar | Self::ConditionBuilder => {
                LabGroup::SearchAndFiltering
            }
            Self::FileField | Self::SignaturePad | Self::CodeEditor | Self::RichTextEditor => {
                LabGroup::RichValues
            }
            Self::AssetPicker
            | Self::ImageHotspots
            | Self::MediaViewer
            | Self::Carousel
            | Self::CharacterGrid
            | Self::EmojiPicker => LabGroup::MediaAndPickers,
            Self::Timeline | Self::CalendarView | Self::Board | Self::DashboardGrid => {
                LabGroup::Planning
            }
            Self::RelationMatrix
            | Self::DiagramCanvas
            | Self::StateMachineView
            | Self::Chart
            | Self::CalendarHeatmap
            | Self::Sparkline
            | Self::EventChart
            | Self::LinkedLineChart
            | Self::RelationColumns => LabGroup::ChartsAndDiagrams,
            Self::Table
            | Self::TableRows
            | Self::PivotTable
            | Self::TagGroup
            | Self::DragHandle
            | Self::ListRow
            | Self::ListView
            | Self::CardGrid
            | Self::Tree
            | Self::TransferList
            | Self::FacetList => LabGroup::Collections,
            Self::AnnotationLayer
            | Self::PdfViewer
            | Self::TextDiff
            | Self::TreeCompare
            | Self::MergeView
            | Self::RedlineCompare => LabGroup::DocumentsAndCode,
            Self::InlineEdit
            | Self::PropertyPanel
            | Self::SettingsDialog
            | Self::FourSidePropertyStrip => LabGroup::RecordsAndProperties,
            Self::FindBar
            | Self::SearchPane
            | Self::ProblemList
            | Self::FormLayout
            | Self::StepListEditor => LabGroup::EditingTools,
            Self::Form => LabGroup::Base,
            Self::Wizard
            | Self::CommandPalette
            | Self::DockPanel
            | Self::NavigationMenu
            | Self::Outline
            | Self::NavigationRail
            | Self::Tour => LabGroup::AppStructure,
            Self::Questionnaire
            | Self::Attachment
            | Self::ChatTranscript
            | Self::MessageScroller
            | Self::MessageComposer
            | Self::ChatActivity
            | Self::ChatToolCall
            | Self::ChatParts
            | Self::ChatQuestion
            | Self::ChatMessageActions
            | Self::ChatModelPicker
            | Self::ChatStream
            | Self::ChatController
            | Self::ChatReplyScroll
            | Self::Chat
            | Self::ChatList
            | Self::Trace
            | Self::Marker
            | Self::Bubble
            | Self::Message => LabGroup::Conversations,
            Self::CodeBlock | Self::Markdown | Self::QrCode | Self::Barcode => {
                LabGroup::RenderedContent
            }
            Self::CommentComposer | Self::CommentThread | Self::ReactionBar => {
                LabGroup::Collaboration
            }
            Self::Progress
            | Self::Skeleton
            | Self::SaveStatus
            | Self::InlineError
            | Self::Banner
            | Self::EmptyState
            | Self::SegmentedBar
            | Self::Toast
            | Self::LoadingOverlay => LabGroup::FeedbackAndStatus,
            Self::Separator
            | Self::Layout
            | Self::SplitView
            | Self::SplitTabs
            | Self::OverflowList
            | Self::ScrollRegion => LabGroup::Layout,
            Self::Avatar | Self::AvatarGroup | Self::UserIdentity => LabGroup::People,
            Self::TextMatch | Self::Tokens | Self::Glyphs | Self::Motion => LabGroup::Setup,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::LabGroup;
    use crate::labs::Lab;

    // RC-LABS-1.4: every lab sits in one group, and the groups follow ui-components' lab index.
    #[test]
    fn every_lab_is_listed_under_one_group() {
        let listed: Vec<Lab> = LabGroup::ALL
            .iter()
            .flat_map(|group| group.labs())
            .collect();
        assert_eq!(listed.len(), Lab::ALL.len());
        for lab in Lab::ALL {
            assert_eq!(listed.iter().filter(|other| *other == lab).count(), 1);
        }
        assert!(LabGroup::ALL.iter().all(|group| !group.labs().is_empty()));
        let tiers: Vec<&str> = LabGroup::ALL.iter().map(|group| group.tier()).collect();
        let mut order = tiers.clone();
        order.dedup();
        assert_eq!(
            order,
            [
                "Foundations",
                "Primitives",
                "Fields",
                "Assemblies",
                "Widgets"
            ]
        );
        assert_eq!(Lab::Button.group().title(), "Actions");
        assert_eq!(Lab::LinkedLineChart.group().title(), "Charts and diagrams");
        let charts: Vec<&str> = LabGroup::ChartsAndDiagrams
            .labs()
            .iter()
            .map(|lab| lab.title())
            .collect();
        let mut sorted = charts.clone();
        sorted.sort_by_key(|title| title.to_lowercase());
        assert_eq!(charts, sorted);
    }
}
