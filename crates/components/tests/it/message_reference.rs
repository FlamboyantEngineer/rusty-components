//! Behaviour of record references, alone and in a message's text, driven by role and label as a
//! user would.

use egui::{OutputCommand, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable as _};

use rusty_components::{
    ChatPart, ChatParts, ChatTextFormat, ChatTextPart, Glyph, MessageReference,
    MessageReferenceData, MessageReferenceLink, MessageReferencePresentation,
    MessageReferenceVariant, MessageToken, TokenKind,
};

const EDITOR: Glyph = Glyph::outline("editor", "M4 4h16v16H4z");

fn presentation(label_link: bool) -> MessageReferencePresentation {
    MessageReferencePresentation {
        name: Some("Packing list".into()),
        href: Some("#note-4".into()),
        label_link,
        links: vec![
            MessageReferenceLink::new("Open in diagram editor", EDITOR, "#note-4/diagram"),
            MessageReferenceLink::new("Open in text editor", Glyph::PencilSquare, "#note-4/text")
                .external(true),
        ],
        description: Some("Shared".into()),
        ..MessageReferencePresentation::default()
    }
}

#[derive(Default)]
struct Alone {
    label_link: bool,
    opened: Vec<String>,
    removed: usize,
    urls: Vec<(String, bool)>,
}

fn alone(label_link: bool) -> Harness<'static, Alone> {
    Harness::builder()
        .with_size(egui::vec2(640.0, 200.0))
        .build_ui_state(
            |ui, state: &mut Alone| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let response = MessageReference::new("NOTE-4")
                    .presentation(presentation(state.label_link))
                    .removable(true)
                    .show(ui);
                state.opened.extend(response.opened);
                state.removed += usize::from(response.removed);
                state.urls.extend(opened_urls(ui));
            },
            Alone {
                label_link,
                ..Alone::default()
            },
        )
}

fn opened_urls(ui: &egui::Ui) -> Vec<(String, bool)> {
    ui.ctx().output(|output| {
        output
            .commands
            .iter()
            .filter_map(|command| match command {
                OutputCommand::OpenUrl(open) => Some((open.url.clone(), open.new_tab)),
                OutputCommand::CopyText(_)
                | OutputCommand::TextSelectionSettled(_)
                | OutputCommand::CopyImage(_) => None,
            })
            .collect()
    })
}

// RC-MESSAGE-REFERENCE-1.1, RC-MESSAGE-REFERENCE-1.2, RC-MESSAGE-REFERENCE-1.3: the label links to
// the record and each icon link opens it in one editor, named by its label, in order.
#[test]
fn follows_the_label_and_each_icon_link() {
    let mut harness = alone(true);
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Group, "NOTE-4 Packing list Shared");
    harness
        .get_by_role_and_label(Role::Link, "NOTE-4 Packing list")
        .click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Link, "Open in diagram editor")
        .click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Link, "Open in text editor")
        .click();
    harness.run_steps(2);
    assert_eq!(
        harness.state().opened,
        ["#note-4", "#note-4/diagram", "#note-4/text"]
    );
    // A relative address is the host's to follow: the platform would take it for a file.
    assert_eq!(harness.state().urls, Vec::<(String, bool)>::new());
    harness
        .get_by_role_and_label(Role::Button, "Remove NOTE-4")
        .click();
    harness.run_steps(2);
    assert_eq!(harness.state().removed, 1);
}

// RC-MESSAGE-REFERENCE-1.2: `label_link: false` keeps the label from linking; the icons still do.
#[test]
fn keeps_the_label_from_linking() {
    let mut harness = alone(false);
    harness.run_steps(2);
    assert!(
        harness
            .query_by_role_and_label(Role::Link, "NOTE-4 Packing list")
            .is_none()
    );
    harness.get_by_role_and_label(Role::Link, "Open in diagram editor");
    harness.get_by_role_and_label(Role::Link, "Open in text editor");
}

