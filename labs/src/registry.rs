//! Every lab, declared once: the picker, the command line, the web's `?lab=` and the tools
//! (`tools/showcase.mjs` reads this file) all follow from the list.

use egui::Ui;

use crate::lab_groups::LabGroup;
use crate::labs::State;
use crate::{
    arrange_labs, asset_lab, attribution_lab, canvas_labs, card_labs, character_labs, chart_labs,
    chat_approval_lab, chat_controller_lab, chat_reply_scroll_lab, chat_seen_lab, chat_voice_lab,
    code_editor_labs, code_labs, collection_labs, conversation_labs, data_view_labs, display_labs,
    editing_labs, emoji_labs, expression_labs, field_labs, file_labs, form_labs, git_graph_lab,
    glyph_labs, labs, layout_labs, list_labs, measured_list_lab, motion_lab, navigation_labs,
    number_field_lab, overlay_labs, pdf_labs, people_labs, picker_labs, rich_text_labs,
    scroll_labs, settings_labs, simple_field_labs, text_labs, view_overlay_lab, voice_orb_lab,
};

/// Declares the labs: for each its variant, id, title, picker group and drawing, then one line on
/// what it shows.
macro_rules! labs {
    (|$ui:ident, $state:ident| $(
        $(#[$attribute:meta])*
        $lab:ident $id:literal $title:literal $group:ident $draw:expr,
            $description:literal;
    )+) => {
        /// One lab.
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
        pub enum Lab {
            $(#[doc = $description] $(#[$attribute])* $lab,)+
        }

        impl Lab {
            /// Every lab, in the picker's order.
            pub const ALL: &'static [Self] = &[$(Self::$lab),+];

            /// The lab's id: its command-line name and its `?lab=` value.
            pub fn id(self) -> &'static str {
                match self {
                    $(Self::$lab => $id,)+
                }
            }

            /// The lab named `id`.
            pub fn from_id(id: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|lab| lab.id() == id)
            }

            /// The lab's title.
            pub fn title(self) -> &'static str {
                match self {
                    $(Self::$lab => $title,)+
                }
            }

            /// One line on what the lab shows.
            pub fn description(self) -> &'static str {
                match self {
                    $(Self::$lab => $description,)+
                }
            }

            /// The group the lab is listed under: its ui-components lab's, or for a lab
            /// ui-components has no page of its own for, the group of the widget it shows.
            pub fn group(self) -> LabGroup {
                match self {
                    $(Self::$lab => LabGroup::$group,)+
                }
            }

            /// Draws the lab's samples.
            pub fn draw(self, $ui: &mut Ui, $state: &mut State) {
                match self {
                    $(Self::$lab => $draw,)+
                }
            }
        }
    };
}

