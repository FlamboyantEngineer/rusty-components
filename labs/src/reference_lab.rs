//! The record reference chips of Chat Parts: a record that opens in several editors shows one icon
//! link per editor after its label, and the host can keep the label from linking.

use egui::Ui;
use rusty_components::{
    ChatPart, ChatParts, ChatTextFormat, ChatTextPart, Glyph, Markdown, MessageReference,
    MessageReferenceData, MessageReferenceLink, MessageReferencePresentation,
    MessageReferenceVariant, MessageToken, TokenKind,
};

use crate::section::{caption, section};

/// A canvas with two connected boxes: the host's glyph for its diagram editor.
const DIAGRAM_EDITOR: Glyph = Glyph::outline(
    "diagram-editor",
    "M4 4h6a1 1 0 0 1 1 1v3a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z \
     M15 15h5a1 1 0 0 1 1 1v3a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-3a1 1 0 0 1 1-1z \
     M6.5 9v4.5a1.5 1.5 0 0 0 1.5 1.5h6",
);

/// Lines of text beside a pencil: the host's glyph for its text editor.
const TEXT_EDITOR: Glyph = Glyph::outline(
    "text-editor",
    "M4 6h10 M4 10h8 M4 14h5 M4 18h4 M13 19l1-3.5 5.5-5.5 2.5 2.5-5.5 5.5z",
);

/// The two editors a sample record opens in.
fn editor_links(record: &str) -> Vec<MessageReferenceLink> {
    vec![
        MessageReferenceLink::new(
            "Open in diagram editor",
            DIAGRAM_EDITOR,
            format!("#{record}/diagram"),
        ),
        MessageReferenceLink::new(
            "Open in text editor",
            TEXT_EDITOR,
            format!("#{record}/text"),
        ),
    ]
}

/// The host's lookup of the sample records by id.
fn lookup(reference: &MessageReferenceData) -> Option<MessageReferencePresentation> {
    match reference.id.as_str() {
        "sketch-3" => Some(MessageReferencePresentation {
            name: Some("Garden layout".into()),
            href: Some("#sketch-3".into()),
            links: editor_links("sketch-3"),
            description: Some("Sketch".into()),
            ..MessageReferencePresentation::default()
        }),
        "plan-7" => Some(MessageReferencePresentation {
            name: Some("Day plan".into()),
            icon: Some(Glyph::TableCells),
            href: Some("#plan-7".into()),
            label_link: false,
            links: editor_links("plan-7"),
            description: Some("Plan".into()),
            ..MessageReferencePresentation::default()
        }),
        _ => None,
    }
}

/// A text part whose `labels` are reference tokens of the records `ids`.
fn text_with(text: &str, references: &[(&str, &str)], format: ChatTextFormat) -> ChatPart {
    let tokens = references
        .iter()
        .map(|(id, label)| {
            let start = text.find(label).unwrap_or(0);
            let mut token = MessageToken::new(TokenKind::Reference, *id, *label);
            token.range = start..start + label.len();
            token
        })
        .collect();
    ChatPart::Text(ChatTextPart {
        text: text.into(),
        format: Some(format),
        tokens,
        ..ChatTextPart::default()
    })
}