// RC-MESSAGE-REFERENCE-1.3: Tab reaches the label, then each icon link in turn.
#[test]
fn tabs_through_the_links_in_order() {
    let mut harness = alone(true);
    harness.run_steps(2);
    for name in [
        "NOTE-4 Packing list",
        "Open in diagram editor",
        "Open in text editor",
    ] {
        harness.key_press(egui::Key::Tab);
        harness.run_steps(2);
        assert!(
            harness.get_by_role_and_label(Role::Link, name).is_focused(),
            "{name}"
        );
    }
}

#[derive(Default)]
struct InText {
    format: Option<ChatTextFormat>,
    text: String,
    clicked: Vec<String>,
    urls: Vec<(String, bool)>,
}

fn lookup(reference: &MessageReferenceData) -> Option<MessageReferencePresentation> {
    (reference.id == "note-4").then(|| presentation(true))
}

fn in_text(text: &str, format: ChatTextFormat) -> Harness<'static, InText> {
    Harness::builder()
        .with_size(egui::vec2(640.0, 300.0))
        .build_ui_state(
            |ui, state: &mut InText| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let start = state.text.find("NOTE-4").unwrap_or(0);
                let mut token = MessageToken::new(TokenKind::Reference, "note-4", "NOTE-4");
                token.range = start..start + 6;
                let mut other = MessageToken::new(TokenKind::Reference, "note-9", "NOTE-9");
                if let Some(at) = state.text.find("NOTE-9") {
                    other.range = at..at + 6;
                }
                let parts = [ChatPart::Text(ChatTextPart {
                    text: state.text.clone(),
                    format: state.format,
                    tokens: vec![token, other],
                    ..ChatTextPart::default()
                })];
                let resolve: &dyn Fn(
                    &MessageReferenceData,
                ) -> Option<MessageReferencePresentation> = &lookup;
                let shown = ChatParts::new("m1", &parts).references(resolve).show(ui);
                state.clicked.extend(shown.clicked_link);
                state.urls.extend(opened_urls(ui));
            },
            InText {
                format: Some(format),
                text: text.to_owned(),
                ..InText::default()
            },
        )
}

// RC-CHAT-PARTS-2.4, RC-MESSAGE-REFERENCE-1.3: a reference token draws as its chip in both formats,
// with its icon links, whose relative address is reported and not opened; a reference the host does not know stays a pill of its label.
#[test]
fn draws_reference_chips_in_both_formats() {
    for format in [ChatTextFormat::Markdown, ChatTextFormat::Plain] {
        let mut harness = in_text("See NOTE-4 and NOTE-9 first", format);
        harness.run_steps(3);
        harness
            .get_by_role_and_label(Role::Link, "Open in text editor")
            .click();
        harness.run_steps(2);
        assert_eq!(harness.state().clicked, ["#note-4/text"], "{format:?}");
        assert_eq!(
            harness.state().urls,
            Vec::<(String, bool)>::new(),
            "{format:?}"
        );
        assert!(
            harness
                .query_by_role_and_label(Role::Link, "NOTE-9")
                .is_none()
        );
    }
}

// RC-CHAT-PARTS-2.4: inside a Markdown link the chip keeps no link of its own.
#[test]
fn drops_the_chip_links_inside_a_markdown_link() {
    let mut harness = in_text("[See NOTE-4 here](#outer)", ChatTextFormat::Markdown);
    harness.run_steps(3);
    assert!(
        harness
            .query_by_role_and_label(Role::Link, "Open in diagram editor")
            .is_none()
    );
    harness.get_by_role_and_label(Role::Link, "See NOTE-4 Packing list Shared here");
}

#[derive(Default)]
struct Flow {
    chip: Option<egui::Rect>,
    line: f32,
    clicked: Vec<String>,
}

