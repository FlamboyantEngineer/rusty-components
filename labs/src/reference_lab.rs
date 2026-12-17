//! The record reference chips of Chat Parts: a record that opens in several editors shows one icon
//! link per editor after its label, and the host can keep the label from linking.

use egui::Ui;
use rusty_components::{
    ChatPart, ChatParts, ChatTextFormat, ChatTextPart, Glyph, MessageReference,
    MessageReferenceData, MessageReferenceLink, MessageReferencePresentation, MessageToken,
    TokenKind,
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

fn data(id: &str, label: &str) -> MessageReferenceData {
    MessageReferenceData {
        id: id.into(),
        label: label.into(),
    }
}