/// The lab section: chips alone, then in Markdown and plain messages.
pub fn reference_links(ui: &mut Ui, opened: &mut Option<String>) {
    section(
        ui,
        "Reference icon links",
        "A record that opens in several editors shows one icon link per editor after its label, with the host's own glyph and a tooltip that names it. The label links to the record too, unless the host turns that off (label_link false) so only the icons link. Inside a Markdown link the chip keeps no link of its own.",
        |ui| {
            let mut followed = None;
            ui.horizontal(|ui| {
                caption(ui, "Label and icons link:");
                if let Some(presentation) = lookup(&data("sketch-3", "SKETCH-3")) {
                    followed = MessageReference::new("SKETCH-3")
                        .presentation(presentation)
                        .show(ui)
                        .opened;
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                caption(ui, "Only the icons link:");
                if let Some(presentation) = lookup(&data("plan-7", "PLAN-7")) {
                    let response = MessageReference::new("PLAN-7")
                        .presentation(presentation)
                        .removable(true)
                        .show(ui);
                    if response.opened.is_some() {
                        followed = response.opened;
                    }
                }
            });
            ui.add_space(8.0);
            let resolve: &dyn Fn(&MessageReferenceData) -> Option<MessageReferencePresentation> =
                &lookup;
            let parts = [
                text_with(
                    "Start from **PLAN-7** and compare it with SKETCH-3 before lunch.",
                    &[("plan-7", "PLAN-7"), ("sketch-3", "SKETCH-3")],
                    ChatTextFormat::Markdown,
                ),
                text_with(
                    "Plain text keeps SKETCH-3 as a chip too.",
                    &[("sketch-3", "SKETCH-3")],
                    ChatTextFormat::Plain,
                ),
                text_with(
                    "[See SKETCH-3 here](#outer) keeps the chip without links.",
                    &[("sketch-3", "SKETCH-3")],
                    ChatTextFormat::Markdown,
                ),
            ];
            ChatParts::new("references", &parts)
                .references(resolve)
                .show(ui);
            if let Some(href) = followed {
                *opened = Some(href);
            }
            caption(
                ui,
                &format!(
                    "Last link followed: {}",
                    opened.as_deref().unwrap_or("none")
                ),
            );
        },
    );
}

/// A record with three editors: the diagram and text editors and an image view.
fn three_links(record: &str) -> MessageReferencePresentation {
    let mut links = editor_links(record);
    links.push(MessageReferenceLink::new(
        "Open in image view",
        Glyph::Photo,
        format!("#{record}/image"),
    ));
    MessageReferencePresentation {
        href: Some(format!("#{record}")),
        label_link: false,
        links,
        ..MessageReferencePresentation::default()
    }
}

/// The lab section: chips that flow in running text, in a host's wrapped row of words and in
/// Markdown, at a narrow width so lines wrap around them.
pub fn reference_text_flow(ui: &mut Ui, opened: &mut Option<String>) {
    section(
        ui,
        "References in running text",
        "A reference sits in a line of text like a word: as tall as the line, on its baseline, wrapping to the next line as a whole, with the line spacing unchanged. First a host lays out words and chips in a wrapped row; then the same text goes through Markdown with reference tokens, as chips, inline without a box (variant Inline), and with the icon links in a menu named by the host (links_menu), which also opens as the reference's context menu.",
        |ui| {
            ui.allocate_ui(egui::vec2(360.0, 600.0), |ui| flow(ui, opened));
        },
    );
}

/// The section's text, as a host's wrapped row and as Markdown.
fn flow(ui: &mut Ui, opened: &mut Option<String>) {
    let words: [(&str, Option<&str>); 9] = [
        ("Compare", None),
        ("", Some("SKETCH-3")),
        ("with", None),
        ("", Some("PLAN-7")),
        ("and", None),
        ("", Some("NOTE-12")),
        ("before the review, then copy the changes into", None),
        ("", Some("TRIP-4")),
        (
            "so the whole team sees the same version tomorrow morning.",
            None,
        ),
    ];
    let mut followed = None;
    ui.scope(|ui| {
        // egui gives each row of a wrapped layout at least a control's height: a row of words and
        // chips takes a text line's instead.
        let line = ui.text_style_height(&egui::TextStyle::Body);
        ui.spacing_mut().interact_size.y = line;
        ui.horizontal_wrapped(|ui| {
            for (index, (text, record)) in words.iter().enumerate() {
                match record {
                    Some(label) => {
                        let response = MessageReference::new(label)
                            .presentation(three_links(&format!("record-{index}")))
                            .show(ui);
                        if response.opened.is_some() {
                            followed = response.opened;
                        }
                    }
                    None => {
                        ui.label(*text);
                    }
                }
            }
        });
    });
    let text = "Compare SKETCH-3 with **PLAN-7** and NOTE-12 before the review, then copy the changes into TRIP-4 so the whole team sees the same version tomorrow morning.";
    let tokens: Vec<MessageToken> = ["SKETCH-3", "PLAN-7", "NOTE-12", "TRIP-4"]
        .iter()
        .map(|label| {
            let start = text.find(label).unwrap_or(0);
            let mut token = MessageToken::new(TokenKind::Reference, *label, *label);
            token.range = start..start + label.len();
            token
        })
        .collect();
    let cases: [(&str, MessageReferenceVariant, Option<&str>); 4] = [
        ("In Markdown, as chips", MessageReferenceVariant::Chip, None),
        ("Inline, no box", MessageReferenceVariant::Inline, None),
        (
            "Links in a menu (\"Open in…\")",
            MessageReferenceVariant::Chip,
            Some("Open in…"),
        ),
        (
            "Inline, links in a menu (\"View in…\")",
            MessageReferenceVariant::Inline,
            Some("View in…"),
        ),
    ];
    for (index, (title, variant, menu)) in cases.into_iter().enumerate() {
        ui.add_space(8.0);
        caption(ui, title);
        let resolve = move |reference: &MessageReferenceData| {
            let mut presentation = three_links(&reference.id);
            presentation.variant = variant;
            presentation.links_menu = menu.map(str::to_owned);
            Some(presentation)
        };
        let markdown = Markdown::new(("reference-flow", index), text)
            .tokens(&tokens)
            .references(&resolve)
            .show(ui);
        if let Some(href) = markdown.clicked_link {
            followed = Some(href);
        }
    }
    if let Some(href) = followed {
        *opened = Some(href);
    }
}

fn data(id: &str, label: &str) -> MessageReferenceData {
    MessageReferenceData {
        id: id.into(),
        label: label.into(),
    }
}

/// The names that make some sample records wrap across lines in a narrow column.
fn long_name(id: &str) -> &'static str {
    match id {
        "SKETCH-3" => "Garden layout for the north bed and the path beside it",
        "PLAN-7" => "Day plan",
        "NOTE-12" => "Packing list for the long weekend away",
        _ => "Lisbon weekend",
    }
}