// RC-MESSAGE-REFERENCE-1.5: a chip with icon links alone is one text line tall, so it keeps a
// wrapped row of words at their height.
#[test]
fn takes_one_line_of_text() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(640.0, 200.0))
        .build_ui_state(
            |ui, state: &mut Flow| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let mut job = egui::text::LayoutJob::default();
                let theme = rusty_theme::Theme::of(ui);
                job.append(
                    "Word",
                    0.0,
                    egui::TextFormat::simple(
                        theme.font(theme.tokens.font_size, rusty_theme::Weight::Regular),
                        theme.text(),
                    ),
                );
                state.line = ui.fonts_mut(|fonts| fonts.layout_job(job)).size().y;
                let response = MessageReference::new("NOTE-4")
                    .presentation(presentation(false))
                    .show(ui);
                state.chip = Some(response.response.rect);
            },
            Flow::default(),
        );
    harness.run_steps(2);
    let state = harness.state();
    let chip = state.chip.expect("drawn");
    assert!(
        (chip.height() - state.line).abs() < 0.5,
        "chip {} tall, line {}",
        chip.height(),
        state.line
    );
}

fn markdown_flow(width: f32) -> Harness<'static, Flow> {
    Harness::builder()
        .with_size(egui::vec2(width, 400.0))
        .build_ui_state(
            |ui, state: &mut Flow| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let text =
                    "Compare NOTE-4 with the others before the review tomorrow, then NOTE-4 again.";
                let tokens: Vec<MessageToken> = text
                    .match_indices("NOTE-4")
                    .map(|(start, label)| {
                        let mut token = MessageToken::new(TokenKind::Reference, "note-4", label);
                        token.range = start..start + label.len();
                        token
                    })
                    .collect();
                let resolve: &dyn Fn(
                    &MessageReferenceData,
                ) -> Option<MessageReferencePresentation> = &lookup;
                let shown = rusty_components::Markdown::new("flow", text)
                    .tokens(&tokens)
                    .references(resolve)
                    .show(ui);
                state.clicked.extend(shown.clicked_link);
            },
            Flow::default(),
        )
}

// RC-MARKDOWN-2.15, RC-MESSAGE-REFERENCE-1.5: Markdown draws a host's reference tokens as chips in
// a wrapping text; at every width each icon link keeps its own place, and a followed one is
// reported.
#[test]
fn flows_reference_chips_through_markdown() {
    let mut harness = markdown_flow(160.0);
    for width in (160..480).step_by(4) {
        harness.set_size(egui::vec2(width as f32, 400.0));
        harness.run_steps(3);
        let mut rects: Vec<egui::Rect> = Vec::new();
        for label in ["Open in diagram editor", "Open in text editor"] {
            let found: Vec<_> = harness
                .query_all_by_role_and_label(Role::Link, label)
                .map(|link| link.rect())
                .collect();
            assert_eq!(found.len(), 2, "width {width}");
            rects.extend(found);
        }
        for (index, rect) in rects.iter().enumerate() {
            assert!(rect.width() > 4.0, "width {width}: {rect:?}");
            for other in &rects[index + 1..] {
                assert!(
                    !rect.intersects(*other),
                    "width {width}: icons overlap, {rect:?} {other:?}"
                );
            }
        }
    }
    let mut harness = markdown_flow(220.0);
    harness.run_steps(3);
    harness
        .query_all_by_role_and_label(Role::Link, "Open in diagram editor")
        .nth(1)
        .expect("second chip")
        .click();
    harness.run_steps(2);
    assert_eq!(harness.state().clicked, ["#note-4/diagram".to_owned()]);
}

#[derive(Default)]
struct Options {
    variant: MessageReferenceVariant,
    menu: Option<String>,
    chip: Option<egui::Rect>,
    clicked: Vec<String>,
    urls: Vec<(String, bool)>,
}

fn with_options(variant: MessageReferenceVariant, menu: Option<&str>) -> Harness<'static, Options> {
    Harness::builder()
        .with_size(egui::vec2(480.0, 400.0))
        .build_ui_state(
            |ui, state: &mut Options| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let mut alone = presentation(false);
                alone.variant = state.variant;
                alone.links_menu.clone_from(&state.menu);
                state.chip = Some(
                    MessageReference::new("NOTE-4")
                        .presentation(alone)
                        .show(ui)
                        .response
                        .rect,
                );
                let text = "See NOTE-4 before lunch.";
                let mut token = MessageToken::new(TokenKind::Reference, "note-4", "NOTE-4");
                token.range = 4..10;
                let tokens = [token];
                let (variant, menu) = (state.variant, state.menu.clone());
                let resolve = move |reference: &MessageReferenceData| {
                    let mut shown = lookup(reference)?;
                    shown.variant = variant;
                    shown.links_menu.clone_from(&menu);
                    Some(shown)
                };
                let shown = rusty_components::Markdown::new("options", text)
                    .tokens(&tokens)
                    .references(&resolve)
                    .show(ui);
                state.clicked.extend(shown.clicked_link);
                state.urls.extend(opened_urls(ui));
            },
            Options {
                variant,
                menu: menu.map(str::to_owned),
                ..Options::default()
            },
        )
}

