//! Column widths: declared tracks, their bounds and how flexible columns share the room
//! (RC-TABLE-4).

/// How wide a column is (`width`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColumnWidth {
    /// A fixed width in points.
    Points(f32),
    /// A share of the room the other columns leave (`fr`); `Share(1.0)` by default.
    Share(f32),
    /// A percentage of the table's width.
    Percent(f32),
    /// The widest header or cell the column draws (`content`).
    Content,
}

impl Default for ColumnWidth {
    fn default() -> Self {
        Self::Share(1.0)
    }
}

/// The minimum of a flexible column that declares none.
pub(crate) const FLEX_MIN: f32 = 75.0;

/// A column's track: its width, already measured for `content`, and its bounds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Track {
    pub width: ColumnWidth,
    pub min: Option<f32>,
    pub max: Option<f32>,
}

impl Track {
    /// The bounds, a maximum never below the minimum; a flexible column's minimum is 75 points
    /// unless it declares one (RC-TABLE-4.1).
    pub fn bounds(&self) -> (f32, f32) {
        let flexible = !matches!(self.width, ColumnWidth::Points(_));
        let min = self
            .min
            .unwrap_or(if flexible { FLEX_MIN } else { 0.0 })
            .max(0.0);
        let max = self.max.unwrap_or(f32::INFINITY).max(min);
        (min, max)
    }

    /// The bounds a resize keeps: at least one point, as a kept width is a positive number of
    /// them (RC-TABLE-4.3).
    pub fn resize_bounds(&self) -> (f32, f32) {
        let (min, max) = self.bounds();
        let min = min.max(1.0);
        (min, max.max(min))
    }
}

/// Whether `width` is usable as an explicit width: a positive number of points, percent or share.
pub(crate) fn usable(width: ColumnWidth) -> bool {
    match width {
        ColumnWidth::Points(value) | ColumnWidth::Share(value) | ColumnWidth::Percent(value) => {
            value.is_finite() && value > 0.0
        }
        ColumnWidth::Content => true,
    }
}

/// Each track's width in a table `available` points wide: points and percentages kept in their
/// bounds, shares splitting what remains by weight, each held in its bounds and the rest shared
/// again among the others (RC-TABLE-4.1).
pub(crate) fn track_widths(tracks: &[Track], available: f32) -> Vec<f32> {
    let mut widths = vec![0.0; tracks.len()];
    let mut flexible = Vec::new();
    let mut fixed = 0.0;
    for ((at, track), slot) in tracks.iter().enumerate().zip(&mut widths) {
        let (min, max) = track.bounds();
        let width = match track.width {
            ColumnWidth::Points(points) if usable(track.width) => Some(points),
            ColumnWidth::Percent(percent) if usable(track.width) => {
                Some(available * percent / 100.0)
            }
            ColumnWidth::Share(weight) if usable(track.width) => {
                flexible.push((at, weight));
                None
            }
            ColumnWidth::Content => Some(min),
            ColumnWidth::Points(_) | ColumnWidth::Share(_) | ColumnWidth::Percent(_) => {
                flexible.push((at, 1.0));
                None
            }
        };
        if let Some(width) = width {
            *slot = width.clamp(min, max);
            fixed += *slot;
        }
    }
    // Shares: a column held at a bound leaves the sharing, and the rest share again.
    let mut open = flexible;
    let mut room = (available - fixed).max(0.0);
    loop {
        let weights: f32 = open.iter().map(|(_, weight)| weight).sum();
        if open.is_empty() || weights <= 0.0 {
            break;
        }
        let mut held = Vec::new();
        for &(at, weight) in &open {
            let (min, max) = tracks.get(at).map_or((0.0, f32::INFINITY), Track::bounds);
            let share = room * weight / weights;
            if share < min || share > max {
                held.push((at, share.clamp(min, max)));
            }
        }
        if held.is_empty() {
            for &(at, weight) in &open {
                if let Some(slot) = widths.get_mut(at) {
                    *slot = room * weight / weights;
                }
            }
            break;
        }
        for (at, width) in held {
            if let Some(slot) = widths.get_mut(at) {
                *slot = width;
            }
            room = (room - width).max(0.0);
            open.retain(|(open_at, _)| *open_at != at);
        }
    }
    widths
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(width: ColumnWidth, min: Option<f32>, max: Option<f32>) -> Track {
        Track { width, min, max }
    }

    #[test]
    fn shares_split_the_room_left_by_fixed_columns() {
        let tracks = [
            track(ColumnWidth::Points(100.0), None, None),
            track(ColumnWidth::Share(1.0), None, None),
            track(ColumnWidth::Share(3.0), None, None),
        ];
        assert_eq!(track_widths(&tracks, 500.0), vec![100.0, 100.0, 300.0]);
    }

    #[test]
    fn bounds_hold_and_the_rest_share_again() {
        let tracks = [
            track(ColumnWidth::Share(1.0), None, Some(50.0)),
            track(ColumnWidth::Share(1.0), None, None),
            track(ColumnWidth::Points(500.0), None, Some(200.0)),
            track(ColumnWidth::Percent(10.0), Some(90.0), None),
        ];
        // 1000 - 200 - 100 = 700: the first share stops at 75 (its max is below the default min).
        assert_eq!(
            track_widths(&tracks, 1000.0),
            vec![75.0, 625.0, 200.0, 100.0]
        );
        // No room: shares keep their minimums and the table scrolls.
        let narrow = track_widths(&tracks[..2], 0.0);
        assert_eq!(narrow, vec![75.0, 75.0]);
    }

    #[test]
    fn unusable_widths_fall_back_to_a_share() {
        assert!(!usable(ColumnWidth::Points(-4.0)));
        assert!(!usable(ColumnWidth::Share(f32::NAN)));
        let tracks = [
            track(ColumnWidth::Points(0.0), None, None),
            track(ColumnWidth::Share(1.0), None, None),
        ];
        assert_eq!(track_widths(&tracks, 300.0), vec![150.0, 150.0]);
    }
}
