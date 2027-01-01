//! The collection and content labs: prose tables, segmented bars, pagination, load more, images
//! and text matches.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use egui::load::{ImageLoadResult, ImageLoader, ImagePoll, LoadError, SizeHint};
use egui::{Color32, ColorImage, Context, Ui, vec2};
use rusty_components::{
    BarSize, Button, ColumnAlign, Image, ImageStatus, LoadMore, Markdown, MatchOptions, Pagination,
    PictureError, ProseColumn, ProseRow, ProseTable, Segment, SegmentShape, SegmentedBar,
    SegmentedChoice, Size, Switch, TextMatch, TextMatchQuery, Tone, install_picture_decoder,
    with_text_match,
};

use crate::section::{Later, caption, cycled, log, row, section};

/// What the collection samples keep between frames.
#[derive(Debug)]
pub struct CollectionState {
    page: usize,
    short_page: usize,
    pagination_enabled: bool,
    loaded: usize,
    pending: Later<()>,
    auto_loaded: usize,
    auto_pending: Later<()>,
    query: String,
    ignore_accents: bool,
    match_words: bool,
    shape: SegmentShape,
    animate_run: u32,
}

impl Default for CollectionState {
    fn default() -> Self {
        Self {
            page: 6,
            short_page: 2,
            pagination_enabled: true,
            loaded: 6,
            pending: Later::default(),
            auto_loaded: 8,
            auto_pending: Later::default(),
            query: "line height".to_owned(),
            ignore_accents: true,
            match_words: false,
            shape: SegmentShape::Linear,
            animate_run: 0,
        }
    }
}

/// A prose table: headings, a caption, alignment, row headers, a footer and a sticky header.
pub fn prose_table(ui: &mut Ui) {
    let planets = [
        ["Mercury", "0", "0.39", "Closest to the sun"],
        ["Venus", "0", "0.72", "Hottest surface"],
        ["Earth", "1", "1.00", ""],
        ["Mars", "2", "1.52", "Two small moons"],
        ["Jupiter", "95", "5.20", "Largest planet"],
        ["Saturn", "146", "9.58", "Bright rings"],
    ];
    let columns = || {
        [
            ProseColumn::new("Planet").row_header(true),
            ProseColumn::new("Moons").align(ColumnAlign::End),
            ProseColumn::new("Distance (AU)").align(ColumnAlign::End),
            ProseColumn::new("Note"),
        ]
    };
    section(
        ui,
        "In running text",
        "Plain headings over rows in the text's type; figures end-aligned; the planet names each row.",
        |ui| {
            ui.add(
                ProseTable::new(columns())
                    .caption("Planets of the inner and outer system")
                    .rows(planets.iter().map(|cells| ProseRow::new(*cells)))
                    .footer(ProseRow::new(["Total", "244"])),
            );
        },
    );
    section(
        ui,
        "Wrapping",
        "A narrow column wraps its cells; short rows are padded with empty cells.",
        |ui| {
            ui.allocate_ui(vec2(360.0, 0.0), |ui| {
                ui.add(
                    ProseTable::new([
                        ProseColumn::new("Term"),
                        ProseColumn::new("Meaning").align(ColumnAlign::Start),
                        ProseColumn::new("Since").align(ColumnAlign::Center),
                    ])
                    .row(ProseRow::new([
                        "Kerning",
                        "Adjusting the space between two particular letters",
                        "1450",
                    ]))
                    .row(ProseRow::new(["Leading", "The space between lines"])),
                );
            });
        },
    );
    section(
        ui,
        "Sticky header",
        "In a scroll area the heading row stays at the top while the rows scroll under it.",
        |ui| {
            egui::ScrollArea::vertical()
                .id_salt("prose-sticky")
                .max_height(150.0)
                .show(ui, |ui| {
                    ui.add(
                        ProseTable::new(columns()).sticky_header(true).rows(
                            planets
                                .iter()
                                .chain(&planets)
                                .map(|cells| ProseRow::new(*cells)),
                        ),
                    );
                });
        },
    );
}

fn checks() -> [Segment; 3] {
    [
        Segment::new("Passed", 24.0).tone(Tone::Success),
        Segment::new("Failed", 3.0).tone(Tone::Danger),
        Segment::new("Skipped", 3.0),
    ]
}

