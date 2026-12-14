//! The control size scale every widget shares (`data-size` in ui-components).

use crate::Tokens;

/// A control size. Every single-line control of one size takes its height (RC-THEME-2.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Size {
    /// Extra small: `--ref-control-height-xs`.
    Xs,
    /// Small: `--ref-control-height-sm`.
    Sm,
    /// Medium, the default: `--ref-control-height-md`.
    #[default]
    Md,
    /// Large: `--ref-control-height-lg`.
    Lg,
}

impl Size {
    /// Every size, smallest first.
    pub const ALL: [Self; 4] = [Self::Xs, Self::Sm, Self::Md, Self::Lg];

    /// The height of a control of this size.
    pub fn control_height(self, tokens: &Tokens) -> f32 {
        match self {
            Self::Xs => tokens.control_height_xs,
            Self::Sm => tokens.control_height_sm,
            Self::Md => tokens.control_height_md,
            Self::Lg => tokens.control_height_lg,
        }
    }

    /// The type of a control of this size: a step under the body text at medium.
    pub fn font_size(self, tokens: &Tokens) -> f32 {
        match self {
            Self::Xs => tokens.font_size_xs,
            Self::Sm => tokens.font_size_sm,
            Self::Md => tokens.font_size_md,
            Self::Lg => tokens.font_size,
        }
    }

    /// The icon of a control of this size, a step up from its type: 12, 14, 16 and 20 pixels.
    pub fn icon_size(self, tokens: &Tokens) -> f32 {
        match self {
            Self::Xs => tokens.icon_size_sm,
            Self::Sm => tokens.icon_size_md,
            Self::Md => tokens.icon_size_lg,
            Self::Lg => tokens.icon_size_xl,
        }
    }

    /// The box of a checkbox or radio of this size.
    pub fn mark_size(self, tokens: &Tokens) -> f32 {
        match self {
            Self::Xs => tokens.mark_size_xs,
            Self::Sm => tokens.mark_size_sm,
            Self::Md => tokens.mark_size_md,
            Self::Lg => tokens.mark_size_lg,
        }
    }

    /// A short name, as labs and docs print it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Xs => "xs",
            Self::Sm => "sm",
            Self::Md => "md",
            Self::Lg => "lg",
        }
    }
}
