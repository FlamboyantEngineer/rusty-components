# Specifications

Each file specifies one area. A requirement has an id, `RC-<AREA>-<n>.<m>`, which the code and
the tests that check it name. A behaviour change updates its requirement and its tests in the
same pull request.

| File | Area |
| --- | --- |
| [FEATURES.md](FEATURES.md) | Cargo features: the widgets and data each one adds |
| [THEME.md](THEME.md) | Tokens from ui-components, egui styles, fonts |
| [GLYPHS.md](GLYPHS.md) | Built-in glyphs |
| [FOCUS.md](FOCUS.md) | Keyboard focus rings |
| [MOTION.md](MOTION.md) | Transitions and loops, reduced motion |
| [BUTTON.md](BUTTON.md) | Button, toggle button, button group |
| [TEXT.md](TEXT.md) | Link, badge, shortcut, separator |
| [CHOICE.md](CHOICE.md) | Checkbox, radio, switch, segmented choice, tabs |
| [TOOLTIP.md](TOOLTIP.md) | Tooltip |
| [MENU.md](MENU.md) | Menu rows, dropdown menu, context menu, menubar, select |
| [FIELD.md](FIELD.md) | Field layout, control frame, validation |
| [TEXT-FIELD.md](TEXT-FIELD.md) | Input, text field |
| [TEXTAREA.md](TEXTAREA.md) | Textarea |
| [INPUT-GROUP.md](INPUT-GROUP.md) | Input group |
| [INLINE-TEXT-FIELD.md](INLINE-TEXT-FIELD.md) | Inline text field |
| [SEARCH-FIELD.md](SEARCH-FIELD.md) | Search field |
| [COMBOBOX.md](COMBOBOX.md) | Combobox, combobox field, picker options |
| [SELECT-FIELD.md](SELECT-FIELD.md) | Select field |
| [DATE.md](DATE.md) | The calendar day dates are made of |
| [DATE-TIME-FIELD.md](DATE-TIME-FIELD.md) | Date time field |
| [MULTI-DATE-FIELD.md](MULTI-DATE-FIELD.md) | Multi date field |
| [RELATIVE-DATE-FIELD.md](RELATIVE-DATE-FIELD.md) | Relative date field |
| [PERIOD-FIELD.md](PERIOD-FIELD.md) | Period field |
| [TIME-ZONE-FIELD.md](TIME-ZONE-FIELD.md) | Time zone field |
| [COLOR-FIELD.md](COLOR-FIELD.md) | Color field |
| [CASCADER-FIELD.md](CASCADER-FIELD.md) | Cascader field |
| [PEOPLE-PICKER.md](PEOPLE-PICKER.md) | People picker |
| [FILE-UPLOAD.md](FILE-UPLOAD.md) | File upload |
| [FILE-FIELD.md](FILE-FIELD.md) | File field |
| [SIGNATURE-PAD.md](SIGNATURE-PAD.md) | Signature pad |
| [ASSET-PICKER.md](ASSET-PICKER.md) | Asset picker |
| [TIMELINE.md](TIMELINE.md) | Timeline |
| [GIT-GRAPH.md](GIT-GRAPH.md) | Git graph, its reading from Git and its controller |
| [CALENDAR-VIEW.md](CALENDAR-VIEW.md) | Calendar view |
| [BOARD.md](BOARD.md) | Board |
| [DASHBOARD-GRID.md](DASHBOARD-GRID.md) | Dashboard grid |
| [RELATION-MATRIX.md](RELATION-MATRIX.md) | Relation matrix |
| [TABLE.md](TABLE.md) | Table |
| [PIVOT-TABLE.md](PIVOT-TABLE.md) | Pivot table |
| [BOOLEAN-FIELD.md](BOOLEAN-FIELD.md) | Boolean field |
| [CHECKBOX-MATRIX.md](CHECKBOX-MATRIX.md) | Checkboxes in rows and columns |
| [CHOICE-GROUP.md](CHOICE-GROUP.md) | Choice group, radio group, multiple choice |
| [RATING-FIELD.md](RATING-FIELD.md) | Rating field, rating |
| [PIN-INPUT.md](PIN-INPUT.md) | Pin input |
| [MASKED-TEXT-FIELD.md](MASKED-TEXT-FIELD.md) | Masked text field |
| [COLOR-SWATCH.md](COLOR-SWATCH.md) | Color swatch, swatch picker, swatch button |
| [GRID-SIZE-PICKER.md](GRID-SIZE-PICKER.md) | Grid size picker |
| [INLINE-EDIT.md](INLINE-EDIT.md) | Inline edit |
| [TAG-GROUP.md](TAG-GROUP.md) | Tag group |
| [TAGS-INPUT.md](TAGS-INPUT.md) | Tags input |
| [FIND-BAR.md](FIND-BAR.md) | Find bar |
| [SEARCH-PANE.md](SEARCH-PANE.md) | Search pane, search snippet |
| [FORM.md](FORM.md) | Form |
| [PROBLEM-LIST.md](PROBLEM-LIST.md) | Problem list |
| [FORM-LAYOUT.md](FORM-LAYOUT.md) | Form layout and its designer |
| [PROPERTY-PANEL.md](PROPERTY-PANEL.md) | Property panel, scope, sections, groups, cards, rows, strips and icon groups |
| [SETTINGS-DIALOG.md](SETTINGS-DIALOG.md) | Settings view and settings dialog |
| [FOUR-SIDE-PROPERTY-STRIP.md](FOUR-SIDE-PROPERTY-STRIP.md) | Four-side property strip |
| [WIZARD.md](WIZARD.md) | Wizard |
| [QUESTIONNAIRE.md](QUESTIONNAIRE.md) | Questionnaire |
| [FILTER-BAR.md](FILTER-BAR.md) | Filter bar, the filter model and matching |
| [CONDITION-BUILDER.md](CONDITION-BUILDER.md) | Condition builder: nested groups of filter rules and their matcher |
| [FLOATING-TOOLBAR.md](FLOATING-TOOLBAR.md) | Floating toolbar over a selection |
| [COMMAND-PALETTE.md](COMMAND-PALETTE.md) | Command palette, its ranking and pages |
| [CODE-BLOCK.md](CODE-BLOCK.md) | Code block, syntax presets and terminals |
| [CODE-EDITOR.md](CODE-EDITOR.md) | Code editor |
| [COMPLETION-LIST.md](COMPLETION-LIST.md) | Completion list and completion matching |
| [EXPRESSION-FIELD.md](EXPRESSION-FIELD.md) | Expression field |
| [MATH-PREVIEW.md](MATH-PREVIEW.md) | Math preview, math field and the MathML allow-list |
| [ATTACHMENT.md](ATTACHMENT.md) | Attachments, attachment lists and composed attachments |
| [IMAGE-HOTSPOTS.md](IMAGE-HOTSPOTS.md) | Image hotspots and the shared zoomable viewport |
| [MEDIA-VIEWER.md](MEDIA-VIEWER.md) | The media viewer lightbox |
| [PDF-VIEWER.md](PDF-VIEWER.md) | PDF viewer |
| [DIFF.md](DIFF.md) | Line, word and sequence diffs |
| [TEXT-DIFF.md](TEXT-DIFF.md) | The text diff and the inline text diff |
| [TREE-COMPARE.md](TREE-COMPARE.md) | Two hierarchies aligned row by row |
| [MERGE-VIEW.md](MERGE-VIEW.md) | The three-way merge view |
| [REDLINE-COMPARE.md](REDLINE-COMPARE.md) | Rich documents compared block by block |
| [MARKDOWN.md](MARKDOWN.md) | Markdown parsed and drawn as prose |
| [RICH-TEXT-EDITOR.md](RICH-TEXT-EDITOR.md) | A field for formatted text on the canvist engine |
| [COMMENT-COMPOSER.md](COMMENT-COMPOSER.md) | Comment box with submit, cancel and `@` mentions |
| [COMMENT-THREAD.md](COMMENT-THREAD.md) | Comments on an anchor: replies, resolve, edit, delete and activity |
| [CHAT-TRANSCRIPT.md](CHAT-TRANSCRIPT.md) | Conversation feed, chat messages, parts and grouping |
| [MESSAGE-SCROLLER.md](MESSAGE-SCROLLER.md) | Message viewport: opening, anchoring, following, jump buttons |
| [MESSAGE-COMPOSER.md](MESSAGE-COMPOSER.md) | Chat message box: sending, pending, editing, recall, controls row |
| [CHAT-ACTIVITY.md](CHAT-ACTIVITY.md) | Assistant reasoning, groups of steps, plans and the status line |
| [CHAT-TOOL-CALL.md](CHAT-TOOL-CALL.md) | Tool call cards and rows: status, JSON body, approvals |
| [CHAT-SOURCES.md](CHAT-SOURCES.md) | Cited sources, citation markers and their previews |
| [CHAT-QUESTION.md](CHAT-QUESTION.md) | Cards of questions: options, Other, free text, tabs, summaries |
| [CHAT-MESSAGE-ACTIONS.md](CHAT-MESSAGE-ACTIONS.md) | A message's commands: bar, context menu, feedback, reactions |
| [CHAT-APPROVAL-PICKER.md](CHAT-APPROVAL-PICKER.md) | Choosing how much an assistant may do without asking |
| [CHAT-MODEL-PICKER.md](CHAT-MODEL-PICKER.md) | Choosing the model and reasoning effort in a composer |
| [CHAT-STREAM.md](CHAT-STREAM.md) | Chat messages as data, and the reducer folding a streamed reply |
| [CHAT-CONTROLLER.md](CHAT-CONTROLLER.md) | The chat controller: sending, streaming, queue, responses, history, uploads, voice |
| [CHAT-VOICE.md](CHAT-VOICE.md) | Live voice in a chat: session, start button, bar, meter, options, spoken turns |
| [CHAT.md](CHAT.md) | The chat: header, transcript, thinking line, composer and disclaimer |
| [CHAT-PARTS.md](CHAT-PARTS.md) | A message's parts: text, agent steps, sources, files, code, diffs |
| [MESSAGE-REFERENCE.md](MESSAGE-REFERENCE.md) | A record's chip: host content, label link, icon links, removal |
| [CHAT-LIST.md](CHAT-LIST.md) | Conversations to open: rows, search, selection, loading, menus |
| [NUMBER-FIELD.md](NUMBER-FIELD.md) | Number field: exact decimals and numbers of any type, units, calculations |
| [PROGRESS.md](PROGRESS.md) | Spinner, progress bar, seek bar |
| [VOICE-ORB.md](VOICE-ORB.md) | Voice orb: an animated picture of a voice, and reading a level |
| [LEGEND.md](LEGEND.md) | Legend: marks, texts and values |
| [VIEW-OVERLAY.md](VIEW-OVERLAY.md) | Controls and notes over a canvas, a 3D view, a map or a picture |
| [TOOL-CARD.md](TOOL-CARD.md) | A card over a view for a tool in use |
| [LAYOUT.md](LAYOUT.md) | Stack, cluster, grid, toolbar row, status bar |
| [SPLIT.md](SPLIT.md) | Resize handle, split view, fixed split |
| [SPLIT-TABS.md](SPLIT-TABS.md) | Split tabs: tabs in views side by side or stacked, dragged between views |
| [DOCK-PANEL.md](DOCK-PANEL.md) | Dock panel |
| [OVERLAY.md](OVERLAY.md) | Shared overlay placement, Escape order and focus |
| [DISCLOSURE.md](DISCLOSURE.md) | Disclosure, accordion |
| [POPOVER.md](POPOVER.md) | Popover |
| [HOVER-CARD.md](HOVER-CARD.md) | Hover card |
| [DIALOG.md](DIALOG.md) | Dialog, confirmation |
| [UNSAVED-CHANGES.md](UNSAVED-CHANGES.md) | Unsaved changes guard |
| [DRAWER.md](DRAWER.md) | Drawer |
| [TOAST.md](TOAST.md) | Toast queue, region and list |
| [ANNOTATION-LAYER.md](ANNOTATION-LAYER.md) | Annotation layer and margin |
| [DIAGRAM-CANVAS.md](DIAGRAM-CANVAS.md) | Diagram canvas, edge routes and outline |
| [STATE-MACHINE-VIEW.md](STATE-MACHINE-VIEW.md) | State machine graph, layered layout and ordered sequence |
| [ANNOUNCER.md](ANNOUNCER.md) | Live-region announcer |
| [LOADING-OVERLAY.md](LOADING-OVERLAY.md) | Loading card, overlay and region |
| [TOUR.md](TOUR.md) | Tour |
| [CHART.md](CHART.md) | Bar, line, donut, scatter, event and linked line charts, calendar heatmap, sparkline |
| [BREADCRUMB.md](BREADCRUMB.md) | Breadcrumb |
| [OVERFLOW-LIST.md](OVERFLOW-LIST.md) | Overflow list |
| [NAVIGATION-MENU.md](NAVIGATION-MENU.md) | Navigation menu |
| [ACTION-ROW.md](ACTION-ROW.md) | Action row |
| [ZOOM-CONTROL.md](ZOOM-CONTROL.md) | Zoom control |
| [DRAG-HANDLE.md](DRAG-HANDLE.md) | Drag handle |
| [TRACE.md](TRACE.md) | Trace |
| [REACTION-BAR.md](REACTION-BAR.md) | Reaction bar |
| [LIST-ROW.md](LIST-ROW.md) | List, list row, row content, list view |
| [MEASURED-LIST.md](MEASURED-LIST.md) | A long list of items of any height, drawn near the view |
| [CARD.md](CARD.md) | Card, card grid |
| [ATTRIBUTION.md](ATTRIBUTION.md) | Attribution |
| [CONTENT.md](CONTENT.md) | Marker, label, meta line, skeleton |
| [CONVERSATION.md](CONVERSATION.md) | Bubble, message |
| [FEEDBACK.md](FEEDBACK.md) | Inline error, banner, save status, empty state, copy button |
| [SECTION.md](SECTION.md) | Section header, section, headings, expand toggle |
| [PEOPLE.md](PEOPLE.md) | Avatar, avatar group, user identity |
| [STEPS.md](STEPS.md) | Steps, description list, relative time |
| [COLLECTIONS.md](COLLECTIONS.md) | Prose table, segmented bar, pagination, load more |
| [CONTENT-MEDIA.md](CONTENT-MEDIA.md) | Image, text match |
| [SCROLL-REGION.md](SCROLL-REGION.md) | Scroll region |
| [OUTLINE.md](OUTLINE.md) | Outline, outline numbers |
| [NAVIGATION-RAIL.md](NAVIGATION-RAIL.md) | Navigation rail |
| [CAROUSEL.md](CAROUSEL.md) | Carousel |
| [TRANSFER-LIST.md](TRANSFER-LIST.md) | Transfer list |
| [TREE.md](TREE.md) | Tree |
| [FACET-LIST.md](FACET-LIST.md) | Facet list |
| [RELATION-COLUMNS.md](RELATION-COLUMNS.md) | Relation columns |
| [STEP-LIST-EDITOR.md](STEP-LIST-EDITOR.md) | Step list editor |
| [CHARACTER-GRID.md](CHARACTER-GRID.md) | Character grid |
| [EMOJI-PICKER.md](EMOJI-PICKER.md) | Emoji picker |
| [QR-CODE.md](QR-CODE.md) | QR code |
| [BARCODE.md](BARCODE.md) | Barcode |
| [LABS.md](LABS.md) | Labs and showcases |

Every widget follows the ui-components component of the same name: its spec there
(`specs/<NAME>.md`) and its reference partial (`labs/reference/<name>.css`) are the behaviour and
drawing reference. Where this library differs, its spec says so.