/// Segmented bars: tones, totals, legends, every size, donuts and pies, and the entry sweep.
pub fn segmented_bar(ui: &mut Ui, state: &mut CollectionState) {
    row(ui, |ui| {
        ui.add(
            SegmentedChoice::new(
                &mut state.shape,
                [
                    (SegmentShape::Linear, "linear"),
                    (SegmentShape::Donut, "donut"),
                    (SegmentShape::Pie, "pie"),
                ],
            )
            .size(Size::Sm),
        );
        if ui.add(Button::new("Replay").size(Size::Sm)).clicked() {
            state.animate_run += 1;
        }
    });
    let shape = state.shape;
    section(
        ui,
        "Shares",
        "Each segment takes its share; a larger total leaves the rest empty; the legend names them.",
        |ui| {
            ui.set_max_width(480.0);
            ui.add(
                SegmentedBar::new(checks())
                    .label("Checks")
                    .shape(shape)
                    .show_legend(true),
            );
            ui.add_space(8.0);
            ui.add(
                SegmentedBar::new([
                    Segment::new("Covered", 40.0).tone(Tone::Info),
                    Segment::new("Partly covered", 12.0).tone(Tone::Warning),
                ])
                .label("Requirements")
                .total(100.0)
                .shape(shape)
                .show_legend(true),
            );
            ui.add_space(8.0);
            ui.add(
                SegmentedBar::new([
                    Segment::new("Documents", 2.4),
                    Segment::new("Pictures", 1.1).tone(Tone::Info),
                    Segment::new("Other", 0.3).tone(Tone::Warning),
                ])
                .label("Storage")
                .total(5.0)
                .format(|value| format!("{value:.1} GB"))
                .shape(shape)
                .show_legend(true),
            );
        },
    );
    section(
        ui,
        "Sizes",
        "4 to 24 pixel tracks, 16 to 96 pixel rings; the figure sizes draw their text larger.",
        |ui| {
            ui.set_max_width(480.0);
            for size in BarSize::ALL {
                ui.add(
                    SegmentedBar::new(checks())
                        .label(size.name())
                        .size(size)
                        .shape(shape),
                );
                ui.add_space(6.0);
            }
        },
    );
    section(
        ui,
        "Entry sweep",
        "Opt-in: the segments fill in order as one eased sweep the first time the bar is seen.",
        |ui| {
            ui.set_max_width(480.0);
            ui.push_id(state.animate_run, |ui| {
                ui.add(
                    SegmentedBar::new(checks())
                        .label("Checks")
                        .shape(shape)
                        .size(BarSize::Lg)
                        .animated(true),
                );
            });
        },
    );
}

/// Pagination: short and long lists, both ends and disabled.
pub fn pagination(ui: &mut Ui, state: &mut CollectionState) {
    row(ui, |ui| {
        ui.add(Switch::new(&mut state.pagination_enabled, "Enabled"));
    });
    let enabled = state.pagination_enabled;
    section(
        ui,
        "Long lists",
        "First and last pages, the current page with one on each side, and gaps for the rest.",
        |ui| {
            if Pagination::new(&mut state.page, 20)
                .enabled(enabled)
                .show(ui)
                .changed()
            {
                log(ui, format!("Page {}", state.page));
            }
            caption(ui, &format!("Showing page {} of 20", state.page));
        },
    );
    section(
        ui,
        "Short lists",
        "Up to seven pages are all listed; previous is unavailable on the first page.",
        |ui| {
            Pagination::new(&mut state.short_page, 5)
                .enabled(enabled)
                .show(ui);
            let mut first = 1;
            Pagination::new(&mut first, 1).enabled(enabled).show(ui);
        },
    );
}