// RC-MESSAGE-REFERENCE-1.6: an inline reference draws no box, so it is narrower than its chip and
// still one text line tall, with its icon links.
#[test]
fn draws_an_inline_reference_without_its_box() {
    let mut chip = with_options(MessageReferenceVariant::Chip, None);
    chip.run_steps(2);
    let mut inline = with_options(MessageReferenceVariant::Inline, None);
    inline.run_steps(2);
    let (boxed, bare) = (
        chip.state().chip.expect("drawn"),
        inline.state().chip.expect("drawn"),
    );
    assert!(bare.width() < boxed.width(), "{bare:?} {boxed:?}");
    assert!((bare.height() - boxed.height()).abs() < 0.5);
    assert_eq!(
        inline
            .query_all_by_role_and_label(Role::Link, "Open in diagram editor")
            .count(),
        2
    );
}

// RC-MESSAGE-REFERENCE-1.7: with a links menu the icon links give way to one button named by the
// host's text, whose menu lists each link and follows the one chosen.
#[test]
fn puts_the_links_in_a_menu() {
    let mut harness = with_options(MessageReferenceVariant::Inline, Some("View in…"));
    harness.run_steps(2);
    assert!(
        harness
            .query_by_role_and_label(Role::Link, "Open in diagram editor")
            .is_none()
    );
    harness
        .query_all_by_role_and_label(Role::Button, "View in…")
        .nth(1)
        .expect("the Markdown chip's menu button")
        .click();
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::MenuItem, "Open in diagram editor");
    harness
        .get_by_role_and_label(Role::MenuItem, "Open in text editor")
        .click();
    harness.run_steps(3);
    assert_eq!(harness.state().urls, Vec::<(String, bool)>::new());
    assert_eq!(harness.state().clicked, ["#note-4/text".to_owned()]);
}

// RC-MESSAGE-REFERENCE-1.7: the links menu opens as the reference's context menu too.
#[test]
fn opens_the_links_menu_as_a_context_menu() {
    let mut harness = with_options(MessageReferenceVariant::Chip, Some("Open in…"));
    harness.run_steps(2);
    let button = harness
        .query_all_by_role_and_label(Role::Button, "Open in…")
        .nth(1)
        .expect("the Markdown chip's menu button")
        .rect();
    // On the chip's label, left of its menu button.
    let target = button.left_center() - egui::vec2(20.0, 0.0);
    harness.hover_at(target);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: target,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    harness.run_steps(3);
    harness
        .get_by_role_and_label(Role::MenuItem, "Open in diagram editor")
        .click();
    harness.run_steps(3);
    assert_eq!(harness.state().clicked, ["#note-4/diagram".to_owned()]);
}

