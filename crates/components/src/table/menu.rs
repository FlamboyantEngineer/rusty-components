//! The one context menu of a whole table (RC-TABLE-20).

use egui::{Rect, Response};

use super::draw::Run;
use crate::{ContextMenu, Menu};

/// The rows of a table's menu, for the row asked about.
pub(super) type TableMenu<'a, T> = Box<dyn FnMut(&mut Menu<'_>, Option<&T>) + 'a>;

/// A part of the grid as drawn: the row at a place in the table's rows, or what is no row.
pub(super) type Drawn = (Option<usize>, Rect);

impl<T> Run<'_, '_, T> {
    /// Shows the table's menu over the grid of `response`, for the row under the pointer or with
    /// the focus.
    pub(super) fn show_menu(&mut self, response: &Response) {
        let Some(mut rows) = self.table.menu.take() else {
            return;
        };
        let menu = ContextMenu::new(self.id.with("menu"))
            .size(self.table.size)
            .with_parts(true);
        if let Some(request) = menu.request(response) {
            // What drew last lies on top: a pinned row, the header and the summary.
            let row = (self.drawn.iter().rev())
                .find(|(_, rect)| rect.contains(request.position))
                .and_then(|(row, _)| self.rows.get((*row)?))
                .map(|row| (self.table.key)(row));
            menu.open(response, request, row);
        }
        if let Some(Some(key)) = menu.target::<Option<String>>(&response.ctx)
            && !self.rows.iter().any(|row| (self.table.key)(row) == key)
        {
            // Its row left the table: nothing is left to act on.
            menu.close(&response.ctx);
        }
        let (all, key_of) = (&self.rows, &self.table.key);
        let _ = menu.show_open(response, |menu, key: &Option<String>| {
            let row = key
                .as_ref()
                .and_then(|key| all.iter().find(|row| key_of(row) == *key));
            rows(menu, row.copied());
        });
    }
}