/// Load more: pressed, with a count, pending, disabled, and loading as it scrolls into reach.
pub fn load_more(ui: &mut Ui, state: &mut CollectionState) {
    if state.pending.take(ui).is_some() {
        state.loaded = (state.loaded + 4).min(30);
    }
    if state.auto_pending.take(ui).is_some() {
        state.auto_loaded = (state.auto_loaded + 6).min(40);
    }
    section(
        ui,
        "On press",
        "The count of what remains follows the label; the request keeps the button pending.",
        |ui| {
            for index in 0..state.loaded {
                caption(ui, &format!("Message {}", index + 1));
            }
            if state.loaded < 30 {
                let response = LoadMore::new("messages")
                    .remaining((30 - state.loaded) as u64)
                    .item_label("messages")
                    .pending(state.pending.is_waiting())
                    .show(ui);
                if response.load {
                    state.pending = Later::due_in(ui, 1.0, ());
                    log(ui, "Loading 4 more messages");
                }
            } else {
                caption(ui, "Every message is loaded.");
            }
        },
    );
    section(
        ui,
        "States",
        "Pending, disabled and a custom label.",
        |ui| {
            row(ui, |ui| {
                let _ = LoadMore::new("pending").pending(true).show(ui);
                let _ = LoadMore::new("disabled").enabled(false).show(ui);
                let _ = LoadMore::new("older")
                    .label("Show older")
                    .remaining(0)
                    .show(ui);
            });
        },
    );
    section(
        ui,
        "As it scrolls into reach",
        "With auto load, a page loads when the control comes into view, one height ahead.",
        |ui| {
            egui::ScrollArea::vertical()
                .id_salt("auto-load")
                .max_height(160.0)
                .show(ui, |ui| {
                    for index in 0..state.auto_loaded {
                        caption(ui, &format!("Entry {}", index + 1));
                    }
                    if state.auto_loaded < 40 {
                        let response = LoadMore::new("auto")
                            .auto_load(true)
                            .scroll_offset(1.0)
                            .pending(state.auto_pending.is_waiting())
                            .show(ui);
                        if response.load {
                            state.auto_pending = Later::due_in(ui, 0.6, ());
                        }
                    } else {
                        caption(ui, "The end.");
                    }
                });
            caption(ui, &format!("{} of 40 entries loaded", state.auto_loaded));
        },
    );
}

/// The lab's image loader: `lab://landscape`, `lab://scene/<n>` and `lab://badge/<n>` at once,
/// `lab://slow` after a second and a half, `lab://loading` never, anything else fails.
#[derive(Default)]
struct LabImages {
    first_seen: Mutex<HashMap<String, f64>>,
}

fn landscape() -> ColorImage {
    scene(0)
}

/// A landscape varied by `seed`: the hills' rhythm, the sun's place and the sky's tint.
fn scene(seed: u32) -> ColorImage {
    let (width, height) = (320_usize, 180_usize);
    let shift = seed as f32;
    let tint = [
        (0.0, 0.0, 0.0),
        (60.0, -30.0, -80.0),
        (-40.0, 10.0, 20.0),
        (80.0, 20.0, -120.0),
        (-60.0, -60.0, -40.0),
        (30.0, 40.0, -60.0),
    ];
    let tint = *cycled(&tint, seed as usize);
    let mut pixels = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let fy = y as f32 / height as f32;
            let fx = x as f32 / width as f32;
            let hill =
                0.62 + 0.08 * (fx * (7.0 + shift) + shift).sin() + 0.04 * (fx * 17.0 - shift).cos();
            let sun_x = 0.72 - 0.11 * (shift % 5.0);
            let sun = ((fx - sun_x).powi(2) + ((fy - 0.32) * 0.56).powi(2)).sqrt() < 0.06;
            let color = if sun {
                Color32::from_rgb(250, 214, 120)
            } else if fy > hill {
                let shade = (1.0 - (fy - hill) * 1.6).clamp(0.4, 1.0);
                Color32::from_rgb(
                    (60.0 * shade) as u8,
                    (120.0 * shade) as u8,
                    (90.0 * shade) as u8,
                )
            } else {
                let t = fy / hill;
                let channel = |base: f32, tint: f32| (base + tint).clamp(0.0, 255.0) as u8;
                Color32::from_rgb(
                    channel(90.0 + 140.0 * t, tint.0),
                    channel(140.0 + 70.0 * t, tint.1),
                    channel(210.0 - 20.0 * t, tint.2),
                )
            };
            pixels.push(color);
        }
    }
    ColorImage::new([width, height], pixels)
}

/// A small round badge, its hue and mark varied by `seed`: a stand-in for a custom emoji.
fn badge(seed: u32) -> ColorImage {
    let side = 44_usize;
    let badges = [
        (Color32::from_rgb(91, 141, 239), Color32::WHITE),
        (
            Color32::from_rgb(234, 128, 76),
            Color32::from_rgb(255, 238, 214),
        ),
        (
            Color32::from_rgb(70, 170, 120),
            Color32::from_rgb(224, 255, 236),
        ),
        (
            Color32::from_rgb(162, 110, 214),
            Color32::from_rgb(250, 232, 255),
        ),
    ];
    let (ground, mark) = *cycled(&badges, seed as usize);
    let center = (side as f32 - 1.0) / 2.0;
    let mut pixels = Vec::with_capacity(side * side);
    for y in 0..side {
        for x in 0..side {
            let (dx, dy) = (x as f32 - center, y as f32 - center);
            let distance = (dx * dx + dy * dy).sqrt();
            // A ring, a bar or a dot inside the disc, by seed.
            let marked = match seed % 3 {
                0 => (9.0..13.0).contains(&distance),
                1 => dx.abs() < 3.0 || dy.abs() < 3.0,
                _ => distance < 7.0,
            };
            pixels.push(if distance > center {
                Color32::TRANSPARENT
            } else if marked {
                mark
            } else {
                ground
            });
        }
    }
    ColorImage::new([side, side], pixels)
}

