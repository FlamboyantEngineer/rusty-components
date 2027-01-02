//! Widgets, layouts and overlays for [egui], drawn after ui-components: from a button to a table, a
//! chart, a code editor and a chat.
//!
//! Every widget reads its colors, type, sizes and radii from the [`rusty_theme`] tokens (exported here
//! as [`theme`]), so call [`theme::install`] once at startup:
//!
//! ```no_run
//! use rusty_components::{Button, Glyph, Variant, theme};
//!
//! # let ctx = egui::Context::default();
//! theme::install(&ctx, theme::Flavor::Reference);
//!
//! # egui::__run_test_ui(|ui| {
//! if ui.add(Button::new("Save").variant(Variant::Primary)).clicked() { /* … */ }
//! ui.add(Button::icon(Glyph::Trash, "Delete"));
//! # });
//! ```
//!
//! # How widgets work
//!
//! - A widget is a builder: a constructor takes what it cannot do without (a label, the value), methods
//!   set the rest, and `ui.add(widget)` or `widget.show(ui)` draws it.
//! - A value belongs to the caller: a field takes `&mut value`, a table or a tree a state struct such
//!   as [`TableState`] or [`TreeState`] that the caller keeps and may store. What only matters while the
//!   widget shows (an open popup, a draft being typed) stays in egui's memory under the widget's id.
//! - `show` returns a response struct, such as [`TableResponse`], naming what the reader did this frame:
//!   `changed`, `committed`, `action`, the sort asked for. Nothing calls back later.
//! - Widgets are named to assistive technology by their label, and tests find them by role and label.
//! - [`Size`] and [`Variant`] mean the same on every control, and [`Tone`] on every message.
//!
//! # What there is
//!
//! | Family | Start with |
//! | --- | --- |
//! | Actions and menus | [`Button`], [`ToggleButton`], [`DropdownMenu`], [`context_menu`], [`Menubar`], [`ActionRow`], [`CommandPalette`] |
//! | Text and choice fields | [`TextField`], [`Textarea`], [`NumberField`], [`SearchField`], [`SelectField`], [`ValueSelect`], [`ComboboxField`], [`BooleanField`], [`ChoiceGroup`], [`CheckboxMatrix`] |
//! | Pickers | [`DateTimeField`], [`PeriodField`], [`ColorField`], [`PeoplePicker`], [`FileUpload`], [`EmojiPicker`] |
//! | Forms | [`Form`], [`FormLayout`], [`PropertyPanel`], [`SettingsDialog`], [`Wizard`], [`Questionnaire`]; any control of yours in a [`Field`] |
//! | Layout | [`Stack`], [`Cluster`], [`Grid`], [`ToolbarRow`], [`StatusBar`], [`SplitView`], [`SplitTabs`], [`DockPanel`], [`ScrollRegion`] |
//! | Navigation | [`Tabs`], [`Breadcrumb`], [`NavigationMenu`], [`NavigationRail`], [`Outline`], [`Pagination`] |
//! | Lists and trees | [`ListRow`], [`ListView`], [`MeasuredList`], [`Tree`], [`Card`], [`CardGrid`], [`StepListEditor`] |
//! | Display and feedback | [`Badge`], [`Avatar`], [`Banner`], [`EmptyState`], [`ProgressBar`], [`Steps`], [`Skeleton`] |
//! | Overlays | [`Popover`], [`HoverCard`], [`Dialog`], [`ConfirmDialog`], [`Drawer`], [`ToastQueue`], [`Tour`], [`tooltip()`] |
//! | Over a view | [`ViewOverlay`], [`ToolCard`], [`Legend`] |
//! | Charts (`charts`) | [`BarChart`], [`LineChart`], [`ScatterChart`], [`DonutChart`], [`EventChart`], [`LinkedLineChart`], [`CalendarHeatmap`], [`Sparkline`], [`ColorLegend`] |
//! | Data views (`data-views`) | [`Table`], [`PivotTable`], [`Timeline`], [`CalendarView`], [`Board`], [`DashboardGrid`], [`FilterBar`], [`ConditionBuilder`] |
//! | Canvases (`canvas`) | [`DiagramCanvas`], [`StateMachineGraph`], [`AnnotationLayer`], [`ImageHotspots`], [`SignaturePad`] |
//! | Comparison (`compare`) | [`TextDiff`], [`TreeCompare`], [`MergeView`], [`RedlineCompare`] |
//! | Code and math (`code`, `math`) | [`CodeBlock`], [`CodeEditor`], [`ExpressionField`], [`MathPreview`] |
//! | Documents (`rich-text`, `pdf`) | [`RichTextEditor`], [`PdfViewer`] |
//! | Conversation (`conversation`) | [`Chat`], [`ChatController`], [`Markdown`], [`CommentThread`], [`MessageComposer`] |
//! | Codes (`codes`) | [`QrCode`], [`Barcode`] |
//!
//! The families with a name in parentheses are behind that Cargo feature. The defaults are the
//! text fonts only: name the families you show, or `full` for all of them (`specs/FEATURES.md`).
//!
//! Each widget's behaviour is specified in
//! [`specs/`](https://github.com/FlamboyantEngineer/rusty-components/tree/dev/specs), whose `RC-` ids
//! these pages name, and shown in its lab
//! (`python3 tools/clean-build.py run -p rusty-labs -- <widget>`).
//!
//! [egui]: https://docs.rs/egui

