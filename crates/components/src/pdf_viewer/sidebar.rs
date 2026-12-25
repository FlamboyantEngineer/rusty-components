//! The sidebar beside the pages: the pages as thumbnails and the document's outline, in tabs,
//! with a handle that resizes it (RC-PDF-VIEWER-10).

use std::collections::{BTreeSet, HashMap};

use egui::{
    Align, Align2, Color32, Id, Key, Layout, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use super::engine::RenderKey;
use super::navigation::{PdfLinkTarget, PdfOutlineItem};
use super::{Inner, PageTexture, PdfViewer, Report, Target, bitmap_size, strings};
use crate::common::access::Describe as _;
use crate::common::keys::take_exact;
use crate::common::{access::info_chosen, focus_visible, paint_focus_inset};
use crate::split::{Orientation, ResizeHandle};
use crate::theme::radius;
use crate::{Tabs, Tree, TreeNode, TreeState};

/// The sidebar's width when it first opens (RC-PDF-VIEWER-10.4).
const DEFAULT_WIDTH: f32 = 200.0;
/// The narrowest and widest the reader can make it.
const MIN_WIDTH: f32 = 120.0;
const MAX_WIDTH: f32 = 480.0;
/// `.ui-pdf-viewer__thumbnails { gap: 8px; padding: 12px }`
const LIST_GAP: f32 = 8.0;
const LIST_PADDING: f32 = 12.0;
/// `.ui-pdf-viewer__thumbnail { gap: 4px; padding: 6px }`
const THUMB_GAP: f32 = 4.0;
const THUMB_PADDING: f32 = 6.0;

/// The sidebar's tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SidebarTab {
    Pages,
    Outline,
}

/// What the sidebar keeps between frames.
pub(super) struct SidebarState {
    pub(super) open: bool,
    /// The committed width; the panel shows it limited to what the stage allows.
    width: f32,
    /// The reader's tab; `None` picks the outline when the document has one.
    tab: Option<SidebarTab>,
    /// The outline as tree rows, built for the document lifetime it names.
    built_for: u64,
    nodes: Vec<TreeNode>,
    targets: HashMap<String, PdfLinkTarget>,
    tree: TreeState,
    /// Thumbnails drawn so far, by page.
    pub(super) thumbs: HashMap<usize, PageTexture>,
    /// How the thumbnails that failed were asked for, by page: they stay blank paper until they
    /// are asked for another way (RC-PDF-VIEWER-10.2).
    pub(super) failed: HashMap<usize, RenderKey>,
    /// The thumbnail the arrow keys moved to, which takes focus once it is the reader's page.
    focus_thumb: Option<usize>,
    /// The reader's page the list last brought into view.
    pub(super) followed: Option<usize>,
    /// The list's scroll offset to apply on the next pass.
    scroll_to: Option<f32>,
    /// The caller's opening state has been applied.
    pub(super) seeded: bool,
}

impl Default for SidebarState {
    fn default() -> Self {
        Self {
            open: false,
            width: DEFAULT_WIDTH,
            tab: None,
            built_for: 0,
            nodes: Vec::new(),
            targets: HashMap::new(),
            tree: TreeState::default(),
            thumbs: HashMap::new(),
            failed: HashMap::new(),
            focus_thumb: None,
            followed: None,
            scroll_to: None,
            seeded: false,
        }
    }
}

impl SidebarState {
    /// A new document starts on its default tab, with no thumbnails and its own outline; the
    /// sidebar stays open or closed and keeps its width (RC-PDF-VIEWER-10.4).
    pub(super) fn reset(&mut self) {
        self.tab = None;
        self.thumbs.clear();
        self.failed.clear();
        self.focus_thumb = None;
        self.followed = None;
        self.nodes.clear();
        self.targets.clear();
        self.tree = TreeState::default();
        self.built_for = 0;
    }
}

/// Outline entries as tree rows, each named by its path of positions ("0.2"); entries the
/// document opens start expanded (RC-PDF-VIEWER-10.3).
fn outline_rows(
    items: &[PdfOutlineItem],
    path: &str,
    targets: &mut HashMap<String, PdfLinkTarget>,
    expanded: &mut BTreeSet<String>,
) -> Vec<TreeNode> {
    items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let id = format!("{path}{index}");
            if let Some(target) = &item.target {
                targets.insert(id.clone(), target.clone());
            }
            if item.open && !item.children.is_empty() {
                expanded.insert(id.clone());
            }
            let children = outline_rows(&item.children, &format!("{id}."), targets, expanded);
            TreeNode::new(id, item.title.clone()).children(children)
        })
        .collect()
}