impl ImageLoader for LabImages {
    fn id(&self) -> &'static str {
        "rusty-labs-images"
    }

    fn load(&self, ctx: &Context, uri: &str, _size_hint: SizeHint) -> ImageLoadResult {
        let Some(name) = uri.strip_prefix("lab://") else {
            return Err(LoadError::NotSupported);
        };
        let now = ctx.input(|input| input.time);
        let mut seen = self
            .first_seen
            .lock()
            .map_err(|_poisoned| LoadError::Loading("lock".to_owned()))?;
        let first = *seen.entry(uri.to_owned()).or_insert(now);
        if let Some(seed) = name
            .strip_prefix("badge/")
            .and_then(|seed| seed.parse().ok())
        {
            return Ok(ImagePoll::Ready {
                image: Arc::new(badge(seed)),
            });
        }
        if let Some(seed) = name
            .strip_prefix("scene/")
            .and_then(|seed| seed.parse().ok())
        {
            return Ok(ImagePoll::Ready {
                image: Arc::new(scene(seed)),
            });
        }
        match name {
            "landscape" => Ok(ImagePoll::Ready {
                image: Arc::new(landscape()),
            }),
            "slow" if now - first >= 1.5 => Ok(ImagePoll::Ready {
                image: Arc::new(landscape()),
            }),
            "slow" | "loading" => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                Ok(ImagePoll::Pending {
                    size: Some(vec2(320.0, 180.0)),
                })
            }
            _ => Err(LoadError::Loading(format!("{name} was not found"))),
        }
    }

    fn forget(&self, uri: &str) {
        if let Ok(mut seen) = self.first_seen.lock() {
            seen.remove(uri);
        }
    }

    fn forget_all(&self) {
        if let Ok(mut seen) = self.first_seen.lock() {
            seen.clear();
        }
    }

    fn byte_size(&self) -> usize {
        0
    }
}

pub(crate) fn install_lab_images(ctx: &Context) {
    let id = egui::Id::unique("rusty-labs-image-loader");
    if ctx.data(|data| data.get_temp::<bool>(id)).is_none() {
        ctx.add_image_loader(Arc::new(LabImages::default()));
        ctx.data_mut(|data| data.insert_temp(id, true));
    }
}

/// A picture in the lab's own format: its colors from left to right.
const COLORS: &[u8] = b"colors\n#1d2b53\n#7e2553\n#d1495b\n#edae49\n#f6e7b4\n";

/// Reads [`COLORS`]' format after its first line.
fn decode_colors(list: &[u8]) -> Option<ColorImage> {
    let lines = std::str::from_utf8(list).ok()?.lines();
    let pixels: Vec<_> = lines
        .map(|line| Color32::from_hex(line).ok())
        .collect::<Option<_>>()?;
    Some(ColorImage::new([pixels.len(), 1], pixels))
}