/// The lab section: references as ordinary links among the words of Markdown and of Chat
/// messages in both formats, in a narrow column so some wrap across lines.
pub fn reference_link_text(ui: &mut Ui, opened: &mut Option<String>) {
    section(
        ui,
        "References as links",
        "variant Link draws a reference as an ordinary link in the text: no box, chevron or icons, so it wraps across lines and sits on the baseline like the words around it. A click, Enter or a right-click anywhere on it opens the same Open in… menu of its links; dragging across it opens nothing. First in Markdown, then in Chat messages in Markdown and in plain text.",
        |ui| {
            ui.allocate_ui(egui::vec2(300.0, 800.0), |ui| link_text(ui, opened));
        },
    );
}

fn link_text(ui: &mut Ui, opened: &mut Option<String>) {
    let text = "Compare SKETCH-3 with **PLAN-7** and NOTE-12 before the review, then copy the changes into TRIP-4 so everyone sees the same version tomorrow.";
    let labels = ["SKETCH-3", "PLAN-7", "NOTE-12", "TRIP-4"];
    let resolve = |reference: &MessageReferenceData| {
        let mut presentation = three_links(&reference.id);
        presentation.name = Some(long_name(&reference.id).to_owned());
        presentation.label_link = true;
        presentation.variant = MessageReferenceVariant::Link;
        presentation.links_menu = Some("Open in…".to_owned());
        Some(presentation)
    };
    let tokens: Vec<MessageToken> = labels
        .iter()
        .map(|label| {
            let start = text.find(label).unwrap_or(0);
            let mut token = MessageToken::new(TokenKind::Reference, *label, *label);
            token.range = start..start + label.len();
            token
        })
        .collect();
    let markdown = Markdown::new("reference-link-text", text)
        .tokens(&tokens)
        .references(&resolve)
        .show(ui);
    if let Some(href) = markdown.clicked_link {
        *opened = Some(href);
    }
    ui.add_space(8.0);
    let pairs: Vec<(&str, &str)> = labels.iter().map(|label| (*label, *label)).collect();
    let plain = text.replace("**", "");
    let parts = [
        text_with(text, &pairs, ChatTextFormat::Markdown),
        text_with(&plain, &pairs, ChatTextFormat::Plain),
    ];
    ChatParts::new("reference-link-text", &parts)
        .references(&resolve)
        .show(ui);
    caption(
        ui,
        &format!(
            "Last link followed: {}",
            opened.as_deref().unwrap_or("none")
        ),
    );
}
