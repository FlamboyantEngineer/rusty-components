//! Reading gestures over the pages: selecting text with the pointer, copying it, the context menu
//! and page clicks (RC-PDF-VIEWER-8, 11.2, 11.3).

use egui::{Context, CursorIcon, Event, Pos2, Rect, Response, Ui};
use rusty_theme::Theme;

use super::geometry::Column;
use super::{Inner, PdfViewer, Report, strings as text};

/// A spot on a page: the page, zero-based, a point in page coordinates (points from the top-left
/// corner of the page as displayed) and the zoom's scale, in screen points per page point
/// (RC-PDF-VIEWER-8.4).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PdfPageSpot {
    /// The page, zero-based.
    pub page: usize,
    /// The point on the page.
    pub point: Pos2,
    /// Screen points per page point at the applied zoom.
    pub scale: f32,
}

/// The reader's selection, located on the page where it starts (RC-PDF-VIEWER-8.3).
#[derive(Clone, Debug, PartialEq)]
pub struct PdfSelection {
    /// The selected text.
    pub text: String,
    /// The page where the selection starts, zero-based.
    pub page: usize,
    /// The selection's first line on that page, in page coordinates.
    pub first_line: Rect,
    /// Screen points per page point at the applied zoom.
    pub scale: f32,
}

/// What a context menu was opened for.
#[derive(Clone, Debug, PartialEq)]
pub enum PdfMenuTarget {
    /// The reader's selection (`getSelectionMenuItems`, RC-PDF-VIEWER-8.3).
    Selection(PdfSelection),
    /// A spot on a page (`getPageMenuItems`, RC-PDF-VIEWER-8.4).
    Page(PdfPageSpot),
}

/// A caller's menu entries: each entry's key and label.
pub type PdfMenuEntries = Vec<(String, String)>;

/// A place between two characters of a page's text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Caret {
    pub page: usize,
    pub index: usize,
}

/// The reader's selection: where the drag started and where it is now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Selection {
    pub anchor: Caret,
    pub focus: Caret,
}

impl Selection {
    fn ordered(self) -> (Caret, Caret) {
        if self.anchor <= self.focus {
            (self.anchor, self.focus)
        } else {
            (self.focus, self.anchor)
        }
    }

    /// The selected characters of `page`, if any.
    pub(super) fn on_page(self, page: usize, length: usize) -> Option<std::ops::Range<usize>> {
        let (start, end) = self.ordered();
        if page < start.page || page > end.page {
            return None;
        }
        let from = if page == start.page { start.index } else { 0 };
        let to = if page == end.page { end.index } else { length };
        (from < to).then_some(from..to)
    }
}

/// An open context menu: what it was opened for and its entries.
pub(super) struct OpenMenu {
    target: PdfMenuTarget,
    copy: bool,
    entries: PdfMenuEntries,
}

