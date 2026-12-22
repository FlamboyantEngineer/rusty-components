//! Streaming channels: samples appended from any thread while the chart draws (RC-CHART-18).

use std::sync::{Arc, Mutex, PoisonError};

use super::LinkedChannel;

/// A channel that grows as samples arrive. Push from any thread, at any rate; the chart reads a
/// snapshot each frame through [`ChannelStream::channel`] and keeps the last samples the stream
/// was told to keep.
pub struct ChannelStream {
    inner: Mutex<Inner>,
}

struct Inner {
    channel: Arc<LinkedChannel>,
    count: Option<usize>,
    span: Option<f64>,
    repaint: Option<egui::Context>,
}

impl ChannelStream {
    /// A stream that starts from `channel` (often empty) and keeps everything until told
    /// otherwise.
    pub fn new(channel: LinkedChannel) -> Self {
        Self {
            inner: Mutex::new(Inner {
                channel: Arc::new(channel),
                count: None,
                span: None,
                repaint: None,
            }),
        }
    }

    fn with<T>(&self, f: impl FnOnce(&mut Inner) -> T) -> T {
        f(&mut self.inner.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Keeps at most the newest `count` samples.
    #[must_use]
    pub fn keep_last(self, count: usize) -> Self {
        self.with(|inner| inner.count = Some(count.max(1)));
        self
    }

    /// Keeps only samples less than `span` older (in x) than the newest one.
    #[must_use]
    pub fn keep_span(self, span: f64) -> Self {
        if span.is_finite() && span > 0.0 {
            self.with(|inner| inner.span = Some(span));
        }
        self
    }

    /// Repaints `ctx` after every push, so a chart drawn there redraws on new data.
    pub fn repaint_on_push(&self, ctx: &egui::Context) {
        self.with(|inner| inner.repaint = Some(ctx.clone()));
    }

    /// Appends one `(x, y)` sample to an amplitude channel. The samples kept move only now and
    /// then, so a push stays cheap however many there are; the first after
    /// [`ChannelStream::channel`] copies them while that snapshot is held. [`ChannelStream::extend`]
    /// takes a batch in one go.
    pub fn push(&self, x: f64, y: f64) {
        self.extend([(x, y)]);
    }

    /// Appends one `(x, state)` sample to a state channel.
    pub fn push_state(&self, x: f64, state: usize) {
        self.append(std::iter::once((x, f64::NAN, Some(state))));
    }

    /// Appends `(x, y)` samples to an amplitude channel.
    pub fn extend(&self, samples: impl IntoIterator<Item = (f64, f64)>) {
        self.append(samples.into_iter().map(|(x, y)| (x, y, None)));
    }

    fn append(&self, samples: impl IntoIterator<Item = (f64, f64, Option<usize>)>) {
        let repaint = self.with(|inner| {
            let (count, span) = (inner.count, inner.span);
            let channel = Arc::make_mut(&mut inner.channel);
            channel.append(samples);
            channel.keep(count, span);
            inner.repaint.clone()
        });
        if let Some(ctx) = repaint {
            ctx.request_repaint();
        }
    }

    /// Removes every sample.
    pub fn clear(&self) {
        self.with(|inner| Arc::make_mut(&mut inner.channel).keep(Some(0), None));
    }

    /// The channel as it stands: hand it to [`LinkedLineChart::channel`](super::LinkedLineChart::channel)
    /// each frame.
    pub fn channel(&self) -> Arc<LinkedChannel> {
        self.with(|inner| Arc::clone(&inner.channel))
    }
}

impl std::fmt::Debug for ChannelStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let len = self.with(|inner| inner.channel.samples.len());
        f.debug_struct("ChannelStream")
            .field("samples", &len)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::linked::ChannelState;

    // RC-CHART-18.1: pushes keep x order and the stream keeps only its newest samples.
    #[test]
    fn pushes_append_in_order_and_old_samples_drop() {
        let stream = ChannelStream::new(LinkedChannel::new("v", "Voltage", [])).keep_last(3);
        for x in [1.0, 2.0, 4.0, 3.0, 5.0] {
            stream.push(x, x * 10.0);
        }
        let xs: Vec<f64> = stream.channel().samples.iter().map(|s| s.x).collect();
        assert_eq!(xs, vec![3.0, 4.0, 5.0]);
        let spans = ChannelStream::new(LinkedChannel::new("v", "Voltage", [])).keep_span(2.0);
        spans.extend((0..10).map(|x| (f64::from(x), 0.0)));
        assert_eq!(spans.channel().samples.first().map(|s| s.x), Some(7.0));
    }

    // RC-CHART-18.1: single pushes into a long full stream leave exactly its newest samples in x
    // order, and hold no more than the slack beyond them. Moving all of them on every push would
    // take minutes here.
    #[test]
    fn a_full_stream_keeps_its_newest_samples_cheaply() {
        const KEPT: usize = 50_000;
        let stream = ChannelStream::new(LinkedChannel::new("v", "Voltage", [])).keep_last(KEPT);
        for x in 0..200_000 {
            stream.push(f64::from(x), 1.0);
        }
        let channel = stream.channel();
        assert_eq!(channel.samples.len(), KEPT);
        let expected = (150_000..200_000).map(f64::from);
        assert!(channel.samples.iter().map(|s| s.x).eq(expected));
        assert_eq!(
            channel.x_extent(crate::chart::AxisScale::Linear),
            Some((150_000.0, 199_999.0))
        );
        stream.clear();
        assert!(stream.channel().samples.is_empty());
        stream.push(1.0, 2.0);
        assert_eq!(stream.channel().samples.len(), 1);
    }

    // RC-CHART-18.1: a state stream reads its states back.
    #[test]
    fn state_pushes_keep_their_state() {
        let states = [ChannelState::new("OFF"), ChannelState::new("ON")];
        let stream = ChannelStream::new(LinkedChannel::states("d", "Enable", states, []));
        stream.push_state(0.0, 1);
        stream.push_state(1.0, 0);
        stream.push_state(2.0, 7);
        let channel = stream.channel();
        let read = |x: f64| {
            channel
                .sample_at(x, crate::chart::AxisScale::Linear)
                .map(|reading| channel.text(reading, None))
        };
        assert_eq!(read(0.5).as_deref(), Some("ON"));
        assert_eq!(read(1.5).as_deref(), Some("OFF"));
        assert_eq!(read(2.5), None);
    }
}