labs! {
    |ui, state|

    #[default]
    Button "button" "Button" Actions labs::button(ui, &mut state.basic),
        "Labelled and icon-only commands, visual variants, sizes, pending states, toggles and groups.";

    Link "link" "Link" Actions labs::link(ui),
        "Inline and standalone links, underline modes and links that leave the app.";

    Badge "badge" "Badge" Display labs::badge(ui),
        "Short statuses and counts in every tone, variant and size.";

    Checkbox "checkbox" "Checkbox and radio" Inputs labs::checkbox(ui, &mut state.basic),
        "Checkboxes with mixed and invalid states, and radios picking one value.";

    Switch "switch" "Switch" Inputs labs::switch(ui, &mut state.basic),
        "On and off settings at every size.";

    SegmentedChoice "segmented-choice" "Segmented choice" Actions labs::segmented(ui, &mut state.basic),
        "One value picked from a few, in one frame; arrow keys move the choice.";

    Tabs "tabs" "Tabs" Navigation labs::tabs(ui, &mut state.basic),
        "A row of tabs over the selected tab's panel.";

    Motion "motion" "Motion" Setup motion_lab::motion(ui, &mut state.motion),
        "Transitions and loops: sliding indicators, hover fades, turning chevrons, entrances, panels, fills and loops, with reduced motion.";

    Tooltip "tooltip" "Tooltip" Overlays labs::tooltips(ui),
        "Short labels on hover or keyboard focus, and longer info tooltips.";

    Menu "menu" "Menu" Overlays labs::menu(ui, &mut state.basic),
        "Menu rows drawn in place: glyphs, shortcuts, checks, descriptions and sections.";

    DropdownMenu "dropdown-menu" "Dropdown menu" Actions labs::dropdown(ui, &mut state.basic),
        "Menus opened from a button, with checkable rows and submenus.";

    ContextMenu "context-menu" "Context menu" Overlays labs::context(ui, &mut state.basic),
        "Menus opened with a right click at the pointer.";

    Menubar "menubar" "Menubar" Overlays labs::menubar(ui, &mut state.basic),
        "A row of menus; hovering another title while one is open switches to it.";

    Select "select" "Select" Inputs labs::select(ui, &mut state.basic),
        "A dropdown that picks one option, with a check on the current one.";

    Input "input" "Input" Inputs field_labs::input(ui, &mut state.fields),
        "A plain framed text input: states and sizes.";

    TextField "text-field" "Text field" TextAndNumbers field_labs::text_field(ui, &mut state.fields),
        "Labelled free text: commit on Enter or leaving, Escape to revert, rules, masked text, adornments and layouts.";

    Textarea "textarea" "Textarea" Inputs simple_field_labs::textarea(ui, &mut state.simple_fields),
        "A framed multiline input: states, rows and scrolling.";

    InputGroup "input-group" "Input group" Inputs simple_field_labs::input_group(ui, &mut state.simple_fields),
        "Text and buttons along an input's or a textarea's edges, framed as one control.";

    InlineTextField "inline-text-field" "Inline text field" TextAndNumbers simple_field_labs::inline_text_field(ui, &mut state.simple_fields),
        "Short text edited where it is read: Enter and leaving commit, Escape cancels.";

    SearchField "search-field" "Search field" Inputs simple_field_labs::search_field(ui, &mut state.simple_fields),
        "Query boxes with a search glyph, a busy indicator and a clear button, in four sizes.";

    Combobox "combobox" "Combobox" Inputs picker_labs::combobox(ui, &mut state.pickers),
        "A text input with a list of suggestions: filtering, sections, chips for several values, adding options and inline completion.";

    ComboboxField "combobox-field" "Combobox field" Choice picker_labs::combobox_field(ui, &mut state.pickers),
        "A combobox with the field's label, description, validation and dirty state.";

    SelectField "select-field" "Select field" Choice picker_labs::select_field(ui, &mut state.pickers),
        "A field that picks one or several options from a list, with search, chips, a limit and the field states.";

    SelectTreeField "select-tree-field" "Tree select field" Choice picker_labs::select_tree_field(ui, &mut state.pickers),
        "A select field that chooses among nested nodes, with search, paths and propagation through branches.";

    DateTimeField "date-time-field" "Date time field" Dates picker_labs::date_time_field(ui, &mut state.pickers),
        "Dates, times, dates and times and ranges of dates, typed into segments or picked in a calendar.";

    MultiDateField "multi-date-field" "Multi date field" Dates picker_labs::multi_date_field(ui, &mut state.pickers),
        "A set of independent dates picked in an inline calendar, shown as removable tags.";

    RelativeDateField "relative-date-field" "Relative date field" Dates picker_labs::relative_date_field(ui, &mut state.pickers),
        "Dates set from presets that read relative to now, such as Tomorrow or Last 7 days, with an optional calendar.";

    PeriodField "period-field" "Period field" Dates picker_labs::period_field(ui, &mut state.pickers),
        "A calendar month or a year chosen from a page of twelve.";

    TimeZoneField "time-zone-field" "Time zone field" Choice picker_labs::time_zone_field(ui, &mut state.pickers),
        "An IANA time zone chosen from a searchable list, each zone with its offset from UTC.";

    ColorField "color-field" "Color field" Choice picker_labs::color_field(ui, &mut state.pickers),
        "A color picked from an area, sliders, inputs and swatches, or typed in any CSS form.";

    CascaderField "cascader-field" "Cascader field" Choice picker_labs::cascader_field(ui, &mut state.pickers),
        "One leaf of a hierarchy chosen through adjacent panels, one per level.";

    PeoplePicker "people-picker" "People picker" SearchAndFiltering picker_labs::people_picker(ui, &mut state.pickers),
        "One person or several, searched by name, with the current user and recent people first.";

    FileUpload "file-upload" "File upload" Inputs file_labs::file_upload(ui, &mut state.files),
        "Files chosen or dropped, checked against types and limits, listed with their uploads.";

    FileField "file-field" "File field" RichValues file_labs::file_field(ui, &mut state.files),
        "A field of stored files: uploads, download links, added and removed files.";

    SignaturePad "signature-pad" "Signature pad" RichValues file_labs::signature_pad(ui, &mut state.files),
        "A signature drawn with the pointer, typed as a name, or given as an image.";

    AssetPicker "asset-picker" "Asset picker" MediaAndPickers asset_lab::asset_picker(ui, &mut state.assets),
        "Browse and search pictures as thumbnails, then insert one.";

    Timeline "timeline" "Timeline" Planning data_view_labs::timeline(ui, &mut state.data_views),
        "Rows of bars and milestones over time, with dependencies, moves and resizes.";

    CalendarView "calendar-view" "Calendar view" Planning data_view_labs::calendar_view(ui, &mut state.data_views),
        "Events on a month, week or day grid or in an agenda, moved by drag and keys.";

    Board "board" "Board" Planning data_view_labs::board(ui, &mut state.data_views),
        "Cards in columns and lanes, counted against limits and moved by drag and keys.";

    DashboardGrid "dashboard-grid" "Dashboard grid" Planning data_view_labs::dashboard_grid(ui, &mut state.data_views),
        "Tiles on a column grid, moved and resized by drag and keys, reflowed when narrow.";

    RelationMatrix "relation-matrix" "Relation matrix" ChartsAndDiagrams data_view_labs::relation_matrix(ui, &mut state.data_views),
        "Rows against columns with a mark per relation, coverage counts and cell actions.";

    Table "table" "Table" Collections data_view_labs::table(ui, &mut state.data_views),
        "Records in columns, sorted, searched, selected, resized, paged and windowed.";

    TableRows "table-rows" "Table rows" Collections data_view_labs::table_rows(ui, &mut state.data_views),
        "A table's rows grouped under headings, pinned to its edges and revealed by key.";

    PivotTable "pivot-table" "Pivot table" Collections data_view_labs::pivot_table(ui, &mut state.data_views),
        "Records summarized by row and column fields, with totals, nested groups and sorts.";

    AnnotationLayer "annotation-layer" "Annotation layer" DocumentsAndCode canvas_labs::annotation_layer(ui, &mut state.canvas),
        "Highlight marks over anchored content with comment cards stacked in a margin.";

    DiagramCanvas "diagram-canvas" "Diagram canvas" ChartsAndDiagrams canvas_labs::diagram_canvas(ui, &mut state.canvas),
        "Nodes joined by edges on a pannable, zoomable surface, editable, with an outline view.";

    StateMachineView "state-machine-view" "State machine view" ChartsAndDiagrams canvas_labs::state_machine_view(ui, &mut state.canvas),
        "States and transitions laid out in layers on a diagram canvas, with initial, final and current states.";

    BooleanField "boolean-field" "Boolean field" Choice simple_field_labs::boolean_field(ui, &mut state.simple_fields),
        "A true-or-false value as a checkbox, switch, segments, dropdown or toggle button.";

    ChoiceGroup "choice-group" "Choice group" Choice simple_field_labs::choice_group(ui, &mut state.simple_fields),
        "Radios picking one value and checkboxes picking several, with descriptions and select all.";

    RatingField "rating-field" "Rating field" Choice simple_field_labs::rating_field(ui, &mut state.simple_fields),
        "Rating with stars in whole or half steps, and scores shown as filled glyphs.";

    PinInput "pin-input" "Pin input" TextAndNumbers simple_field_labs::pin_input(ui, &mut state.simple_fields),
        "A short code with one cell per character: typing advances, paste fills, completion commits.";

    MaskedTextField "masked-text-field" "Masked text field" TextAndNumbers simple_field_labs::masked_text_field(ui, &mut state.simple_fields),
        "Phone numbers and codes typed through a fixed mask, kept as their raw characters.";

    ColorSwatch "color-swatch" "Color swatch" Display simple_field_labs::color_swatch(ui, &mut state.simple_fields),
        "Colors named for assistive technology, a swatch list to pick from and color buttons.";

    GridSizePicker "grid-size-picker" "Grid size picker" Inputs simple_field_labs::grid_size_picker(ui, &mut state.simple_fields),
        "Rows and columns chosen from a growing grid of cells.";

    InlineEdit "inline-edit" "Inline edit" RecordsAndProperties editing_labs::inline_edit(ui, &mut state.editing),
        "A value read in place that opens its editor, saves and cancels.";

    TagGroup "tag-group" "Tag group" Collections editing_labs::tag_group(ui, &mut state.editing),
        "Tags with one tab stop, removal by key or button, and selection.";

    TagsInput "tags-input" "Tags input" TextAndNumbers editing_labs::tags_input(ui, &mut state.editing),
        "Free-text values typed, pasted or edited as tags, with duplicates refused.";

    FindBar "find-bar" "Find bar" EditingTools form_labs::find_bar(ui, &mut state.forms),
        "A find row: the count, previous and next match, options, replace and close.";

    SearchPane "search-pane" "Search pane" EditingTools form_labs::search_pane(ui, &mut state.forms),
        "A find row over a document with its results as one-line snippets.";

    Form "form" "Form" Base form_labs::form(ui, &mut state.forms),
        "Fields validated together when the form is submitted.";

    ProblemList "problem-list" "Problem list" EditingTools form_labs::problem_list(ui),
        "A summary of problems, each leading to its field.";

    FormLayout "form-layout" "Form layout" EditingTools form_labs::form_layout(ui, &mut state.forms),
        "A nested layout of sections, rows and grids, and the designer that edits it.";

    PropertyPanel "property-panel" "Property panel" RecordsAndProperties form_labs::property_panel(ui, &mut state.forms),
        "The labelled settings of one subject in sections, groups and cards, filtered by a query.";

    SettingsDialog "settings-dialog" "Settings dialog" RecordsAndProperties settings_labs::settings_dialog(ui, &mut state.settings),
        "Settings in a dialog or a view: a searchable tree of sections beside pages of label and control rows.";

    FourSidePropertyStrip "four-side-property-strip" "Four-side property strip" RecordsAndProperties form_labs::four_side_property_strip(ui, &mut state.forms),
        "A value for each side of a box, with sides linked by pair or all four.";

    Wizard "wizard" "Wizard" AppStructure form_labs::wizard(ui, &mut state.forms),
        "A task in steps, each checked before the next, with Back, Skip and Finish.";

    Questionnaire "questionnaire" "Questionnaire" Conversations form_labs::questionnaire(ui, &mut state.forms),
        "A few questions with choices or a line of text, one at a time or all at once.";

    FilterBar "filter-bar" "Filter bar" SearchAndFiltering form_labs::filter_bar(ui, &mut state.forms),
        "Structured filters as chips that each open an editor, with an add menu.";

    ConditionBuilder "condition-builder" "Condition builder" SearchAndFiltering form_labs::condition_builder(ui, &mut state.forms),
        "A boolean expression as nested groups of rules that match all or any.";

    FloatingToolbar "floating-toolbar" "Floating toolbar" Overlays form_labs::floating_toolbar(ui, &mut state.forms),
        "A row of controls floating over a selection, which never takes focus as it opens.";

    CommandPalette "command-palette" "Command palette" AppStructure form_labs::command_palette(ui, &mut state.forms),
        "A modal search over commands, opened from anywhere by Ctrl+K, with pages.";

    CodeBlock "code-block" "Code block" RenderedContent text_labs::code_block(ui, &mut state.text),
        "Code to read and reuse: highlighting, line numbers, terminals, Copy and Apply.";

    CodeEditor "code-editor" "Code editor" RichValues code_editor_labs::code_editor(ui, &mut state.code_editor),
        "Source to edit: highlighting, line numbers, indentation keys, bracket pairs.";

    CompletionList "completion-list" "Completion list" Inputs code_editor_labs::completion_list(ui, &mut state.code_editor),
        "Completions under a caret: kinds, descriptions, groups, documentation, footers.";

    ExpressionField "expression-field" "Expression field" TextAndNumbers expression_labs::expression_field(ui, &mut state.expression),
        "Expression text kept as typed, with the host's unit, actions and evaluation.";

    MathPreview "math-preview" "Math preview" TextAndNumbers text_labs::math_preview(ui, &mut state.text),
        "LaTeX typeset as math through a MathML allow-list, and a field that previews it.";

    Attachment "attachment" "Attachment" Conversations text_labs::attachment(ui, &mut state.text),
        "Files attached to a message: thumbnails, chips, upload progress, errors, removal.";

    ImageHotspots "image-hotspots" "Image hotspots" MediaAndPickers text_labs::image_hotspots(ui, &mut state.text),
        "Pressable parts of an image that stay in place as the reader zooms and scrolls.";

    MediaViewer "media-viewer" "Media viewer" MediaAndPickers text_labs::media_viewer(ui, &mut state.text),
        "A lightbox that pages through pictures and files, and zooms and turns pictures.";

    PdfViewer "pdf-viewer" "PDF viewer" DocumentsAndCode pdf_labs::pdf_viewer(ui, &mut state.pdf),
        "A PDF reader: pages drawn near the view, zoom and fits, page navigation, passwords.";

    TextDiff "text-diff" "Text diff" DocumentsAndCode text_labs::text_diff(ui, &mut state.text),
        "Two texts compared line by line, with word changes, folds and line notes.";

    TreeCompare "tree-compare" "Tree compare" DocumentsAndCode text_labs::tree_compare(ui, &mut state.text),
        "Two hierarchies side by side, marked added, removed, changed or moved.";

    MergeView "merge-view" "Merge view" DocumentsAndCode text_labs::merge_view(ui, &mut state.text),
        "A three-way merge: both sides and their base, and a result with conflicts to resolve.";

    RedlineCompare "redline-compare" "Redline compare" DocumentsAndCode text_labs::redline_compare(ui, &mut state.text),
        "Two documents compared block by block: words, kinds, formatting and moves, with decisions.";

    Markdown "markdown" "Markdown" RenderedContent text_labs::markdown(ui, &mut state.text),
        "Markdown as prose: headings, lists, tasks, quotes, code, tables, links and images.";

    RichTextEditor "rich-text-editor" "Rich text editor" RichValues rich_text_labs::rich_text_editor(ui, &mut state.rich_text),
        "Formatted text: headings, lists, tasks, quotes, code, marks and links, with shortcuts and Markdown shortcuts.";

    CommentComposer "comment-composer" "Comment composer" Collaboration conversation_labs::comment_composer(ui, &mut state.conversation),
        "A comment box: post with Ctrl+Enter, cancel, pending and failed saves, compact states and @ mentions.";

    CommentThread "comment-thread" "Comment thread" Collaboration conversation_labs::comment_thread(ui, &mut state.conversation),
        "Comments on an anchor: replies, resolve, edit and delete, reactions, activity rows and a reply box.";

    ChatTranscript "chat-transcript" "Chat transcript" Conversations conversation_labs::chat_transcript(ui, &mut state.conversation),
        "A conversation that follows or anchors, loads history in place, jumps to the latest, the unread and a highlight, with message states and parts.";

    MessageScroller "message-scroller" "Message scroller" Conversations conversation_labs::message_scroller(ui, &mut state.conversation),
        "A scrolling message list that opens at an end or the last prompt, follows or anchors new prompts, keeps its place when history is prepended and offers jump buttons.";

    MessageComposer "message-composer" "Message composer" Conversations conversation_labs::message_composer(ui, &mut state.conversation),
        "A message box that grows, sends on Enter, queues or sends at once while a reply runs, edits and recalls messages, with a row of menu, attach, emoji, select and toggle controls.";

    ChatActivity "chat-activity" "Chat activity" Conversations conversation_labs::chat_activity(ui, &mut state.conversation),
        "An assistant's reasoning, groups of steps, plan and status line, opening while the work goes on and collapsing once it ends.";

    ChatToolCall "chat-tool-call" "Chat tool call" Conversations conversation_labs::chat_tool_call(ui, &mut state.conversation),
        "A call of a tool by an assistant: its status, label and duration over its arguments and result, with the reader's approval when it asks.";

    ChatParts "chat-parts" "Chat parts" Conversations conversation_labs::chat_parts(ui, &mut state.conversation),
        "The parts of one message: text with citations and pills, groups of steps, sources, files, code, diffs and approvals.";

    ChatQuestion "chat-question" "Chat question" Conversations conversation_labs::chat_question(ui, &mut state.conversation),
        "A card of questions from an assistant: options with previews, Other, free text and tabs, then a summary of the answers.";

    ChatMessageActions "chat-message-actions" "Chat message actions" Conversations conversation_labs::chat_message_actions(ui, &mut state.conversation),
        "A message's commands as a bar and a context menu: copy, ratings with feedback details, reply, react, edit and delete.";

    ChatApprovalPicker "chat-approval-picker" "Chat approval picker" Conversations chat_approval_lab::chat_approval_picker(ui, &mut state.conversation.approval),
        "Choosing how much an assistant may do without asking, from a composer control with the host's own levels.";

    ChatModelPicker "chat-model-picker" "Chat model picker" Conversations conversation_labs::chat_model_picker(ui, &mut state.conversation),
        "Choosing the model and its reasoning effort from a composer control.";

    ChatStream "chat-stream" "Chat stream" Conversations conversation_labs::chat_stream(ui, &mut state.conversation),
        "A streamed reply folded event by event into a message's parts.";

    ChatController "chat-controller" "Chat controller" Conversations chat_controller_lab::chat_controller(ui, &mut state.conversation.controller),
        "A chat whose conversation, replies, queue, approvals, history and uploads a controller keeps.";

    ChatVoice "chat-voice" "Chat voice" Conversations chat_voice_lab::chat_voice(ui, &mut state.conversation.voice),
        "Live voice beside a chat, with two invented providers, and the voice controls alone.";

    ChatReplyScroll "chat-reply-scroll" "Chat reply scroll" Conversations chat_reply_scroll_lab::chat_reply_scroll(ui, &mut state.conversation.reply_scroll),
        "A message sent to an idle chat glides to the top, leaving room for the reply, and the range ends at the conversation.";

    ChatSeen "chat-seen" "Chat seen messages" Conversations chat_seen_lab::chat_seen(ui, &mut state.conversation.seen),
        "Chats in dock panes count the messages and tool calls the reader has not seen, for a tab badge or a notification.";

    Chat "chat" "Chat" Conversations conversation_labs::chat(ui, &mut state.conversation),
        "A conversation in one widget: header, transcript, thinking line, composer and disclaimer.";

    ChatList "chat-list" "Chat list" Conversations conversation_labs::chat_list(ui, &mut state.conversation),
        "The conversations to open: New chat, search, rows with avatars, last messages and unread counts, and Load more.";

    NumberField "number-field" "Number field" TextAndNumbers number_field_lab::number_field(ui, &mut state.number_field),
        "Exact decimals typed into a draft, read on Enter or on leaving, stepped by keys and buttons.";

    Progress "progress" "Spinner and progress bar" FeedbackAndStatus labs::progress(ui, &mut state.basic),
        "The library spinner, determinate and indeterminate progress bars, and the seek bar a reader moves.";

    VoiceOrb "voice-orb" "Voice orb" FeedbackAndStatus voice_orb_lab::voice_orb(ui, &mut state.voice_orb),
        "A flat disc of drifting clouds that draws in while the reader speaks and swells while the assistant speaks, in four patterns and four states, with colors a host sets.";

    Shortcut "shortcut" "Shortcut" Display labs::shortcut(ui),
        "Keyboard shortcuts as keycaps or quiet text.";

    Separator "separator" "Separator" Layout labs::separator(ui),
        "Rules between groups, with or without a label.";

    Layout "layout" "Layout" Layout layout_labs::layout(ui, &mut state.layout),
        "Stacks, wrapping clusters and grids on the layout spacing scale.";

    ToolbarRow "toolbar-row" "Toolbar row and status bar" Actions layout_labs::toolbar_row(ui, &mut state.layout),
        "Rows of controls with leading and trailing groups, and status bars.";

    ViewOverlay "view-overlay" "View overlay and tool card" Overlays view_overlay_lab::view_overlay(ui, &mut state.view_overlay),
        "Controls, notes and tool cards over a map that keep clear of one another, in two views at once.";

    Legend "legend" "Legend" Display view_overlay_lab::legend(ui),
        "What marks, colors and gestures mean, in rows with values or on one line.";

    SplitView "split-view" "Split view" Layout layout_labs::split_view(ui, &mut state.layout),
        "Panes resized by window splitters, by pointer and keyboard; fixed ratios; the handle on its own.";

    SplitTabs "split-tabs" "Split tabs" Layout layout_labs::split_tabs(ui, &mut state.layout),
        "Tabs in views side by side or stacked, dragged between views and onto an edge to split.";

    DockPanel "dock-panel" "Dock panel" AppStructure layout_labs::dock_panel(ui, &mut state.layout),
        "Panels against a frame edge: tabs over panes, rails of launchers, resizing and a drawer in narrow frames.";

    GitGraph "git-graph" "Git graph" AppStructure git_graph_lab::git_graph(ui, &mut state.git_graph),
        "A commit history as colored branch lanes with messages, refs, a card per commit and repository and branch menus.";

    Chart "chart" "Chart" ChartsAndDiagrams chart_labs::chart(ui, &mut state.chart),
        "Bar, line, donut and scatter charts: legends, tooltips, keyboard values, references and a table view.";

    ColorLegend "color-legend" "Color legend" ChartsAndDiagrams chart_labs::color_legend(ui),
        "Continuous color ramps with labeled ticks and swatches for exceptional values.";

    CalendarHeatmap "calendar-heatmap" "Calendar heatmap" ChartsAndDiagrams chart_labs::heatmap(ui, &mut state.chart),
        "Daily values as shaded squares, a week per column.";

    Sparkline "sparkline" "Sparkline" ChartsAndDiagrams chart_labs::sparkline(ui),
        "Word-sized lines and areas with no axes, with gaps and markers.";

    EventChart "event-chart" "Event chart" ChartsAndDiagrams chart_labs::event_chart(ui),
        "Points and intervals on a numeric axis that pans and zooms.";

    LinkedLineChart "linked-line-chart" "Linked line chart" ChartsAndDiagrams chart_labs::linked_line_chart(ui, &mut state.chart),
        "Channels on one shared axis with cursors, markers, placements and a readings table.";

    Breadcrumb "breadcrumb" "Breadcrumb" Navigation navigation_labs::breadcrumb(ui, &mut state.navigation),
        "Location trails: links to each container, menus of nearby places and a menu of hidden crumbs.";

    OverflowList "overflow-list" "Overflow list" Layout navigation_labs::overflow_list(ui, &mut state.navigation),
        "One row that keeps as many items as fit, the rest counted at one end, with priorities.";

    NavigationMenu "navigation-menu" "Navigation menu" AppStructure navigation_labs::navigation_menu(ui),
        "Site navigation: top-level links and items whose panels open on press or a resting mouse.";

    ActionRow "action-row" "Action row" Actions navigation_labs::action_row(ui, &mut state.navigation),
        "Actions as data: icon buttons with tooltips, toggles, menus, a toolbar and a more menu.";

    ZoomControl "zoom-control" "Zoom control" Actions navigation_labs::zoom_control(ui, &mut state.navigation),
        "Zoom out and in, a slider over the levels, the percentage, presets and a reset.";

    DragHandle "drag-handle" "Drag handle" Collections navigation_labs::drag_handle(ui, &mut state.navigation),
        "The drag button of a row that reorders, out of the tab sequence.";

    Trace "trace" "Trace" Conversations navigation_labs::trace(ui, &mut state.navigation),
        "What an agent did, a line per step, with collapsible details.";

    ReactionBar "reaction-bar" "Reaction bar" Collaboration navigation_labs::reaction_bar(ui, &mut state.navigation),
        "Reaction chips that toggle the reader's reaction, read-only chips and a summary chip.";

    ListRow "list-row" "List row" Collections list_labs::list_row(ui, &mut state.list),
        "Lists of link, action and read-only rows with one tab stop, trailing controls and variants.";

    ListView "list-view" "List view" Collections list_labs::list_view(ui, &mut state.list),
        "Rows to select, act on, reorder and search by typing, in sections or thousands long.";

    MeasuredList "measured-list" "Measured list" Collections measured_list_lab::measured_list(ui, &mut state.measured),
        "A long list of items of any height: only those near the view are drawn, and the place read holds.";

    Card "card" "Card" Display card_labs::card(ui, &mut state.card),
        "Framed content with a header, body and footer, a whole-card action, collapse and adaptive presentations.";

    CardGrid "card-grid" "Card grid" Collections card_labs::card_grid(ui, &mut state.card),
        "Cards as a grid the arrow keys move through, with selection and actions.";

    Attribution "attribution" "Attribution" Display attribution_lab::attribution(ui, &mut state.attribution),
        "Who did something and when, as one sentence: a template, a live time and a name that can open a card.";

    Marker "marker" "Marker" Conversations display_labs::marker(ui),
        "Muted lines that set apart a point in a list: plain, between rules or over a rule.";

    Skeleton "skeleton" "Skeleton" FeedbackAndStatus display_labs::skeleton(ui, &mut state.display),
        "Placeholder blocks and text, and content hidden behind a placeholder while it loads.";

    Label "label" "Label" Display display_labs::label(ui),
        "A glyph and a text sized together, cut with a tooltip, or the glyph alone.";

    MetaLine "meta-line" "Meta line" Display display_labs::meta_line(ui),
        "Muted metadata joined by middots, skipping blank entries.";

    Bubble "bubble" "Bubble" Conversations display_labs::bubble(ui),
        "Message surfaces in seven variants on either side, grouped and with reactions.";

    Message "message" "Message" Conversations display_labs::message(ui),
        "Articles with avatars, headers, bubbles and footers on both sides of a conversation.";

    ExpandToggle "expand-toggle" "Expand toggle" Actions display_labs::expand_toggle(ui, &mut state.display),
        "The chevron that expands rows; leaves keep its box, pending rows show a spinner.";

    CopyButton "copy-button" "Copy button" Actions display_labs::copy_button(ui),
        "Copies a value, shows a check for two seconds and reads \"Copied\".";

    SaveStatus "save-status" "Save status" FeedbackAndStatus display_labs::save_status(ui, &mut state.display),
        "Where an editor's changes stand: unsaved, saving, saved, failed with Retry, offline.";

    InlineError "inline-error" "Inline error" FeedbackAndStatus display_labs::inline_error(ui),
        "Compact feedback after a failed operation, with Retry and suggested actions as links.";

    Banner "banner" "Banner" FeedbackAndStatus display_labs::banner(ui, &mut state.display),
        "The state of a surface in place: tone glyphs, actions, dismiss, pending and inline.";

    EmptyState "empty-state" "Empty state" FeedbackAndStatus display_labs::empty_state(ui, &mut state.display),
        "What a panel shows in place of content: nothing yet, loading, or a failure.";

    SectionHeader "section-header" "Section header" Display display_labs::section_header(ui),
        "Titled sections with descriptions and actions, nested heading levels and collapsible sections.";

    Avatar "avatar" "Avatar" People people_labs::avatar(ui),
        "Initials or a picture in a stable color, sizes, shapes, status dots and decorative use.";

    AvatarGroup "avatar-group" "Avatar group" People people_labs::avatar_group(ui),
        "Overlapping avatars named together, with an overflow count.";

    UserIdentity "user-identity" "User identity" People people_labs::user_identity(ui),
        "An avatar beside a name and description, with a presence status.";

    Steps "steps" "Steps" Navigation people_labs::steps(ui, &mut state.people),
        "Ordered steps with statuses, optional steps, horizontal or vertical, pressable to go back.";

    DescriptionList "description-list" "Description list" Display people_labs::description_list(ui, &mut state.people),
        "Labelled values in one to four columns, stacked or side by side, with spans.";

    RelativeTime "relative-time" "Relative time" Display people_labs::relative_time(ui),
        "Dates and times in words that keep up with the clock, with the exact date on hover.";

    ProseTable "prose-table" "Prose table" Display collection_labs::prose_table(ui),
        "A table in running text: headings, a caption, aligned figures, row headers, totals and a sticky header.";

    SegmentedBar "segmented-bar" "Segmented bar" FeedbackAndStatus collection_labs::segmented_bar(ui, &mut state.collection),
        "One bar, donut or pie split into toned shares, with totals, legends, sizes and an entry sweep.";

    Pagination "pagination" "Pagination" Navigation collection_labs::pagination(ui, &mut state.collection),
        "Previous and next around page buttons, with gaps where long runs of pages are skipped.";

    LoadMore "load-more" "Load more" Actions collection_labs::load_more(ui, &mut state.collection),
        "Asks for the next page on press or as it scrolls into reach, with counts and a pending state.";

    Image "image" "Image" Display collection_labs::image(ui),
        "Pictures that own their request: placeholders while loading, a backup address, a fallback and Reload image.";

    TextMatch "text-match" "Text match" Setup collection_labs::text_match(ui, &mut state.collection),
        "A query's terms marked inside labels, folding case, separators and optionally accents.";

    ScrollRegion "scroll-region" "Scroll region" Layout scroll_labs::scroll_region(ui, &mut state.scroll),
        "Areas that scroll on their own: overlay or native bars, edge fades, overview marks and stick to bottom.";

    Outline "outline" "Outline" AppStructure scroll_labs::outline(ui, &mut state.scroll),
        "A document's headings as nested links that follow the reading position, number entries and collapse sections.";

    NavigationRail "navigation-rail" "Navigation rail" AppStructure scroll_labs::navigation_rail(ui, &mut state.scroll),
        "An application's side navigation: sections, counts, groups, a collapse button and a resize handle.";

    Carousel "carousel" "Carousel" MediaAndPickers scroll_labs::carousel(ui, &mut state.scroll),
        "Slides a page at a time with previous and next, dots or thumbnails, arrow keys, swiping and rotation.";

    Tree "tree" "Tree" Collections scroll_labs::tree(ui, &mut state.scroll),
        "Hierarchies of rows: expansion, selection with propagation, keys, filtering, lazy children, renaming and sections.";

    TransferList "transfer-list" "Transfer list" Collections arrange_labs::transfer_list(ui, &mut state.arrange),
        "Choose an ordered subset between two lists: filters, counts, multiple selection, move buttons and reordering.";

    FacetList "facet-list" "Facet list" Collections arrange_labs::facet_list(ui, &mut state.arrange),
        "The values of one facet as checkboxes with counts: search, a fold past the limit and ticked values first.";

    RelationColumns "relation-columns" "Relation columns" ChartsAndDiagrams arrange_labs::relation_columns(ui, &mut state.arrange),
        "Walk an item's relations in columns: upstream before it, downstream after it, a trail of the chosen chain.";

    StepListEditor "step-list-editor" "Step list editor" EditingTools arrange_labs::step_list_editor(ui, &mut state.arrange),
        "Edit an ordered list of steps: a field per column, menus, handles, Alt+Arrow moves and dirty marks.";

    CharacterGrid "character-grid" "Character grid" MediaAndPickers character_labs::character_grid(ui, &mut state.characters),
        "Choose a character from headed sections: search, recently used first, arrow keys and a preview.";

    EmojiPicker "emoji-picker" "Emoji picker" MediaAndPickers emoji_labs::emoji_picker(ui, &mut state.emoji),
        "Choose an emoji: search, category tabs, recently used and custom emoji, skin tones, inline or from a button.";

    QrCode "qr-code" "QR code" RenderedContent code_labs::qr_code(ui, &mut state.codes),
        "Text as a QR code: byte mode, versions 1 to 40, four error correction levels, quiet zones and names.";

    Barcode "barcode" "Barcode" RenderedContent code_labs::barcode(ui, &mut state.codes),
        "Values as linear barcodes: Code 128, EAN-13, UPC-A and EAN-8, check digits, the human-readable value and invalid values.";

    Disclosure "disclosure" "Disclosure" Navigation overlay_labs::disclosure(ui, &mut state.overlay),
        "Collapsible sections and accordions: indicators, actions beside the trigger, arrow keys between triggers.";

    Popover "popover" "Popover" Overlays overlay_labs::popover(ui, &mut state.overlay),
        "Dialogs floating against their trigger: titles, close buttons, arrows, matched widths, non-modal.";

    HoverCard "hover-card" "Hover card" Overlays overlay_labs::hover_card(ui, &state.overlay),
        "Extra content shown while the pointer rests on a trigger or focus reaches it.";

    Dialog "dialog" "Dialog" Overlays overlay_labs::dialog(ui, &mut state.overlay),
        "Blocking dialogs at every size, sheets, non-modal dialogs, confirmations and the unsaved-changes question.";

    Drawer "drawer" "Drawer" Overlays overlay_labs::drawer(ui, &mut state.overlay),
        "Panels sliding in from a viewport edge over a page they block.";

    Toast "toast" "Toast" FeedbackAndStatus overlay_labs::toast(ui, &mut state.overlay),
        "Transient messages in a pile at the bottom end, with tones, actions, pending work and timers.";

    LoadingOverlay "loading-overlay" "Loading overlay" FeedbackAndStatus overlay_labs::loading_overlay(ui, &mut state.overlay),
        "Status cards and regions that block their content while work runs.";

    Tour "tour" "Tour" AppStructure overlay_labs::tour(ui, &mut state.overlay),
        "Steps against elements of the page, with a spotlight, Next, Back and Skip.";

    Tokens "tokens" "Tokens" Setup labs::tokens(ui),
        "The ui-components tokens this theme resolves: colors, type, control heights and radii.";

    Glyphs "glyphs" "Glyphs" Setup glyph_labs::glyphs(ui),
        "Every glyph of ui-components by name, the full-color file glyphs and the animated tool glyphs.";
}

#[cfg(test)]
mod tests {
    use super::Lab;

    // RC-LABS-1.1, RC-LABS-1.4: links, the showcase and the pixel comparison name labs by id, so a
    // published one keeps its id, title and group.
    #[test]
    fn published_labs_keep_their_ids_titles_and_groups() {
        let now: Vec<String> = Lab::ALL
            .iter()
            .map(|lab| format!("{}|{}|{}", lab.id(), lab.title(), lab.group().title()))
            .collect();
        let published: Vec<&str> = include_str!("../published-labs.txt").lines().collect();
        assert_eq!(published.len(), 177);
        let kept: Vec<&String> = now
            .iter()
            .filter(|lab| published.contains(&lab.as_str()))
            .collect();
        assert_eq!(kept, published);
    }
}