impl PdfViewer<'_> {
    /// The spot under `pointer`, on the page nearest it vertically, if it is on a page.
    fn spot_at(column: &Column, origin: Pos2, pointer: Pos2) -> Option<PdfPageSpot> {
        if column.pages.is_empty() {
            return None;
        }
        let at = pointer - origin.to_vec2();
        let page = column.page_at(at.y);
        let rect = column.pages[page];
        rect.contains(at).then(|| PdfPageSpot {
            page,
            point: ((at - rect.min) / column.scale).to_pos2(),
            scale: column.scale,
        })
    }

    /// The caret nearest `pointer`, on a page whose text is read.
    fn caret_at(inner: &Inner, origin: Pos2, pointer: Pos2) -> Option<Caret> {
        let column = &inner.column;
        if column.pages.is_empty() {
            return None;
        }
        let at = pointer - origin.to_vec2();
        let page = column.page_at(at.y);
        let rect = column.pages[page];
        let text = inner.texts.get(&page)?;
        let point = inner.unturned(page, ((at - rect.min) / column.scale).to_pos2());
        Some(Caret {
            page,
            index: text.caret_at(point),
        })
    }

    /// The selection as the caller reads it: its text, unless blank, located where it starts.
    pub(super) fn located_selection(inner: &Inner) -> Option<PdfSelection> {
        let selection = inner.selection?;
        let (start, end) = selection.ordered();
        let mut selected = String::new();
        let mut first_line = None;
        for page in start.page..=end.page {
            let Some(text) = inner.texts.get(&page) else {
                continue;
            };
            if let Some(range) = selection.on_page(page, text.chars.len()) {
                selected.push_str(&text.slice(range.clone()));
                if first_line.is_none() {
                    first_line = text
                        .line_boxes(range)
                        .first()
                        .map(|rect| (page, inner.turned(page, *rect)));
                }
            }
        }
        let selected = selected.trim_end_matches('\n').to_owned();
        if selected.trim().is_empty() {
            return None;
        }
        let (page, first_line) = first_line?;
        Some(PdfSelection {
            text: selected,
            page,
            first_line,
            scale: inner.column.scale,
        })
    }

    /// Reports the selection when it differs from the one last reported (RC-PDF-VIEWER-11.3).
    pub(super) fn report_selection(inner: &mut Inner, out: &mut Report) {
        let now = Self::located_selection(inner);
        if now != inner.reported_selection {
            inner.reported_selection = now;
            out.selection_changed = true;
        }
    }

    /// Paints the selection over a page's text.
    pub(super) fn paint_selection(ui: &Ui, inner: &Inner, index: usize, page: Rect, scale: f32) {
        let (Some(selection), Some(text)) = (inner.selection, inner.texts.get(&index)) else {
            return;
        };
        let Some(range) = selection.on_page(index, text.chars.len()) else {
            return;
        };
        let theme = Theme::of(ui);
        // `.ui-pdf-viewer__text-layer ::selection { background: color-mix(in srgb,
        // var(--ref-accent) var(--ref-tint-strong), transparent) }`
        let color = Theme::mix(
            egui::Color32::TRANSPARENT,
            theme.accent(),
            theme.tokens.tint_strong,
        );
        for rect in text.line_boxes(range) {
            let rect = inner.turned(index, rect);
            let rect =
                Rect::from_min_size(page.min + rect.min.to_vec2() * scale, rect.size() * scale);
            ui.painter().rect_filled(rect, 0.0, color);
        }
    }

    /// Selection by dragging over the pages, page clicks and the text cursor over text
    /// (RC-PDF-VIEWER-11.2, 11.3).
    pub(super) fn pointer(inner: &mut Inner, scroller: &Response, origin: Pos2, out: &mut Report) {
        let column = &inner.column;
        if let Some(hover) = scroller.hover_pos()
            && let Some(spot) = Self::spot_at(column, origin, hover)
            && inner
                .texts
                .get(&spot.page)
                .is_some_and(|text| text.over_text(inner.unturned(spot.page, spot.point)))
        {
            scroller.ctx.set_cursor_icon(CursorIcon::Text);
        }
        let pointer = scroller.interact_pointer_pos();
        if scroller.drag_started()
            && let Some(press) = scroller.ctx.input(|input| input.pointer.press_origin())
        {
            inner.selection = Self::caret_at(inner, origin, press).map(|caret| super::Selection {
                anchor: caret,
                focus: caret,
            });
        }
        if scroller.dragged()
            && let Some(pointer) = pointer
            && let Some(caret) = Self::caret_at(inner, origin, pointer)
            && let Some(selection) = inner.selection.as_mut()
        {
            selection.focus = caret;
        }
        if scroller.drag_stopped() {
            Self::report_selection(inner, out);
        }
        if scroller.clicked() {
            inner.selection = None;
            Self::report_selection(inner, out);
            if let Some(pointer) = pointer {
                out.page_click = Self::spot_at(&inner.column, origin, pointer);
            }
        }
    }

    /// Copies the selection when the platform copies (Ctrl or Command + C) in the focused pages
    /// (RC-PDF-VIEWER-8.2).
    pub(super) fn copy_keys(ctx: &Context, inner: &Inner) {
        let copy = ctx.input_mut(|input| {
            let before = input.events.len();
            input.events.retain(|event| !matches!(event, Event::Copy));
            input.events.len() != before
        });
        if copy && let Some(selection) = Self::located_selection(inner) {
            ctx.copy_text(selection.text);
        }
    }

    /// The context menu over the pages: Copy and the caller's selection entries while text is
    /// selected, else the caller's entries for the page under the pointer (RC-PDF-VIEWER-8).
    pub(super) fn context_menu(
        &mut self,
        inner: &mut Inner,
        scroller: &Response,
        origin: Pos2,
        out: &mut Report,
    ) {
        if scroller.secondary_clicked() {
            inner.menu = None;
            if let Some(selection) = Self::located_selection(inner) {
                let entries = self
                    .selection_menu
                    .as_mut()
                    .map(|entries| entries(&selection))
                    .unwrap_or_default();
                inner.menu = Some(OpenMenu {
                    target: super::PdfMenuTarget::Selection(selection),
                    copy: true,
                    entries,
                });
            } else if let Some(pointer) = scroller.interact_pointer_pos()
                && let Some(spot) = Self::spot_at(&inner.column, origin, pointer)
                && let Some(entries) = self.page_menu.as_mut().map(|entries| entries(&spot))
                && !entries.is_empty()
            {
                inner.menu = Some(OpenMenu {
                    target: super::PdfMenuTarget::Page(spot),
                    copy: false,
                    entries,
                });
            }
        }
        let Some(open) = inner.menu.as_ref() else {
            return;
        };
        let shown = crate::context_menu(scroller, |menu| {
            let mut chosen = None;
            if open.copy && menu.item(text::COPY).clicked() {
                chosen = Some("copy".to_owned());
            }
            for (key, label) in &open.entries {
                if menu.item(label.as_str()).clicked() {
                    chosen = Some(key.clone());
                }
            }
            chosen
        });
        match shown {
            None => inner.menu = None,
            Some(None) => {}
            Some(Some(key)) => {
                if let Some(open) = inner.menu.take() {
                    if open.copy && key == "copy" {
                        if let super::PdfMenuTarget::Selection(selection) = &open.target {
                            scroller.ctx.copy_text(selection.text.clone());
                        }
                    } else {
                        out.menu_action = Some((key, open.target));
                    }
                }
            }
        }
    }
}
