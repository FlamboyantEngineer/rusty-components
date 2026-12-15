//! The asset picker lab. The lab stands in for the owner's loader: searches and pages answer
//! half a second after they are asked for, from two sample folders.

use egui::Ui;
use rusty_components::{
    AssetPicker, AssetPickerItem, AssetSearchState, Checkbox, SegmentedChoice, Size,
};

use crate::{
    collection_labs::install_lab_images,
    section::{caption, section},
};

/// How many assets a page holds.
const PAGE: usize = 6;
/// How long the stand-in loader takes, in seconds.
const LATENCY: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Folder {
    Photos,
    Drawings,
}

impl Folder {
    fn name(self) -> &'static str {
        match self {
            Self::Photos => "Photos",
            Self::Drawings => "Drawings",
        }
    }
}

/// A search or page the stand-in loader is working on.
#[derive(Clone, Debug)]
enum Request {
    Search(String),
    Page,
}

/// The asset picker lab's state: the stand-in loader's results and requests.
#[derive(Debug)]
pub struct AssetState {
    folder: Folder,
    query: String,
    results: Vec<AssetPickerItem>,
    cursor: usize,
    state: AssetSearchState,
    request: Option<(Request, f64)>,
    fail_next_page: bool,
    more_failed: bool,
    inserted: Option<AssetPickerItem>,
    cancelled: usize,
}

impl Default for AssetState {
    fn default() -> Self {
        Self {
            folder: Folder::Photos,
            query: String::new(),
            results: Vec::new(),
            cursor: 0,
            state: AssetSearchState::Loading,
            request: None,
            fail_next_page: false,
            more_failed: false,
            inserted: None,
            cancelled: 0,
        }
    }
}

fn catalog(folder: Folder) -> Vec<AssetPickerItem> {
    let photos = [
        "Harbor at dawn",
        "Hill pasture",
        "Lake in autumn",
        "Valley road",
        "Coastal cliffs",
        "Evening ridge",
        "Meadow and barn",
        "Pine forest",
        "River bend",
        "Salt flats under a long, pale, cloudless sky",
        "Terraced fields",
        "Winter orchard",
    ];
    let drawings = [
        "Bridge sketch",
        "Harbor map",
        "Lighthouse study",
        "Missing scan",
    ];
    let (names, offset): (&[&str], u32) = match folder {
        Folder::Photos => (&photos, 0),
        Folder::Drawings => (&drawings, 3),
    };
    names
        .iter()
        .zip(0_u32..)
        .map(|(name, index)| {
            let thumbnail = if name.starts_with("Missing") {
                "lab://missing".to_owned()
            } else {
                format!("lab://scene/{}", index + offset)
            };
            AssetPickerItem::new(format!("{}-{index}", folder.name()), *name, thumbnail)
                .alt(*name)
                .size(1600, 900)
        })
        .collect()
}

impl AssetState {
    fn matching(&self) -> Vec<AssetPickerItem> {
        let query = self.query.to_lowercase();
        catalog(self.folder)
            .into_iter()
            .filter(|item| item.name.to_lowercase().contains(&query))
            .collect()
    }

    fn has_more(&self) -> bool {
        self.state == AssetSearchState::Ready && self.cursor < self.matching().len()
    }

    /// Answers the request once it has waited long enough.
    fn settle(&mut self, ui: &Ui) {
        let now = ui.input(|input| input.time);
        let Some((request, asked)) = self.request.clone() else {
            return;
        };
        if now - asked < LATENCY {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }
        self.request = None;
        match request {
            Request::Search(query) => {
                self.query = query;
                self.results = self.matching().into_iter().take(PAGE).collect();
                self.cursor = PAGE;
                self.state = AssetSearchState::Ready;
            }
            Request::Page => {
                if std::mem::take(&mut self.fail_next_page) {
                    self.more_failed = true;
                } else {
                    let found = self.matching();
                    self.results
                        .extend(found.into_iter().skip(self.cursor).take(PAGE));
                    self.cursor += PAGE;
                }
            }
        }
    }
}

/// The asset picker: browse two folders, search, page, and insert.
pub fn asset_picker(ui: &mut Ui, state: &mut AssetState) {
    install_lab_images(ui.ctx());
    state.settle(ui);
    section(
        ui,
        "Browse and search",
        "The pictures load as the picker opens; typing searches once typing pauses, scrolling to the end loads the next page, and the folder choice searches again. Choose a picture, then Insert.",
        |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    SegmentedChoice::new(
                        &mut state.folder,
                        [Folder::Photos, Folder::Drawings]
                            .into_iter()
                            .map(|folder| (folder, folder.name())),
                    )
                    .size(Size::Sm),
                );
                ui.add_space(16.0);
                ui.add(Checkbox::new(
                    &mut state.fail_next_page,
                    "Fail the next page",
                ));
            });
            ui.add_space(12.0);
            ui.allocate_ui_with_layout(
                egui::vec2(560.0, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(560.0);
                    let now = ui.input(|input| input.time);
                    let loading_more = matches!(state.request, Some((Request::Page, _)));
                    let response = AssetPicker::new("Insert an image")
                        .results(&state.results)
                        .state(state.state)
                        .has_more(state.has_more())
                        .loading_more(loading_more)
                        .more_failed(state.more_failed)
                        .search_key(state.folder.name())
                        .cancellable(true)
                        .show(ui);
                    if let Some(query) = response.search {
                        state.request = Some((Request::Search(query), now));
                        state.state = AssetSearchState::Loading;
                        state.more_failed = false;
                    }
                    if response.load_more && state.request.is_none() {
                        state.request = Some((Request::Page, now));
                        state.more_failed = false;
                    }
                    if let Some(item) = response.inserted {
                        state.inserted = Some(item);
                    }
                    state.cancelled += usize::from(response.cancelled);
                },
            );
            let inserted = state.inserted.as_ref().map_or_else(
                || "Nothing inserted yet".to_owned(),
                |item| {
                    format!(
                        "Inserted {} ({} × {})",
                        item.name,
                        item.width.unwrap_or(0),
                        item.height.unwrap_or(0)
                    )
                },
            );
            caption(
                ui,
                &format!("{inserted}; cancelled {} times.", state.cancelled),
            );
        },
    );
    section(
        ui,
        "Nothing found",
        "A search that finds nothing says so in the grid's place.",
        |ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(560.0, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(560.0);
                    let _ = AssetPicker::new("Insert a diagram")
                        .id_salt("empty")
                        .results(&[])
                        .show(ui);
                },
            );
        },
    );
}