mod action_row;
#[cfg(feature = "canvas")]
mod annotation_layer;
mod ascii_digits;
mod asset_picker;
mod attachment;
mod attribution;
#[cfg(feature = "codes")]
mod barcode;
#[cfg(feature = "data-views")]
mod board;
mod boolean_field;
mod breadcrumb;
mod button;
#[cfg(feature = "data-views")]
mod calendar_view;
mod card;
mod card_grid;
mod carousel;
mod cascader_field;
mod character_grid;
#[cfg(feature = "charts")]
mod chart;
#[cfg(feature = "conversation")]
mod chat;
#[cfg(feature = "conversation")]
mod chat_activity;
#[cfg(feature = "conversation")]
mod chat_approval_picker;
#[cfg(feature = "conversation")]
mod chat_controller;
#[cfg(feature = "conversation")]
mod chat_conversation;
#[cfg(feature = "conversation")]
mod chat_effort_slider;
#[cfg(feature = "conversation")]
mod chat_list;
#[cfg(feature = "conversation")]
mod chat_message_actions;
#[cfg(feature = "conversation")]
mod chat_model_picker;
#[cfg(feature = "conversation")]
mod chat_parts;
#[cfg(feature = "conversation")]
mod chat_question;
#[cfg(feature = "conversation")]
mod chat_reactions;
#[cfg(feature = "conversation")]
mod chat_seen;
#[cfg(feature = "conversation")]
mod chat_session_info;
#[cfg(feature = "conversation")]
mod chat_sources;
#[cfg(feature = "conversation")]
mod chat_stream;
#[cfg(feature = "conversation")]
mod chat_text_tokens;
#[cfg(feature = "conversation")]
mod chat_tool_call;
#[cfg(feature = "conversation")]
mod chat_transcript;
#[cfg(feature = "conversation")]
mod chat_voice;
mod checkbox_matrix;
mod choice;
mod choice_group;
#[cfg(feature = "code")]
mod code_block;
#[cfg(feature = "code")]
mod code_editor;
#[cfg(feature = "code")]
mod code_syntax;
mod color;
mod color_field;
mod color_swatch;
mod combobox;
mod command_palette;
#[cfg(feature = "conversation")]
mod comment_composer;
#[cfg(feature = "conversation")]
mod comment_composer_images;
#[cfg(feature = "conversation")]
mod comment_images;
#[cfg(all(feature = "conversation", feature = "math"))]
mod comment_math;
#[cfg(all(feature = "conversation", feature = "math"))]
mod comment_math_blocks;
#[cfg(feature = "conversation")]
mod comment_mentions;
#[cfg(feature = "conversation")]
mod comment_text;
#[cfg(feature = "conversation")]
mod comment_text_images;
#[cfg(feature = "conversation")]
mod comment_thread;
mod common;
#[cfg(feature = "compare")]
mod compare_blocks;
#[cfg(feature = "compare")]
mod compare_trees;
#[cfg(feature = "compare")]
mod comparison;
#[cfg(feature = "conversation")]
mod completion;
mod completion_list;
#[cfg(feature = "conversation")]
mod composer_drafts;
#[cfg(feature = "data-views")]
mod condition_builder;
mod content;
mod conversation;
#[cfg(feature = "data-views")]
mod dashboard_grid;
mod date;
mod date_time_field;
mod description_list;
#[cfg(feature = "canvas")]
mod diagram_canvas;
#[cfg(feature = "compare")]
mod diff;
mod dock;
mod dock_segment;
mod dock_user_menu;
mod drag_handle;
mod emoji_picker;
#[cfg(feature = "code")]
mod expression_field;
#[cfg(feature = "data-views")]
mod facet_list;
mod feedback;
mod field;
mod field_value;
mod file_field;
mod file_upload;
#[cfg(feature = "data-views")]
mod filter;
#[cfg(feature = "data-views")]
mod filter_bar;
mod find_bar;
mod finger;
mod fit;
mod floating_toolbar;
mod focus;
mod form;
mod form_layout;
pub mod format;
mod four_side_property_strip;
mod git_graph;
pub mod glyph;
mod grid_size_picker;
pub mod heading;
mod host_links;
mod image;
#[cfg(feature = "canvas")]
mod image_hotspots;
mod inline_edit;
#[cfg(feature = "compare")]
mod inline_links;
mod inline_text_field;
mod input_group;
#[cfg(feature = "code")]
mod json;
mod layered_layout;
mod layout;
mod legend;
#[cfg(any(feature = "compare", feature = "pdf"))]
mod link_address;
#[cfg(feature = "conversation")]
mod link_rules;
mod list_row;
mod list_view;
mod load_more;
#[cfg(feature = "conversation")]
mod markdown;
mod masked_text_field;
#[cfg(feature = "math")]
mod math_preview;
mod measured_list;
mod media_viewer;
mod menu;
mod menu_entries;
#[cfg(feature = "compare")]
mod merge_view;
#[cfg(feature = "conversation")]
mod message_composer;
#[cfg(feature = "conversation")]
mod message_reference;
#[cfg(feature = "conversation")]
mod message_scroller;
mod motion;
mod navigation_menu;
mod navigation_rail;
mod number_field;
mod outline;
mod overflow_list;
mod overlay;
mod pagination;
#[cfg(feature = "pdf")]
mod pdf_viewer;
mod people;
mod people_picker;
mod period_field;
mod picker;
#[cfg(feature = "picture-loader")]
mod picture_loader;
mod pin_input;
#[cfg(feature = "data-views")]
mod pivot_table;
mod problem_list;
mod progress;
mod property_panel;
mod prose_table;
#[cfg(feature = "codes")]
mod qr_code;
mod questionnaire;
mod rating_field;
mod reaction_bar;
#[cfg(feature = "compare")]
mod redline_compare;
#[cfg(feature = "data-views")]
mod relation_columns;
#[cfg(feature = "data-views")]
mod relation_matrix;
mod relative_time;
#[cfg(feature = "rich-text")]
mod rich_text;
mod safe_url;
#[cfg(feature = "conversation")]
mod scroll_feed;
mod scroll_region;
mod search_field;
mod search_pane;
mod search_snippet;
mod section;
mod segmented_bar;
mod select_field;
mod settings_dialog;
#[cfg(any(
    feature = "code",
    feature = "compare",
    feature = "conversation",
    feature = "math"
))]
mod sideways_scroll;
#[cfg(feature = "canvas")]
mod signature_pad;
mod skeleton;
mod split;
mod split_tabs;
#[cfg(feature = "canvas")]
mod state_machine_view;
mod status_dot;
mod step_list_editor;
mod steps;
pub mod strings;
mod swatch_color;
#[cfg(feature = "codes")]
mod symbol;
mod symbol_grid;
#[cfg(feature = "data-views")]
mod table;
mod tabs;
mod tag_group;
mod tags_input;
mod text;
#[cfg(feature = "compare")]
mod text_diff;
mod text_field;
mod text_mask;
mod text_match;
mod text_runs;
mod textarea;
#[cfg(feature = "compare")]
mod three_way_merge;
#[cfg(feature = "data-views")]
mod time_zone_field;
#[cfg(feature = "data-views")]
mod timeline;
mod token_text;
mod tool_card;
mod tooltip;
mod trace;
#[cfg(feature = "data-views")]
mod transfer_list;
mod tree;
#[cfg(feature = "compare")]
mod tree_compare;
mod view_overlay;
mod voice_orb;
#[cfg(feature = "conversation")]
mod web_links;
mod wizard;
mod zoom_control;
mod zoom_view;