/// Images: loaded, loading with a placeholder, a backup address, a failure with a retry.
pub fn image(ui: &mut Ui) {
    install_lab_images(ui.ctx());
    let size = vec2(240.0, 135.0);
    section(
        ui,
        "Requests",
        "Loaded; loading behind a placeholder; a slow image that settles; a backup address.",
        |ui| {
            row(ui, |ui| {
                for (salt, uri, note) in [
                    ("loaded", "lab://landscape", "Loaded"),
                    ("loading", "lab://loading", "Loading"),
                    ("slow", "lab://slow", "Slow"),
                ] {
                    ui.vertical(|ui| {
                        let response = Image::new(salt, uri, "Hills under an evening sun")
                            .size(size)
                            .placeholder("Loading picture…")
                            .show(ui);
                        caption(ui, &format!("{note}: {}", status_name(response.status)));
                    });
                }
                ui.vertical(|ui| {
                    let response =
                        Image::new("backup", "lab://missing", "Hills under an evening sun")
                            .fallback_source("lab://landscape")
                            .size(size)
                            .show(ui);
                    caption(ui, &format!("Backup: {}", status_name(response.status)));
                });
            });
        },
    );
    section(
        ui,
        "A format of the application's own",
        "The picture loader asks the application's decoder for what it does not know: here a list of colors, one a line.",
        |ui| {
            install_picture_decoder(ui.ctx(), |source| {
                let list = source.bytes.strip_prefix(b"colors\n")?;
                Some(
                    decode_colors(list).ok_or_else(|| {
                        PictureError::Damaged("a line is no #rrggbb color".to_owned())
                    }),
                )
            });
            ui.ctx().include_bytes("bytes://sky.colors", COLORS);
            let _ = Image::new("own-format", "bytes://sky.colors", "The colors of a sunset")
                .size(vec2(240.0, 60.0))
                .show(ui);
        },
    );
    section(
        ui,
        "Failures",
        "Once every source failed, the fallback takes the box, named by the image's text; Reload image tries again.",
        |ui| {
            row(ui, |ui| {
                ui.vertical(|ui| {
                    let response = Image::new("failed", "lab://missing", "A harbor at noon")
                        .size(size)
                        .fallback("Picture unavailable")
                        .show_retry(true)
                        .show(ui);
                    if response.retried {
                        log(ui, "Reloading the harbor picture");
                    }
                });
                ui.vertical(|ui| {
                    let _ = Image::new("decorative", "lab://missing", "")
                        .size(vec2(120.0, 135.0))
                        .fallback("Decorative")
                        .show(ui);
                });
            });
        },
    );
}

fn status_name(status: ImageStatus) -> &'static str {
    match status {
        ImageStatus::Loading => "loading",
        ImageStatus::Loaded => "loaded",
        ImageStatus::Error => "error",
    }
}

/// Text matches: a query marking a list of labels, terms told apart, accents and whole words.
pub fn text_match(ui: &mut Ui, state: &mut CollectionState) {
    row(ui, |ui| {
        ui.add(
            egui::TextEdit::singleline(&mut state.query)
                .hint_text("Filter")
                .desired_width(200.0),
        );
        ui.add(Switch::new(&mut state.ignore_accents, "Ignore accents"));
        ui.add(Switch::new(&mut state.match_words, "Whole words"));
    });
    let query = TextMatchQuery::with_options(
        &state.query,
        MatchOptions {
            match_words: state.match_words,
            ignore_accents: state.ignore_accents,
        },
    );
    let labels = [
        "Line height",
        "Line-width and spacing",
        "Café opening hours",
        "Résumé template",
        "Top margin",
        "Separator style",
        "Favorites",
        "Outline view",
    ];
    section(
        ui,
        "Marks",
        "Each hit of the query is marked; the first term on the selection, then green and gold.",
        |ui| {
            with_text_match(ui, &query, |ui| {
                for label in labels {
                    ui.add(TextMatch::new(label));
                }
            });
        },
    );
    section(
        ui,
        "Filtering",
        "Hosts filter with the same rule the marks use: every term must occur.",
        |ui| {
            let shown: Vec<&str> = labels
                .into_iter()
                .filter(|label| query.matches(label))
                .collect();
            with_text_match(ui, &query, |ui| {
                for label in &shown {
                    ui.add(TextMatch::new(*label));
                }
            });
            caption(
                ui,
                &format!("{} of {} labels match", shown.len(), labels.len()),
            );
        },
    );
    section(
        ui,
        "Accents and words",
        "\"cafe resume\" ignoring accents; \"to fav\" as whole words, where short terms end their word.",
        |ui| {
            let accents = TextMatchQuery::with_options(
                "cafe resume",
                MatchOptions {
                    ignore_accents: true,
                    ..MatchOptions::default()
                },
            );
            with_text_match(ui, &accents, |ui| {
                ui.add(TextMatch::new("Café opening hours"));
                ui.add(TextMatch::new("Résumé template"));
            });
            let words = TextMatchQuery::with_options(
                "to fav",
                MatchOptions {
                    match_words: true,
                    ..MatchOptions::default()
                },
            );
            with_text_match(ui, &words, |ui| {
                ui.add(TextMatch::new("Go to the top separator"));
                ui.add(TextMatch::new("Favorites and prefavored"));
            });
        },
    );
    section(
        ui,
        "Inline code",
        "A mark inside inline code keeps the code in one box.",
        |ui| {
            let marked = TextMatchQuery::new("height margin");
            with_text_match(ui, &marked, |ui| {
                let _ = Markdown::new(
                    "marked-code",
                    "Set `line_height_px` before `top_margin` in the template.",
                )
                .show(ui);
            });
        },
    );
}
