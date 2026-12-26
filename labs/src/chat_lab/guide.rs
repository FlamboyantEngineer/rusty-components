//! A conversation in full Markdown with pictures: the reader shares two photos and the planner
//! answers with headings, lists, a quote, a table, code, a rule, an inline image and a photo of
//! its own. The docked assistant opens it, so resizing the dock rewraps every kind of block
//! (RC-BUBBLE-1.3, RC-CHAT-TRANSCRIPT-1.9).

use std::sync::Arc;

use egui::{Context, Id};
use rusty_components::{AttachmentData, ChatFilesPart, ChatMessageData, ChatPart};

use super::{PLANNER, READER};

/// The guide's title in the history menu.
pub(super) const TITLE: &str = "Write the garden club guide";

const REPLY: &str = r#"# Garden club guide

Welcome to the club. Read the **first steps** before your first visit, and keep this page
bookmarked: it changes with the *seasons*. Old rules are ~~struck out~~.

## First steps

1. Pick up a key from the club desk.
2. Sign the rota.
3. Choose a bed:
   - north beds get the morning sun
   - south beds stay warm late

> A garden is a friend you can visit any time.
> Keep the gate closed behind you.

## Watering

| Bed | Days | Litres |
| :--- | :---: | ---: |
| North | Mon, Thu | 12 |
| South | daily | 20 |

Set the timer with `rota water --at 7:00`:

```toml
[timer]
start = "07:00"
minutes = 15
```

---

![The seed tray on the bench](lab-guide-tray.png)

The photo below shows the south beds in late summer."#;

/// A picture: its key, its size and its colours (sky, land, sun).
type Picture = (&'static str, [u32; 2], [[u8; 3]; 3]);

const PICTURES: [Picture; 4] = [
    (
        "lab-guide-beds.png",
        [480, 320],
        [[150, 200, 235], [96, 150, 70], [250, 210, 90]],
    ),
    (
        "lab-guide-gate.png",
        [320, 400],
        [[235, 190, 160], [120, 110, 80], [250, 240, 200]],
    ),
    (
        "lab-guide-tray.png",
        [560, 240],
        [[205, 220, 230], [150, 110, 70], [255, 255, 255]],
    ),
    (
        "lab-guide-south.png",
        [480, 270],
        [[120, 170, 225], [70, 130, 60], [255, 190, 80]],
    ),
];

/// The guide's messages. Its pictures are drawn once and kept in `ctx`'s byte loader.
pub(super) fn messages(ctx: &Context) -> Vec<ChatMessageData> {
    include_pictures(ctx);
    let ask = ChatMessageData::new(
        "guide-ask",
        Some(READER),
        "2026-04-20T08:55:00Z",
        vec![
            ChatPart::text(
                "Can you write the garden club guide for new members? Here are the beds and the gate.",
            ),
            photos(&PICTURES[..2]),
        ],
    );
    let answer = ChatMessageData::new(
        "guide-answer",
        Some(PLANNER),
        "2026-04-20T08:56:00Z",
        vec![ChatPart::text(REPLY), photos(&PICTURES[3..])],
    );
    vec![ask, answer]
}

/// A files part of these pictures, each shaped by its size before it loads.
fn photos(pictures: &[Picture]) -> ChatPart {
    let attachments = pictures
        .iter()
        .map(|&(key, [width, height], _)| {
            let mut photo = AttachmentData::new(key, key, "image/png");
            photo.url = Some(format!("bytes://{key}"));
            photo.dimensions = Some(egui::vec2(width as f32, height as f32));
            photo
        })
        .collect();
    ChatPart::Files(ChatFilesPart {
        id: None,
        attachments,
    })
}

/// Puts the pictures in the byte loader once, with the loader that decodes them.
fn include_pictures(ctx: &Context) {
    rusty_components::install_picture_loader(ctx);
    let id = Id::unique("lab-guide-pictures");
    if ctx.data(|data| data.get_temp::<bool>(id)).unwrap_or(false) {
        return;
    }
    // Attachments name a picture by `bytes://`; Markdown, which takes relative and web addresses
    // only, by its bare key.
    for (key, size, colors) in PICTURES {
        let bytes = Arc::<[u8]>::from(picture(size, colors));
        ctx.include_bytes(format!("bytes://{key}"), Arc::clone(&bytes));
        ctx.include_bytes(key, bytes);
    }
    ctx.data_mut(|data| data.insert_temp(id, true));
}

/// A small landscape as a PNG: a sky that pales towards the horizon, a sun, and a hill.
fn picture([width, height]: [u32; 2], [sky, land, sun]: [[u8; 3]; 3]) -> Vec<u8> {
    let (w, h) = (width as f32, height as f32);
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let (fx, fy) = (x as f32 / w, y as f32 / h);
            let hill = 0.62 + 0.08 * (fx * 6.0).sin();
            let sun_distance = ((fx - 0.72).powi(2) + ((fy - 0.28) * h / w).powi(2)).sqrt();
            let color = if fy > hill {
                land.map(|c| (f32::from(c) * (1.1 - 0.4 * fy)) as u8)
            } else if sun_distance < 0.08 {
                sun
            } else {
                sky.map(|c| (f32::from(c) + (255.0 - f32::from(c)) * fy * 0.6) as u8)
            };
            pixels.extend_from_slice(&[color[0], color[1], color[2], 255]);
        }
    }
    let mut png = Vec::new();
    image::ImageEncoder::write_image(
        image::codecs::png::PngEncoder::new(&mut png),
        &pixels,
        width,
        height,
        image::ExtendedColorType::Rgba8,
    )
    .map_or_else(|_| Vec::new(), |()| png)
}
