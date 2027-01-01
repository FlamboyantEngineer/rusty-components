//! The widgets' behaviour tests, one module per file, in one test executable: a file of its own
//! under `tests/` would be one more executable to link. `cargo test --test it table::` runs one
//! module. A module of widgets behind a feature carries that feature's `cfg`.

#[cfg(feature = "canvas")]
mod annotation_layer;
mod asset_picker;
mod assistive;
mod attachment;
mod attribution;
mod bad_sizes;
#[cfg(feature = "data-views")]
mod board;
#[cfg(feature = "data-views")]
mod calendar_view;
mod cards;
mod cascader_field;
mod character_grid;
#[cfg(feature = "charts")]
mod chart_hostile;
#[cfg(feature = "charts")]
mod chart_view;
#[cfg(feature = "charts")]
mod charts;
#[cfg(feature = "conversation")]
mod chat;
#[cfg(feature = "conversation")]
mod chat_activity;
#[cfg(feature = "conversation")]
mod chat_approval_picker;
#[cfg(feature = "conversation")]
mod chat_controller;
#[cfg(feature = "conversation")]
mod chat_list;
#[cfg(all(feature = "conversation", feature = "math"))]
mod chat_math;
#[cfg(feature = "conversation")]
mod chat_message_actions;
#[cfg(feature = "conversation")]
mod chat_model_picker;
#[cfg(feature = "conversation")]
mod chat_parts;
#[cfg(feature = "conversation")]
mod chat_question;
#[cfg(feature = "conversation")]
mod chat_seen;
#[cfg(feature = "conversation")]
mod chat_session_info;
#[cfg(feature = "conversation")]
mod chat_stream;
#[cfg(feature = "conversation")]
mod chat_tool_call;
#[cfg(feature = "conversation")]
mod chat_transcript;
#[cfg(feature = "conversation")]
mod chat_voice;
mod checkbox_matrix;
#[cfg(feature = "code")]
mod code_block;
#[cfg(feature = "code")]
mod code_editor;
#[cfg(feature = "code")]
mod code_field;
mod code_fields;
#[cfg(feature = "codes")]
mod codes;
mod collections;
mod color_field;
#[cfg(feature = "charts")]
mod color_legend;
mod combobox;
mod command_palette;
#[cfg(feature = "conversation")]
mod comment_composer;
#[cfg(feature = "conversation")]
mod comment_images;
#[cfg(all(feature = "conversation", feature = "math"))]
mod comment_math;
#[cfg(feature = "conversation")]
mod comment_thread;
#[cfg(feature = "compare")]
mod compare_blocks;
mod completion_list;
#[cfg(feature = "conversation")]
mod composer_hooks;
#[cfg(feature = "conversation")]
mod composer_insertions;
#[cfg(feature = "data-views")]
mod condition_builder;
mod context_menus;
#[cfg(feature = "data-views")]
mod dashboard_grid;
mod date_time_field;
#[cfg(feature = "canvas")]
mod diagram_canvas;
mod display;
mod dock_edges;
mod dock_user_menu;
#[cfg(feature = "data-views")]
mod drag_escape;
mod drags;
mod drawing;
mod editing;
mod emoji_picker;
#[cfg(feature = "code")]
mod expression_field;
#[cfg(feature = "data-views")]
mod facet_list;
mod features;
mod feedback_drawing;
#[cfg(all(feature = "code", feature = "rich-text", feature = "data-views"))]
mod field_records;
#[cfg(all(
    feature = "canvas",
    feature = "conversation",
    feature = "data-views",
    feature = "rich-text"
))]
mod field_rows;
#[cfg(feature = "conversation")]
mod file_drops;
#[cfg(feature = "conversation")]
mod file_pastes;
mod file_upload;
#[cfg(feature = "data-views")]
mod filter_bar;
mod fingers;
mod first_frame;
mod floating_toolbar;
mod focus;
mod form;
mod form_layout;
mod forms;
mod git_graph;
mod glyphs;
#[cfg(all(feature = "code", feature = "rich-text"))]
mod hidden_editors;
#[cfg(feature = "conversation")]
mod host_links;
#[cfg(feature = "canvas")]
mod image_hotspots;
mod layout_corners;
mod layouts;
mod leaving;
#[cfg(feature = "conversation")]
mod link_schemes;
mod lists;
mod locked_fields;
#[cfg(feature = "conversation")]
mod markdown;
#[cfg(feature = "math")]
mod math_preview;
mod measured_list;
#[cfg(feature = "charts")]
mod measurement_charts;
mod media_viewer;
mod menus;
#[cfg(feature = "compare")]
mod merge_view;
#[cfg(feature = "conversation")]
mod message_composer;
#[cfg(feature = "conversation")]
mod message_reference;
#[cfg(feature = "conversation")]
mod message_reference_link;
#[cfg(feature = "conversation")]
mod message_scroller;
mod motion;
mod multi_date_field;
mod navigation;
mod number_field;
mod number_values;
mod overlay_drawing;
mod overlay_rules;
mod overlays;
#[cfg(feature = "pdf")]
mod pdf_viewer;
mod people;
mod people_picker;
mod period_field;
#[cfg(feature = "data-views")]
mod pivot_table;
mod presses;
mod property_panel;
#[cfg(feature = "compare")]
mod redline_compare;
#[cfg(feature = "data-views")]
mod relation_columns;
#[cfg(feature = "data-views")]
mod relation_matrix;
mod relative_date_field;
mod repeated_labels;
#[cfg(all(feature = "persistence", feature = "code"))]
mod restart;
#[cfg(feature = "rich-text")]
mod rich_text_blocks;
#[cfg(feature = "rich-text")]
mod rich_text_editor;
#[cfg(feature = "rich-text")]
mod rich_text_export;
mod right_to_left;
#[cfg(feature = "canvas")]
mod scaled_canvas;
mod scroll_collections;
mod seek_bar;
mod select_field;
#[cfg(all(feature = "canvas", feature = "conversation", feature = "data-views"))]
mod selection_fill;
mod settings_dialog;
mod shadcn_looks;
mod shell;
#[cfg(feature = "charts")]
mod signal_charts;
#[cfg(feature = "canvas")]
mod signature_pad;
mod simple_fields;
mod split_tabs;
#[cfg(feature = "canvas")]
mod state_machine_sequence;
#[cfg(feature = "canvas")]
mod state_machine_view;
mod step_list_editor;
mod support;
#[cfg(feature = "data-views")]
mod table;
#[cfg(feature = "data-views")]
mod table_interaction;
mod tabs;
#[cfg(feature = "compare")]
mod text_diff;
mod text_fields;
#[cfg(feature = "conversation")]
mod text_references;
mod theme;
#[cfg(feature = "data-views")]
mod time_zone_field;
#[cfg(feature = "data-views")]
mod timeline;
#[cfg(feature = "data-views")]
mod transfer_list;
mod tree;
#[cfg(feature = "compare")]
mod tree_compare;
mod tree_rows;
#[cfg(feature = "code")]
mod typing;
mod value_select;
mod view_overlay;
mod voice_orb;
#[cfg(feature = "conversation")]
mod web_links;
mod widget_drawing;
mod widgets;
mod wizard;
mod zoomed_presses;