/// The widest the sidebar may be in a stage this wide: 480 px, and half the stage when that
/// leaves at least 120 px (RC-PDF-VIEWER-10.4).
fn widest(stage: f32) -> f32 {
    let half = stage / 2.0;
    if half >= MIN_WIDTH {
        MAX_WIDTH.min(half)
    } else {
        MAX_WIDTH
    }
}

impl PdfViewer<'_> {
    /// Draws the open sidebar at the stage's start and its resize handle after it; gives the
    /// left edge left for the pages (RC-PDF-VIEWER-10.1, 10.4).
    pub(super) fn sidebar(
        ui: &mut Ui,
        id: Id,
        inner: &mut Inner,
        stage: Rect,
        out: &mut Report,
    ) -> f32 {
        let theme = Theme::of(ui);
        let most = widest(stage.width());
        let width = inner
            .sidebar
            .width
            .clamp(MIN_WIDTH, most)
            .min(stage.width());
        let panel = Rect::from_min_size(stage.min, vec2(width, stage.height()));
        // `.ui-pdf-viewer__sidebar { background: canvas; border-inline-end: 1px solid border }`
        ui.painter().rect_filled(panel, 0.0, theme.canvas());
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt(id.with("sidebar"))
                .max_rect(panel)
                .layout(Layout::top_down(Align::Min)),
        );
        child.set_clip_rect(panel.intersect(ui.clip_rect()));
        child.spacing_mut().item_spacing = Vec2::ZERO;
        let has_outline = !inner.outline.is_empty();
        let mut tab = match inner.sidebar.tab {
            Some(SidebarTab::Outline) if !has_outline => SidebarTab::Pages,
            Some(tab) => tab,
            None if has_outline => SidebarTab::Outline,
            None => SidebarTab::Pages,
        };
        let mut tabs = vec![(SidebarTab::Pages, strings::PAGES)];
        if has_outline {
            tabs.push((SidebarTab::Outline, strings::OUTLINE));
        }
        let before = tab;
        child.add(
            Tabs::new(&mut tab, tabs)
                .label(strings::SIDEBAR)
                .size(Size::Sm),
        );
        if tab != before {
            inner.sidebar.tab = Some(tab);
        }
        match tab {
            SidebarTab::Pages => Self::thumbnails(&mut child, id, inner),
            SidebarTab::Outline => Self::outline(&mut child, id, inner, out),
        }
        if tab != SidebarTab::Pages {
            Self::drop_thumbnails(inner);
        }
        let border = Rect::from_x_y_ranges(panel.right() - 1.0..=panel.right(), panel.y_range());
        ui.painter().rect_filled(border, 0.0, theme.border());
        let mut handle = ui.new_child(
            UiBuilder::new()
                .id_salt(id.with("sidebar-handle"))
                .max_rect(Rect::from_min_max(
                    pos2(panel.right(), stage.top()),
                    stage.max,
                ))
                .layout(Layout::left_to_right(Align::Min)),
        );
        let mut value = width;
        let response = handle.add(
            ResizeHandle::new(&mut value, Orientation::Horizontal)
                .range(MIN_WIDTH..=most)
                .extent(stage.width())
                .size(Size::Sm)
                .label(strings::SIDEBAR)
                .length(stage.height()),
        );
        if response.changed() {
            inner.sidebar.width = value;
        }
        response.rect.right()
    }

    /// Gives back the thumbnails and their drawings in flight, when they are not shown.
    pub(super) fn drop_thumbnails(inner: &mut Inner) {
        inner.sidebar.thumbs.clear();
        inner.sidebar.failed.clear();
        inner.sidebar.followed = None;
        inner.requested.retain(|key| !key.thumbnail);
    }

    /// The pages as a list of thumbnails; the reader's page is selected and choosing another
    /// goes to it. Only thumbnails within a sidebar's height of the view draw
    /// (RC-PDF-VIEWER-10.2).
    fn thumbnails(ui: &mut Ui, id: Id, inner: &mut Inner) {
        let theme = Theme::of(ui);
        let pixels_per_point = ui.ctx().pixels_per_point();
        let label_font = theme.font(theme.tokens.font_size_sm, Weight::Regular);
        let label_height = ui.fonts_mut(|fonts| fonts.row_height(&label_font));
        let area = ui.available_rect_before_wrap();
        let list = ui.interact(area, id.with("thumbnails"), Sense::hover());
        list.describe(&|| WidgetInfo::labeled(egui::Role::ListBox, true, strings::PAGES));
        let count = inner.sizes.len();
        let current = inner.current_page;
        let mut scroll = ScrollArea::vertical()
            .id_salt(id.with("thumbnails-scroll"))
            .auto_shrink([false, false]);
        if let Some(offset) = inner.sidebar.scroll_to.take() {
            crate::scroll_region::land_jump(ui);
            scroll = scroll.vertical_scroll_offset(offset.max(0.0));
        }
        let members = crate::common::access::Members::of(ui);
        let output = scroll.show_viewport(ui, |ui, viewport| {
            let width = ui.available_width();
            let canvas_width = (width - 2.0 * (LIST_PADDING + THUMB_PADDING)).max(8.0);
            let mut rects = Vec::with_capacity(count);
            let mut y = LIST_PADDING;
            for size in inner.shown_sizes() {
                let canvas_height = size.y * canvas_width / size.x.max(1.0);
                let height = 2.0 * THUMB_PADDING + canvas_height + THUMB_GAP + label_height;
                rects.push((
                    Rect::from_min_size(
                        pos2(LIST_PADDING, y),
                        vec2(width - 2.0 * LIST_PADDING, height),
                    ),
                    canvas_height,
                ));
                y += height + LIST_GAP;
            }
            let total = (y - LIST_GAP + LIST_PADDING).max(0.0);
            ui.set_min_size(vec2(width, total));
            let origin = ui.min_rect().min.to_vec2();
            let near_range = viewport.expand2(vec2(0.0, viewport.height()));
            let mut near = Vec::new();
            for (index, (rect, canvas_height)) in rects.iter().enumerate() {
                // The option the keys moved to comes into view to take focus, and the
                // reader's page comes into view each time it changes.
                let follow = inner.sidebar.focus_thumb == Some(index)
                    || (index == current && inner.sidebar.followed != Some(current));
                if !near_range.intersects(*rect) && !follow {
                    continue;
                }
                near.push(index);
                let rect = rect.translate(origin);
                if follow {
                    // Into view: the least scroll that shows the whole option.
                    let content = rect.translate(-origin);
                    if content.top() < viewport.top() {
                        inner.sidebar.scroll_to = Some(content.top());
                    } else if content.bottom() > viewport.bottom() {
                        inner.sidebar.scroll_to = Some(content.bottom() - viewport.height());
                    }
                    if index == current {
                        inner.sidebar.followed = Some(current);
                    }
                }
                let canvas = Rect::from_min_size(
                    rect.min + Vec2::splat(THUMB_PADDING),
                    vec2(canvas_width, *canvas_height),
                );
                Self::thumbnail(
                    ui,
                    id,
                    inner,
                    index,
                    (rect, canvas),
                    current,
                    pixels_per_point,
                    &label_font,
                );
            }
            near
        });
        let near = output.inner;
        members.join(&list);
        inner.sidebar.thumbs.retain(|page, _| near.contains(page));
        inner
            .requested
            .retain(|key| !key.thumbnail || near.contains(&key.page));
    }

    /// One thumbnail: an option named "Page {n}", selected while it is the reader's page,
    /// holding the page drawn at the screen's pixels and its number.
    #[expect(
        clippy::too_many_arguments,
        reason = "one option: where it goes and how it draws"
    )]
    fn thumbnail(
        ui: &Ui,
        id: Id,
        inner: &mut Inner,
        index: usize,
        (rect, canvas): (Rect, Rect),
        current: usize,
        pixels_per_point: f32,
        label_font: &egui::FontId,
    ) {
        let theme = Theme::of(ui);
        let selected = index == current;
        let moving_here = inner.sidebar.focus_thumb == Some(index);
        // The list is one Tab stop: the selected option, or the one the arrow keys moved to.
        let sense = crate::common::stop_sense(selected || moving_here);
        let response = ui.interact(rect, id.with(("thumbnail", index)), sense);
        let name = strings::page_number(index + 1);
        info_chosen(&response, egui::Role::ListBoxOption, true, selected, &name);
        let corner = radius(theme.tokens.radius);
        if selected {
            ui.painter().rect_filled(rect, corner, theme.selected());
        } else if response.hovered() {
            ui.painter().rect_filled(rect, corner, theme.hover());
        }
        // `.ui-pdf-viewer__thumbnail-canvas { background: #ffffff }`: white paper in both themes.
        ui.painter().rect_filled(canvas, 0.0, Color32::WHITE);
        let [width, height] = bitmap_size(ui, canvas.size(), pixels_per_point);
        let key = RenderKey {
            page: index,
            width,
            height,
            thumbnail: true,
            turns: inner.turns,
        };
        let shown = inner.sidebar.thumbs.get(&index);
        if let Some(shown) = shown {
            ui.painter().image(
                shown.texture.id(),
                canvas,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        if shown.is_none_or(|shown| shown.key != key)
            && inner.sidebar.failed.get(&index) != Some(&key)
            && inner.requested.insert(key)
        {
            inner
                .requested
                .retain(|other| !other.thumbnail || other.page != index || *other == key);
            inner.engine.render(ui.ctx(), key);
        }
        // `box-shadow: 0 0 0 1px var(--ref-border)`
        ui.painter().rect_stroke(
            canvas,
            0.0,
            Stroke::new(1.0, theme.border()),
            StrokeKind::Outside,
        );
        ui.painter().text(
            pos2(rect.center().x, canvas.bottom() + THUMB_GAP),
            Align2::CENTER_TOP,
            (index + 1).to_string(),
            label_font.clone(),
            theme.muted(),
        );
        if focus_visible(&response) {
            // `outline-offset: -2px`
            paint_focus_inset(ui.painter(), rect, corner, &theme);
        }
        if moving_here {
            response.request_focus();
            inner.sidebar.focus_thumb = None;
        }
        if response.clicked() && !selected {
            inner.target = Some(Target::Page(index));
        }
        if response.has_focus() {
            let last = inner.sizes.len().saturating_sub(1);
            let moved = ui.input_mut(|input| {
                let none = egui::Modifiers::NONE;
                if take_exact(input, none, Key::ArrowDown) {
                    Some((index + 1).min(last))
                } else if take_exact(input, none, Key::ArrowUp) {
                    Some(index.saturating_sub(1))
                } else if take_exact(input, none, Key::Home) {
                    Some(0)
                } else if take_exact(input, none, Key::End) {
                    Some(last)
                } else {
                    None
                }
            });
            if let Some(page) = moved {
                ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
                if page != index {
                    inner.target = Some(Target::Page(page));
                    inner.sidebar.focus_thumb = Some(page);
                    ui.ctx().request_repaint();
                }
            }
        }
    }

    /// The document's outline as a tree; choosing an entry goes where it points
    /// (RC-PDF-VIEWER-10.3).
    fn outline(ui: &mut Ui, id: Id, inner: &mut Inner, out: &mut Report) {
        let sidebar = &mut inner.sidebar;
        if sidebar.built_for != inner.lifetime {
            sidebar.targets.clear();
            let mut expanded = BTreeSet::new();
            sidebar.nodes = outline_rows(&inner.outline, "", &mut sidebar.targets, &mut expanded);
            sidebar.tree = TreeState {
                expanded,
                selected: BTreeSet::new(),
            };
            sidebar.built_for = inner.lifetime;
        }
        let action = ScrollArea::vertical()
            .id_salt(id.with("outline-scroll"))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // `.ui-pdf-viewer__outline { padding: 8px 4px }`
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(4, 8))
                    .show(ui, |ui| {
                        Tree::new(id.with("outline"), strings::OUTLINE)
                            .actions(true)
                            .size(Size::Sm)
                            .show(ui, &sidebar.nodes, &mut sidebar.tree, |_, _| {})
                            .action
                    })
                    .inner
            })
            .inner;
        if let Some(target) = action.and_then(|row| inner.sidebar.targets.get(&row).cloned()) {
            Self::follow(ui, inner, &target, out);
        }
    }
}
