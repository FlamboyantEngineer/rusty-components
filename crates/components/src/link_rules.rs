//! What the texts of one widget link besides web and mail addresses (RC-LINK-3): the host's own
//! schemes, and web addresses written as plain text. A widget puts its rules in force while it
//! draws, so the texts, chips and cards inside it follow them.

use egui::{Id, Ui};

use crate::common::memory;
use crate::safe_url::is_host_url;

/// The links a text makes besides those it always makes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct LinkRules {
    /// The host's own schemes, whose links are reported and never opened.
    schemes: Vec<String>,
    /// Web addresses written as plain text are links.
    pub(crate) web: bool,
}

fn rules_id() -> Id {
    Id::unique("rusty-components/link-rules")
}

impl LinkRules {
    pub(crate) fn new(schemes: &[&str], web: bool) -> Self {
        Self {
            schemes: schemes.iter().copied().map(str::to_owned).collect(),
            web,
        }
    }

    /// The rules in force where `ui` draws.
    pub(crate) fn of(ui: &Ui) -> Self {
        memory::load(ui.ctx(), rules_id()).unwrap_or_default()
    }

    /// Whether the host follows `url` itself, by its scheme.
    pub(crate) fn hosts(&self, url: &str) -> bool {
        is_host_url(url, &self.schemes)
    }

    /// Runs `content` with these rules added to those in force.
    pub(crate) fn within<R>(self, ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
        if self == Self::default() {
            return content(ui);
        }
        let outer = Self::of(ui);
        let mut both = outer.clone();
        both.web |= self.web;
        both.schemes.extend(self.schemes);
        memory::store(ui.ctx(), rules_id(), both);
        let result = content(ui);
        memory::store(ui.ctx(), rules_id(), outer);
        result
    }
}