// RC-MESSAGE-REFERENCE-1.4: alone, the chip is framed on the field fill in a 1 px field border at
// the default radius, its text 0.375 em in; `removable` adds a button named "Remove <label>"
// that `removed` reports.
#[test]
fn a_chip_alone_is_framed_and_removable() {
    let mut harness = alone(true);
    harness.run_steps(2);
    let tokens = rusty_theme::Theme::of_ctx(&harness.ctx).tokens;
    let frame = harness
        .output()
        .shapes
        .iter()
        .find_map(|clipped| {
            if let egui::Shape::Rect(rect) = &clipped.shape
                && rect.fill == tokens.field_fill.color()
                && rect.stroke.width > 0.0
            {
                Some(rect.clone())
            } else {
                None
            }
        })
        .expect("the chip's frame");
    assert_eq!(
        frame.stroke,
        egui::Stroke::new(1.0, tokens.field_border.color())
    );
    assert_eq!(frame.corner_radius, rusty_theme::radius(tokens.radius));
    let label = crate::drawing::painted_texts(&harness)
        .into_iter()
        .find(|text| text.text.starts_with("NOTE-4"))
        .expect("the label");
    let inset = (tokens.font_size * 0.375).round() + 1.0;
    assert!(
        (label.rect.left() - frame.rect.left() - inset).abs() < 0.5,
        "{:?} in {:?}",
        label.rect,
        frame.rect
    );
    let remove = harness.get_by_role_and_label(Role::Button, "Remove NOTE-4");
    assert!(
        frame.rect.contains_rect(remove.rect().shrink(0.5)),
        "inside the chip"
    );
    remove.click();
    harness.run_steps(2);
    assert_eq!(harness.state().removed, 1);
}

// RC-LINK-1.3: a reference and its icon link to an address that would run as script open nothing;
// the press is still reported.
#[test]
fn a_reference_to_a_script_address_opens_nothing() {
    let script = "javascript:alert(1)";
    let mut harness = Harness::builder()
        .with_size(egui::vec2(640.0, 200.0))
        .build_ui_state(
            |ui, (opened, urls): &mut (Vec<String>, Vec<(String, bool)>)| {
                let response = MessageReference::new("NOTE-4")
                    .presentation(MessageReferencePresentation {
                        href: Some(script.into()),
                        links: vec![MessageReferenceLink::new("Open", EDITOR, script)],
                        ..presentation(true)
                    })
                    .show(ui);
                opened.extend(response.opened);
                urls.extend(opened_urls(ui));
            },
            Default::default(),
        );
    harness.run_steps(2);
    for name in ["NOTE-4 Packing list", "Open"] {
        harness.get_by_role_and_label(Role::Link, name).click();
        harness.run_steps(2);
    }
    let (opened, urls) = harness.state();
    assert_eq!(opened.as_slice(), [script, script]);
    assert!(urls.is_empty(), "{urls:?}");
}

// RC-MESSAGE-REFERENCE-1.2, 1.3, 1.7: an address with a scheme, a host's own included, is opened
// from the label, an icon link and the links menu, in a new tab when it is external or on the web.
#[test]
fn opens_addresses_with_a_scheme() {
    for menu in [None, Some("Open in…")] {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(640.0, 300.0))
            .build_ui_state(
                |ui, (opened, urls): &mut (Vec<String>, Vec<(String, bool)>)| {
                    let response = MessageReference::new("NOTE-4")
                        .presentation(MessageReferencePresentation {
                            href: Some("https://notes.example/4".into()),
                            links: vec![
                                MessageReferenceLink::new("Desk", EDITOR, "desk:note-4"),
                                MessageReferenceLink::new("Window", EDITOR, "desk:note-4/window")
                                    .external(true),
                            ],
                            links_menu: menu.map(str::to_owned),
                            ..presentation(true)
                        })
                        .show(ui);
                    opened.extend(response.opened);
                    urls.extend(opened_urls(ui));
                },
                Default::default(),
            );
        harness.run_steps(2);
        harness
            .get_by_role_and_label(Role::Link, "NOTE-4 Packing list")
            .click();
        harness.run_steps(2);
        for name in ["Desk", "Window"] {
            if let Some(menu) = menu {
                harness.get_by_role_and_label(Role::Button, menu).click();
                harness.run_steps(3);
                harness.get_by_role_and_label(Role::MenuItem, name).click();
            } else {
                harness.get_by_role_and_label(Role::Link, name).click();
            }
            harness.run_steps(3);
        }
        let (opened, urls) = harness.state();
        let expected = [
            ("https://notes.example/4", true),
            ("desk:note-4", false),
            ("desk:note-4/window", true),
        ];
        assert_eq!(opened.as_slice(), expected.map(|(url, _)| url), "{menu:?}");
        assert_eq!(
            urls.as_slice(),
            expected.map(|(url, new_tab)| (url.to_owned(), new_tab)),
            "{menu:?}"
        );
    }
}