pub use action_row::{ActionOverflow, ActionRow, ActionRowResponse, RowAction};
#[cfg(feature = "canvas")]
pub use annotation_layer::{
    AnchoredAnnotation, Annotation, AnnotationCardState, AnnotationLayer, AnnotationLayerResponse,
    AnnotationMargin, AnnotationMarkerState, AnnotationPresentation, AnnotationTargets,
    CardCrowding, CardInput, CardPlacement, find_annotation_at, stack_annotation_cards,
};
pub use asset_picker::{AssetPicker, AssetPickerItem, AssetPickerResponse, AssetSearchState};
pub use attachment::{
    Attachment, AttachmentData, AttachmentEvents, AttachmentKind, AttachmentList,
    AttachmentListResponse, AttachmentParts, AttachmentPartsResponse, AttachmentPartsSize,
    AttachmentResponse, AttachmentStatus, attachment_group, attachment_kind,
};
pub use attribution::{
    Attribution, AttributionResponse, AttributionSegment, CardTrigger, parse_attribution_template,
};
#[cfg(feature = "codes")]
pub use barcode::{
    Barcode, BarcodeFormat, BarcodeInvalid, BarcodeSymbol, code128_values, ean_check_digit,
    encode_barcode,
};
#[cfg(feature = "data-views")]
pub use board::{
    Board, BoardCell, BoardColumn, BoardColumnMove, BoardLane, BoardMove, BoardPosition,
    BoardResponse, apply_board_move, apply_column_move,
};
pub use boolean_field::{BooleanField, BooleanVariant};
pub use breadcrumb::{Breadcrumb, BreadcrumbOverflow, BreadcrumbResponse, Crumb};
pub use button::{Button, ButtonGroup, ToggleButton, Variant};
#[cfg(feature = "data-views")]
pub use calendar_view::{
    AgendaRange, CalendarChangeKind, CalendarDay, CalendarDragMode, CalendarEvent,
    CalendarEventChange, CalendarMenuAction, CalendarMenuEntry, CalendarTime, CalendarView,
    CalendarViewKind, CalendarViewResponse, CalendarViewState, CalendarWhen,
};
pub use card::{
    Card, CardDensity, CardResponse, CardSelection, CardVariant, Presentation, PresentationStep,
    PresentationSteps,
};
pub use card_grid::{CardGrid, CardGridItem, CardGridResponse, CardGridSlot};
pub use carousel::{Carousel, CarouselPagination, CarouselResponse, MountSlides, carousel_step};
pub use cascader_field::{CascaderField, CascaderFieldResponse, CascaderOption};
pub use character_grid::{
    CharacterCategory, CharacterGrid, CharacterGridResponse, GridCharacter, RECENT_CHARACTER_LIMIT,
    filter_character_categories, format_character_code, format_code_points,
    record_recent_character,
};
#[cfg(feature = "charts")]
pub use chart::{
    AxisScale, BarChart, BarLayout, BarOrientation, BarSeries, BusValue, CalendarHeatmap,
    ChannelState, ChannelStream, ChartCursor, ChartEvent, ChartResponse, ClockEdge, ColorLegend,
    DonutChart, DonutSegment, EventChart, LineChart, LineSeries, LineVariant, LinkedChannel,
    LinkedLayout, LinkedLineChart, LinkedResponse, Radix, Reference, SampleMark, SampleShape,
    ScatterChart, ScatterPoint, ScatterSeries, Sparkline, SparklineMarker, SparklineVariant,
    StateStyle, ValueRef, ViewResponse, XValue, series_color,
};
#[cfg(feature = "conversation")]
pub use chat::{
    Chat, ChatApproval, ChatComposerHint, ChatHeader, ChatHintAction, ChatOutgoingMessage,
    ChatParticipant, ChatPreset, ChatProgressAction, ChatQueueOperation, ChatQueuedMessage,
    ChatResponse, ParticipantKind, ThinkingUntil, chat_prompts,
};
#[cfg(feature = "conversation")]
pub use chat_activity::{
    ActivityResponse, ChatCompaction, ChatPlan, ChatPlanStep, ChatReasoning, ChatStatusLine,
    ChatSteps, ChatToolKind, CompactionStatus, PlanStepStatus, ReasoningFormat, ReasoningStatus,
    StatusLineActivity, StatusLineIcon, StepsAction,
};
#[cfg(feature = "conversation")]
pub use chat_approval_picker::{ChatApprovalLevel, ChatApprovalPicker, ChatApprovalPickerResponse};
#[cfg(feature = "conversation")]
pub use chat_controller::{
    ChatController, ChatControllerReaction, ChatFile, ChatReaderResponse, ChatReplyEnded,
    ChatSendContext, ChatSendFn, ChatSendOptions, ChatUploadContext, ChatUploadFn,
    ChatUploadResult, ChatVoiceContext, ChatWaiter, is_awaiting_reader,
};
#[cfg(feature = "conversation")]
pub use chat_conversation::{ChatMessageData, set_message_reaction};
#[cfg(feature = "conversation")]
pub use chat_list::{
    ChatConversation, ChatConversationStatus, ChatList, ChatListLoadingRows, ChatListParticipant,
    ChatListResponse,
};
#[cfg(feature = "conversation")]
pub use chat_message_actions::{
    ChatFeedback, ChatFeedbackRating, ChatMessageActions, ChatMessageActionsResponse,
    ChatMessageMenuAction,
};
#[cfg(feature = "conversation")]
pub use chat_model_picker::{
    ChatEffortDisplay, ChatEffortOption, ChatEffortSliderFill, ChatModelChip, ChatModelGroup,
    ChatModelMenuStyle, ChatModelOption, ChatModelPicker, ChatModelPickerPart,
    ChatModelPickerResponse,
};
#[cfg(feature = "conversation")]
pub use chat_parts::{
    AppliedCode, ChatCodePart, ChatCompactionPart, ChatCustomPart, ChatDiffPart, ChatFilesPart,
    ChatPart, ChatParts, ChatPartsExpansion, ChatPartsResponse, ChatPlanPart, ChatReasoningPart,
    ChatRequestTarget, ChatSourcesPart, ChatTextFormat, ChatTextPart, ChatToolCallPart,
    ChatToolGroup, ChatToolGroupLabels, RenderPartFn, TextStatus, ToolDecision, ToolGroupLabelsFn,
    ToolGrouping, ToolRenderFn, ToolReplaces,
};
#[cfg(feature = "conversation")]
pub use chat_question::{
    AnsweredMark, ChatQuestion, ChatQuestionAnswer, ChatQuestionData, ChatQuestionItem,
    ChatQuestionOption, ChatQuestionResponse, ChatQuestionStatus, QuestionRequest,
    QuestionSelection,
};
#[cfg(feature = "conversation")]
pub use chat_reactions::{
    ChatReaction, ChatReactionChange, chat_reaction_entries, is_reader_reaction, set_chat_reaction,
};
#[cfg(feature = "conversation")]
pub use chat_seen::{
    ChatSeen, ChatSeenTracker, ChatUnseenCount, ChatUnseenItem, ChatUnseenKind, count_chat_items,
    count_unseen_chat_items, list_unseen_chat_items, mark_all_chat_seen, mark_chat_seen,
};
#[cfg(feature = "conversation")]
pub use chat_session_info::{ChatSessionInfo, ChatSessionModel, ChatSessionTokens};
#[cfg(feature = "conversation")]
pub use chat_sources::{ChatCitation, ChatSource, ChatSources, ChatSourcesResponse};
#[cfg(feature = "conversation")]
pub use chat_stream::{
    ChangedApprovedCall, ChatContextUsage, ChatReplyOutcome, ChatStreamContext, ChatStreamEvent,
    ToolCallEvent, cancel_unfinished_calls, end_chat_reply, reduce_chat_stream,
};
#[cfg(feature = "conversation")]
pub use chat_tool_call::{
    ApprovalDecision, ChatToolCall, Denial, ToolApproval, ToolCallData, ToolCallResponse,
    ToolCallStatus, ToolCallVariant, format_tool_name, format_tool_value,
};
#[cfg(feature = "conversation")]
pub use chat_transcript::{
    ChatAuthor, ChatDateSeparator, ChatDelivery, ChatMessage, ChatMessageResponse, ChatOrigin,
    ChatQuote, ChatQuoteData, ChatReadReceipts, ChatSequenceItem, ChatStatus, ChatTranscript,
    ChatTypingIndicator, ChatUnreadDivider, ChatVariant, ChatWidth, DeliveryPresentation,
    EntryKind, GroupOptions, GroupPosition, GroupableMessage, ScrollMode, TimePlacement,
    TranscriptEntry, TranscriptMessage, TranscriptPresentation, TranscriptResponse, TranscriptRow,
    chat_day_label, group_chat_messages,
};
#[cfg(feature = "conversation")]
pub use chat_voice::{
    ChatSpokenTurn, ChatVoiceBar, ChatVoiceBarResponse, ChatVoiceCapabilities, ChatVoiceChoices,
    ChatVoiceCommand, ChatVoiceCost, ChatVoiceEvent, ChatVoiceMenu, ChatVoiceMeter,
    ChatVoiceMetrics, ChatVoiceMicrophone, ChatVoiceOption, ChatVoiceProgress, ChatVoiceRequest,
    ChatVoiceRole, ChatVoiceSetup, ChatVoiceStart, ChatVoiceState, ChatVoiceStatus,
    ChatVoiceSupport, ChatVoiceTurn, ChatVoiceView,
};
pub use checkbox_matrix::{CheckboxMatrix, CheckboxMatrixResponse, CheckboxMatrixUi};
pub use choice::{Checkbox, Radio, SegmentedChoice, Switch};
pub use choice_group::{Choice, ChoiceGroup, ChoiceOrientation, MultiChoiceGroup, RadioGroup};
#[cfg(feature = "code")]
pub use code_block::{CodeBlock, CodeBlockResponse, CodeBlockVariant, CodeLineMark};
#[cfg(feature = "code")]
pub use code_editor::{
    CodeCompletionSource, CodeDiagnostic, CodeEditor, CodeEditorResponse, CodeField,
    CodeFieldResponse, CodeHover, CodeResize, CodeTokenizer, CodeWrap, CompletionAnswer,
    CompletionRequest,
};
#[cfg(feature = "code")]
pub use code_syntax::{CodeSyntax, CodeToken, is_plain_text_language, tokenize_code};
pub use color_field::{ColorField, ColorFieldResponse, ColorFormat};
pub use color_swatch::{
    ColorSwatch, ColorSwatchButton, ColorSwatchPicker, SwatchItem, SwatchLayout,
    SwatchPickResponse, SwatchSize, is_swatch_color,
};
pub use combobox::{
    Combobox, ComboboxChangeReason, ComboboxField, ComboboxFieldResponse,
    ComboboxInputChangeReason, ComboboxOpenChangeReason, ComboboxResponse, ComboboxValue,
    ComboboxVariant, MenuTrigger,
};
pub use command_palette::{
    Command, CommandEntry, CommandFilter, CommandPalette, CommandPaletteResponse, rank_commands,
};
#[cfg(feature = "conversation")]
pub use comment_composer::{
    CommentComposer, CommentComposerResponse, MentionSearch, MentionSource, Submission,
};
#[cfg(feature = "conversation")]
pub use comment_composer_images::{
    CommentComposerImagesResponse, DroppedImage, ImageUpload, ImageUploadStatus,
};
#[cfg(feature = "conversation")]
pub use comment_images::{
    CommentImageData, CommentImageSegment, CommentImageSize, InvalidImageSource,
    holds_pending_image, is_image_line, is_pending_image_source, parse_comment_images,
    pending_image_id, pending_image_source, read_comment_image, serialize_comment_image,
    settle_pending_images,
};
#[cfg(feature = "conversation")]
pub use comment_mentions::{
    CommentTextSegment, MentionCandidate, MentionError, can_mention_at, mention_key,
    parse_mentions, serialize_mention,
};
#[cfg(feature = "conversation")]
pub use comment_text::{
    CommentFormat, CommentMention, CommentText, CommentTextResponse, MentionCard,
};
#[cfg(feature = "conversation")]
pub use comment_text_images::ImageResolver;
#[cfg(feature = "conversation")]
pub use comment_thread::{
    ActivityKind, CommentAuthor, CommentThread, CommentThreadResponse, ReplyOptions, ThreadAction,
    ThreadActivity, ThreadComment, ThreadComposerKey,
};
pub use common::{
    Tone,
    access::{accesskit_node, info_labeled, info_selected, widget_info},
    focus_visible,
};
#[cfg(feature = "compare")]
pub use compare_blocks::{
    BlockChange, BlockChangeCounts, BlockComparison, BlockId, BlockMove, ComparedBlockRow,
    DocumentBlock, DocumentBlockType, DocumentMark, DocumentMarkType, compare_blocks,
};
#[cfg(feature = "compare")]
pub use compare_trees::{
    CompareTreeNode, ComparedTreeRow, TreeChange, TreeChangeCounts, TreeComparison, compare_trees,
    compare_trees_with,
};
pub use completion_list::{
    Completion, CompletionList, CompletionListResponse, completion_option_id, match_completions,
    score_completion,
};
#[cfg(feature = "data-views")]
pub use condition_builder::{
    ConditionBuilder, ConditionBuilderResponse, ConditionCombinator, ConditionGroup,
    ConditionMatcher, ConditionNode, ConditionRule,
};
pub use content::{Label, LabelStyle, Marker, MarkerVariant, MetaItem, MetaLine, format_meta_line};
pub use conversation::{
    Bubble, BubbleVariant, Message, MessageAlign, ReactionSide, bubble_group, message_group,
};
#[cfg(feature = "data-views")]
pub use dashboard_grid::{
    DashboardGrid, DashboardGridResponse, DashboardItem, DashboardSpaceAction, DashboardTile,
    DashboardTileAction, DashboardTileMenuAction, DashboardTileMenuEntry, fit_columns,
    normalize_dashboard_layout, place_dashboard_item, place_dashboard_tiles,
    reflow_dashboard_layout,
};
pub use date::Date;
pub use date_time_field::{
    DatePreset, DateRange, DateTimeField, DateTimeFieldResponse, DateTimeMode, DateUnit,
    Granularity, HourCycle, MultiDateField, MultiDateFieldResponse, PresetValue, RelativeDateField,
    RelativeDateFieldResponse, RelativePreset,
};
pub use description_list::{DescriptionList, DescriptionRow, RowSpan};
#[cfg(feature = "canvas")]
pub use diagram_canvas::{
    DiagramCanvas, DiagramCanvasResponse, DiagramConnection, DiagramDirection, DiagramEdge,
    DiagramEdgeEnd, DiagramEdgeRouting, DiagramLink, DiagramNode, DiagramNodeAddRequest,
    DiagramNodeState, DiagramPaletteItem, DiagramPort, DiagramPortSide, DiagramRoute, DiagramView,
    DiagramViewport, PortPlace, RouteSegment, find_connected_node, node_links, port_point,
    route_diagram_edge, snap_to_grid, spread_parallel_edges,
};
#[cfg(feature = "compare")]
pub use diff::{
    DiffKind, LineDiffHunk, SequenceDiffHunk, WordDiffHunk, diff_lines, diff_sequences, diff_words,
};
pub use dock::{DockPane, DockPaneUi, DockPanel, DockPosition, DockResponse, DockState};
pub use dock_segment::{DockSegment, DockSegmentResponse, DockSegmentUi};
pub use dock_user_menu::{AppearanceMode, DockUserAppearance, DockUserMenu};
pub use drag_handle::DragHandle;
pub use emoji_picker::{
    EmojiArt, EmojiPicker, EmojiPickerResponse, EmojiPopoverResponse,
    catalog::{
        CustomEmoji, EmojiCategory, EmojiEntry, EmojiFilter, EmojiKeep, EmojiSelection,
        NativeEmoji, RECENT_EMOJI_LIMIT, SkinTone, add_recent_emoji, apply_skin_tone,
        bundled_emoji, filter_native_emoji, is_country_flag, parse_emoji_data, plain_glyph,
        resolve_emoji_keys, to_emoji_selection, to_hexcode,
    },
    emoji_image_uri, install_color_emoji, install_emoji_images,
    search::{EMOJI_SEARCH_LIMIT, IndexedEmoji, index_emoji, search_emoji, search_emoji_index},
    system_emoji_font,
};
#[cfg(feature = "code")]
pub use expression_field::{ExpressionField, ExpressionFieldResponse, ExpressionResult};
#[cfg(feature = "data-views")]
pub use facet_list::{
    FacetList, FacetListResponse, FacetOption, FacetPage, list_facet_options, order_ticked,
};
pub use feedback::{
    Banner, CopyButton, CopyResponse, EmptyState, EmptyVariant, FeedbackAction, FeedbackResponse,
    InlineError, SavePhase, SaveStatus,
};
pub use field::{
    Density, Field, FieldContext, FieldHelp, FieldReport, FieldResponse, FrameState, Issue,
    LabelLayout, Severity, Validation, ValidationMode, ValidationStatus, Validity,
    control_frame_shapes, paint_control_frame,
};
pub use field_value::PickResponse;
pub use file_field::{FileField, FileFieldItem, FileFieldResponse, restore_file_item};
pub use file_upload::{
    FileDrawing, FileDropOverlay, FileDropOverlayResponse, FileDropResponse, FileDropZone,
    FileRejection, FileStatus, FileUpload, FileUploadItem, FileUploadMove, FileUploadResponse,
    FileUploadVariant, FileValidator, FileVerdict, MultipleFileBehavior, OfferedFile,
    RejectionReason, file_drop_taken, file_glyph, format_bytes, is_file_type_accepted,
};
#[cfg(feature = "data-views")]
pub use filter::{
    FilterCondition, FilterConditionText, FilterField, FilterFieldType, FilterMatcher,
    FilterOperator, FilterOption, FilterRecordValue, FilterValue, NumberBounds,
    filter_condition_text, matches_filter_condition,
};
#[cfg(feature = "data-views")]
pub use filter_bar::{FilterBar, FilterBarResponse};
pub use find_bar::{FindBar, FindBarResponse, FindOption};
pub use fit::resolve_overflow_count;
pub use floating_toolbar::{FloatingToolbar, FloatingToolbarResponse};
pub use form::{Form, FormActions, FormBlocker, FormResponse, Problem};
pub use form_layout::{
    Arrangement, FormLayout, FormLayoutChange, FormLayoutDesigner, FormLayoutDesignerResponse,
    FormLayoutDirection, FormLayoutIssue, FormLayoutIssueReason, FormLayoutLocation,
    FormLayoutMode, FormLayoutNode, FormLayoutPaletteEntry, FormLayoutPlace, FormLayoutType,
    FormLayoutTypes, can_place_form_layout_node, find_form_layout_node, flatten_form_layout,
    insert_form_layout_node, list_form_layout_places, move_form_layout_node,
    next_form_layout_place, remove_form_layout_node, update_form_layout_node, validate_form_layout,
};
pub use four_side_property_strip::{
    BoxSide, FourSideLink, FourSidePropertyStrip, FourSideResponse, FourSideValueAlign, FourSides,
};
#[cfg(not(target_arch = "wasm32"))]
pub use git_graph::GitProcessRunner;
pub use git_graph::{
    GIT_GRAPH_BRANCH_FORMAT, GIT_GRAPH_LOG_FORMAT, GitBranch, GitBranchKind, GitChangeStats,
    GitCommandRunner, GitCommit, GitCommitLink, GitCommitLinks, GitGraph, GitGraphController,
    GitGraphLine, GitGraphResponse, GitGraphRow, GitGraphSource, GitLineKind, GitLogSource,
    GitPerson, GitRead, GitReadOptions, GitRef, GitRefKind, GitRepository, layout_git_graph,
    order_git_commits, read_git_branches, read_git_log,
};
pub use glyph::{AnimatedGlyph, Glyph, GlyphStroke};
pub use grid_size_picker::{GridSize, GridSizePicker, GridSizeResponse, move_grid_size};
pub use heading::Heading;
pub use host_links::{clear_host_links, host_link_followed, set_host_links};
pub use image::{Image, ImageResponse, ImageStatus};
#[cfg(feature = "canvas")]
pub use image_hotspots::{Hotspot, HotspotRect, ImageHotspots, ImageHotspotsResponse};
pub use inline_edit::{InlineEdit, InlineEditResponse};
pub use inline_text_field::{InlineTextField, InlineTextFieldResponse};
pub use input_group::{AddonAlign, InputGroup, InputGroupButton, InputGroupText};
#[cfg(feature = "code")]
pub use json::schema::{JsonSchema, JsonSchemaType};
pub use layered_layout::{
    DEFAULT_LAYER_GAP, DEFAULT_NODE_GAP, LayeredEdge, LayeredNode, LayeredPosition,
    layout_layered_graph,
};
pub use layout::{
    BarUi, Cluster, Columns, Grid, GridUi, Space, Stack, StatusBar, ToolbarItem, ToolbarOverflow,
    ToolbarRow, toolbar_separator,
};
pub use legend::{Legend, LegendItem, LegendLayout};
pub use list_row::{
    Leading, LeadingVariant, List, ListColumn, ListLoading, ListResponse, ListRow, ListRowContent,
    ListUi, RowVariant,
};
pub use list_view::{
    DragTrigger, DropPosition, ListMove, ListView, ListViewEntry, ListViewItem, ListViewResponse,
    ListViewSection, SelectionBehavior, SelectionMode,
};
pub use load_more::{LoadMore, LoadMoreResponse, load_more_text};
#[cfg(feature = "conversation")]
pub use markdown::{
    Markdown, MarkdownAlign, MarkdownBlock, MarkdownDocument, MarkdownInline, MarkdownList,
    MarkdownListItem, MarkdownRenderBlock, MarkdownResponse, MarkdownSource, MarkdownTable,
    MarkupImagePolicy, list_markdown_headings, markdown_plain_text, parse_markdown,
};
pub use masked_text_field::{MaskedTextField, MaskedTextFieldResponse};
#[cfg(feature = "math")]
pub use math_preview::{
    DEFAULT_MATH_MAX_LENGTH, MathDisplay, MathElement, MathField, MathFieldResponse, MathNode,
    MathPreview, MathPreviewResponse, MathRenderer, MathStatus, MathTypeset, math_markup,
    render_latex_math, sanitize_math_markup,
};
pub use measured_list::{MeasuredItem, MeasuredList, MeasuredListResponse};
pub use media_viewer::{MediaItem, MediaRenderer, MediaStatus, MediaViewer, MediaViewerResponse};
pub use menu::{
    ContextMenu, ContextMenuRequest, DropdownMenu, Menu, MenuItem, Menubar, MenubarUi, Select,
    context_menu,
};
pub use menu_entries::{MenuEntry, MenuEntryItem};
#[cfg(feature = "compare")]
pub use merge_view::{
    ConflictMarkers, MergeConflictResolution, MergeView, MergeViewResponse, MergeViewResult,
    merge_view_result,
};
#[cfg(feature = "conversation")]
pub use message_composer::{
    ComposerAction, ComposerControls, ComposerInsertion, ComposerInsertions, ComposerMenuEvent,
    ComposerMenuItem, ComposerMenuSection, ComposerMessage, ComposerOption, ComposerPaste,
    ComposerSelect, ComposerShortcuts, ComposerSuggestion, ComposerToggle, ComposerTrigger,
    InsertOutcome, MessageComposer, MessageComposerResponse, MessageToken, PasteAnswer,
    PastedElsewhere, TokenKind, TokenTrigger, TriggerAnswer, paste_files,
};
#[cfg(feature = "conversation")]
pub use message_reference::{
    MessageReference, MessageReferenceData, MessageReferenceLink, MessageReferencePresentation,
    MessageReferenceResolver, MessageReferenceResponse, MessageReferenceVariant,
};
#[cfg(feature = "conversation")]
pub use message_scroller::{
    MessageScroller, ScrollerEdge, ScrollerItem, ScrollerMode, ScrollerOpening, ScrollerResponse,
};
pub use navigation_menu::{
    NavigationLink, NavigationMenu, NavigationMenuResponse, NavigationMenuUi, NavigationPanel,
};
pub use navigation_rail::{
    NavigationRail, NavigationRailResponse, RailItem, RailUi, rail_count_text,
};
pub use number_field::{
    ANGLE_UNITS, CommitBehavior, Decimal, DecimalError, LENGTH_UNITS, NumberExpressionError,
    NumberExpressionProblem, NumberField, NumberFieldResponse, NumberReader, NumberUnit,
    NumberValue, Rounding, Stepper, read_number_expression,
};
pub use outline::{
    CurrentReason, NumberOptions, NumberStyle, Outline, OutlineHeading, OutlineResponse,
    format_outline_number,
};
pub use overflow_list::{CollapseFrom, OverflowList, OverflowResponse};
pub use overlay::{
    Close, CloseReason, Edge, InitialFocus, Placement, PlacementAlign, Side,
    announcer::{Announcer, Politeness},
    dialog::{
        BodyLayout, ConfirmDialog, ConfirmOutcome, Dialog, DialogAction, DialogActionKind,
        DialogControl, DialogFocus, DialogResponse, DialogSize,
    },
    disclosure::{Accordion, AccordionUi, Disclosure, DisclosureResponse, IndicatorPosition},
    draft::{ask_about_draft, has_draft, is_draft_asked_about},
    drawer::{Drawer, DrawerResponse, DrawerSize},
    hover_card::{HOVER_CARD_CLOSE_DELAY, HOVER_CARD_DELAY, HoverCard, HoverCardResponse},
    loading::{LoadingCard, LoadingPresentation, LoadingRegion, loading_overlay},
    popover::{POPOVER_ARROW_OFFSET, POPOVER_OFFSET, Popover, PopoverResponse},
    toast::{ToastContent, ToastKey, ToastOptions, ToastQueue, ToastRegion, ToastRegionResponse},
    tour::{Tour, TourResponse, TourStep, TourTarget},
    unsaved::{LeaveCheck, LeaveDecision, UnsavedChangesGuard, UnsavedEditor},
};
pub use pagination::{PageItem, Pagination, pagination_items};
#[cfg(feature = "pdf")]
pub use pdf_viewer::{
    PageAction, PdfAttachment, PdfAttachmentFile, PdfAttachmentKind, PdfDestination, PdfDocument,
    PdfDownload, PdfLinkTarget, PdfMenuEntries, PdfMenuTarget, PdfOutlineItem, PdfPageSpot,
    PdfPageTextRead, PdfPageViewport, PdfPosition, PdfRevealRect, PdfSearch, PdfSearchOptions,
    PdfSearchResult, PdfSearchStatus, PdfSelection, PdfStatus, PdfViewer, PdfViewerResponse,
    PdfZoom, pdf_zoom_levels, resolve_zoom_levels, resolve_zoom_percent, zoom_scale,
};
pub use people::{
    Avatar, AvatarGroup, AvatarKind, AvatarShape, AvatarVariant, Person, PresenceStatus,
    UserIdentity, color_index, initials,
};
pub use people_picker::{PeoplePicker, PeoplePickerResponse, PickerPerson};
pub use period_field::{PeriodField, PeriodFieldResponse, PeriodGranularity};
pub use picker::tree::ValueDisplay;
pub use picker::values::{ValueOption, ValueSelect, ValueSelectResponse};
pub use picker::{
    PickValue, PickerEntry, PickerOption, PickerSection, filter_picker_entries, picker_options,
};
#[cfg(feature = "picture-loader")]
pub use picture_loader::{
    PICTURE_MAX_BYTES, PICTURE_MAX_SIDE, PictureError, PictureSource, decode_picture,
    install_picture_decoder, install_picture_loader,
};
pub use pin_input::{PinInput, PinInputResponse, PinInputType};
#[cfg(feature = "data-views")]
pub use pivot_table::{
    PivotAggregate, PivotAggregateFn, PivotAggregates, PivotColumn, PivotField, PivotKey,
    PivotLayout, PivotResult, PivotRow, PivotSort, PivotSortTarget, PivotTable, PivotTableResponse,
    PivotTableState, PivotValue, pivot,
};
pub use problem_list::{ProblemList, ProblemListResponse};
pub use progress::{ProgressBar, Spinner};
pub use property_panel::{
    PropertyCard, PropertyDetails, PropertyDisclosureResponse, PropertyFilter, PropertyGroup,
    PropertyIconGroup, PropertyIconGroupVariant, PropertyInheritance, PropertyLabelLayout,
    PropertyPanel, PropertyPanelResponse, PropertyRow, PropertyRowResponse, PropertyScope,
    PropertyScopeResponse, PropertySection, PropertyStrip, PropertyStripCell,
};
pub use prose_table::{ColumnAlign, ProseColumn, ProseRow, ProseTable};
#[cfg(feature = "codes")]
pub use qr_code::{QrCode, QrErrorCorrection, QrSymbol, encode_qr};
pub use questionnaire::{
    Answers, Question, QuestionAnswer, QuestionChoice, QuestionStatus, Questionnaire,
    QuestionnaireResponse,
};
pub use rating_field::{RATING_MAX, Rating, RatingField, RatingStep, rating_pick};
pub use reaction_bar::{
    QUICK_EMOJI, Reaction, ReactionBar, ReactionPresentation, ReactionResponse, reaction_label,
    reaction_summary,
};
#[cfg(feature = "compare")]
pub use redline_compare::{
    RedlineCompare, RedlineCompareLayout, RedlineCompareResponse, RedlineDecision,
    RedlineDecisions, RedlineResolution,
};
#[cfg(feature = "data-views")]
pub use relation_columns::{
    RelationColumn, RelationColumns, RelationColumnsResponse, RelationDirection, RelationItem,
    RelationPath, choose_relation, resolve_relation_columns,
};
#[cfg(feature = "data-views")]
pub use relation_matrix::{
    ColumnLabels, MatrixItem, MatrixRelation, RelationAxis, RelationAxisAction, RelationAxisGroup,
    RelationAxisOperation, RelationCell, RelationKind, RelationMatrix, RelationMatrixResponse,
    set_relation, toggle_relation,
};
#[cfg(any(feature = "conversation", feature = "data-views"))]
pub use relative_time::describe_relative_time_in;
pub use relative_time::{Relation, RelativeDescription, RelativeTime, describe_relative_time};
#[cfg(feature = "rich-text")]
pub use rich_text::{
    BlockDirection, BlockHandle, FormatItem, FormatToolbar, InsertMenu, InsertMenuButton,
    InsertMenuItem, RichTextCommand, RichTextController, RichTextDocument, RichTextEditor,
    RichTextEditorResponse, RichTextError, SelectionToolbar, block_items, history_items,
    insert_items, mark_items, match_insert_items, wrap_items,
};
pub use rusty_theme::{self as theme, Flavor, Size, Theme};
pub use safe_url::{DEFAULT_URL_SCHEMES, is_safe_url};
pub use scroll_region::{
    EDGE_DISTANCE_CAP, EdgeDistances, OverviewMarker, ScrollAxis, ScrollRegion,
    ScrollRegionResponse, ScrollbarMode, ScrollbarVisibility, overview_segments, scroll_spy,
};
pub use search_field::{SearchField, SearchFieldResponse, SearchLabelLayout};
pub use search_pane::{
    ReplaceMode, SearchPane, SearchPaneResponse, SearchPaneState, SearchResult, SearchStatus,
};
pub use search_snippet::{SearchSnippet, SnippetContext, build_search_snippet};
pub use section::{ExpandToggle, Section, SectionHeader, SectionResponse};
pub use segmented_bar::{
    BarSize, Segment, SegmentShape, SegmentedBar, format_count, format_share, segment_shares,
};
pub use select_field::{ChipPlacement, SelectField, SelectFieldResponse, SelectValue};
pub use settings_dialog::{
    SETTINGS_WIDE, SettingsApplyMode, SettingsDialog, SettingsDialogResponse, SettingsDialogState,
    SettingsError, SettingsItem, SettingsPage, SettingsPane, SettingsResultGroup, SettingsSearch,
    SettingsSection, SettingsView, SettingsViewResponse, SettingsViewState, search_settings,
};
#[cfg(feature = "canvas")]
pub use signature_pad::{
    DrawnSignature, ImageSignature, SIGNATURE_SPACE, SignatureMode, SignaturePad,
    SignaturePadResponse, SignatureStroke, SignatureValue, format_signature_data_url,
    format_signature_svg, without_last_stroke,
};
pub use skeleton::{Skeleton, SkeletonShape, SkeletonText};
pub use split::{
    Orientation, Pane, Ratio, ResizeHandle, SplitResponse, SplitState, SplitView, Unit, fixed_split,
};
pub use split_tabs::{
    SplitTabs, SplitTabsDrop, SplitTabsGroup, SplitTabsMove, SplitTabsNode, SplitTabsResponse,
    SplitTabsSplit,
};
#[cfg(feature = "canvas")]
pub use state_machine_view::{
    SequenceContextMenu, SequenceDensity, SequenceGeometry, SequenceMenuTarget, SequenceSize,
    StateMachineGraph, StateMachineGraphResponse, StateMachineSequence,
    StateMachineSequenceResponse, StateMachineState, StateMachineTransition,
    StateMachineTransitionRequest,
};
pub use status_dot::StatusDot;
pub use step_list_editor::{
    EditorStep, StepColumn, StepListEditor, StepListResponse, StepMove, is_step_dirty,
    is_step_list_dirty, move_step, resolve_step_drop, resolve_step_move,
};
pub use steps::{Step, StepStatus, Steps, StepsResponse};
#[cfg(feature = "data-views")]
pub use table::{
    Aggregate, AggregateOf, CSV_BYTE_ORDER_MARK, CellChange, CellEditor, CellValue, CellWrap,
    ColumnFilter, ColumnFilterValue, ColumnGroup, ColumnLayout, ColumnPin, ColumnPosition,
    ColumnWidth, CsvOptions, EditHistory, GroupBy, InvalidDelimiter, RowMark, SortDescriptor,
    SortDirection, Table, TableColumn, TableMove, TableResponse, TableRevealMiss, TableSlot,
    TableState, apply_table_move, arrange_columns, column_filter_matches, compare_cell_values,
    filter_order, filter_set_text, format_csv, format_table_csv, move_column, next_sort,
    ordered_columns, read_cell_text, sort_order, step_column,
};
pub use tabs::{TabDrag, TabMove, TabRemoval, TabRemovalKind, Tabs, TabsResponse};
pub use tag_group::{Tag, TagGroup, TagGroupResponse, TagGroupSize};
pub use tags_input::{DuplicateMatch, TagsInput, TagsInputResponse};
pub use text::{Badge, BadgeVariant, Link, Separator, Shortcut, Underline};
#[cfg(feature = "compare")]
pub use text_diff::{
    InlineSegmentKind, InlineTextDiff, InlineTextDiffSegment, InlineTextDiffView, LineWidget,
    TextDiff, TextDiffChange, TextDiffCounts, TextDiffLayout, TextDiffLine, TextDiffParts,
    TextDiffResponse, inline_text_diff_excerpt, inline_word_diff, split_text_diff,
};
pub use text_field::{Input, TextField, TextFieldResponse, TextFieldType};
pub use text_mask::{MaskToken, default_mask_tokens};
pub use text_match::{
    MAX_MATCH_TERMS, MatchOptions, MatchRange, TextMatch, TextMatchQuery, find_term_ranges,
    is_word_match_at, normalize_match_text, split_match_terms, text_matches_terms, with_text_match,
};
pub use textarea::Textarea;
#[cfg(feature = "compare")]
pub use three_way_merge::{MergeChunk, MergeChunkKind, merge_three_way};
#[cfg(feature = "data-views")]
pub use time_zone_field::{TimeZoneField, time_zone_names};
#[cfg(feature = "data-views")]
pub use timeline::{
    Timeline, TimelineChange, TimelineChangeKind, TimelineDependency, TimelineItem,
    TimelineItemKind, TimelineResponse, TimelineRow, TimelineScale, TimelineView,
};
pub use tool_card::{ToolCard, ToolCardResponse};
pub use tooltip::{TooltipExt, TooltipVariant, tooltip, tooltip_with};
pub use trace::{Trace, TraceCollapsibleResponse, TraceIcon, TraceLine, TraceStatus, TraceUi};
#[cfg(feature = "data-views")]
pub use transfer_list::{
    TransferItem, TransferList, TransferListResponse, TransferSide, add_chosen_keys,
    can_step_chosen_keys, drop_chosen_keys, step_chosen_keys, step_shown_keys, transfer_count_text,
};
pub use tree::{
    CurrentMark, ExpandGlyph, LoadReason, RevealMiss, SelectedMark, Tree, TreeDraft,
    TreeDraftAction, TreeLabelPainter, TreeNode, TreeResponse, TreeRowLabel, TreeState,
};
#[cfg(feature = "compare")]
pub use tree_compare::{
    TreeCompare, TreeCompareEqual, TreeCompareLabel, TreeCompareResponse, TreeCompareSide,
};
pub use view_overlay::{ViewOverlay, ViewOverlayItem};
pub use voice_orb::{
    AudioLevel, AudioLevelOptions, VoiceOrb, VoiceOrbPattern, VoiceOrbSize, VoiceOrbState,
    measure_level,
};
pub use wizard::{Wizard, WizardCheck, WizardResponse, WizardStep};
pub use zoom_control::{
    DEFAULT_ZOOM_LEVELS, ZoomControl, ZoomPreset, ZoomResponse, find_next_zoom_level, format_zoom,
};

/// The README's examples, compiled as documentation tests.
#[cfg(all(doctest, feature = "charts"))]
#[doc = include_str!("../../../README.md")]
struct ReadmeExamples;
