//! The linked line chart's signal samples: state channels, the rows layout and a live stream
//! of channels arriving at different rates.

use std::sync::Arc;

use egui::Ui;
use rusty_components::{
    BusValue, Button, ChannelState, ChannelStream, ChartCursor, ClockEdge, LinkedChannel,
    LinkedLayout, LinkedLineChart, Radix, SampleMark, SampleShape, SegmentedChoice, StateStyle,
    Switch, Tone,
};

use crate::section::{row, section};

/// What the signal samples keep between frames.
#[derive(Default)]
pub struct SignalState {
    segments: bool,
    readings: bool,
    rows: usize,
    live_layout: usize,
    radix: usize,
    mark_shape: usize,
    mark_color: usize,
    capture: Option<Signals>,
    live: Option<Live>,
}

impl std::fmt::Debug for SignalState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SignalState")
    }
}

/// A fixed capture: two amplitudes and five state channels.
struct Signals {
    voltage: Arc<LinkedChannel>,
    current: Arc<LinkedChannel>,
    enable: Vec<(f64, usize)>,
    mode: Vec<(f64, usize)>,
    clock: Vec<(f64, usize)>,
    bits: Vec<Vec<(f64, usize)>>,
}

/// A small, repeatable noise in [0, 1) from an integer.
fn noise(n: u64) -> f64 {
    let mut x = n.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03;
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 32;
    (x >> 11) as f64 / (1u64 << 53) as f64
}

fn enable_states() -> Vec<ChannelState> {
    vec![
        ChannelState::new("OFF"),
        ChannelState::new("ON").tone(Tone::Success),
        ChannelState::new("Hi-Z").floating(true),
    ]
}

fn mode_states() -> Vec<ChannelState> {
    vec![
        ChannelState::new("Idle"),
        ChannelState::new("Start").tone(Tone::Info),
        ChannelState::new("Run").tone(Tone::Success),
        ChannelState::new("Fault").tone(Tone::Danger),
    ]
}

fn bit_states() -> Vec<ChannelState> {
    vec![ChannelState::new("0"), ChannelState::new("1")]
}

fn signals() -> Signals {
    let voltage = (0..=1000).map(|i| {
        let t = f64::from(i) / 100.0;
        (t, 3.3 * (1.0 - (-t * 1.4).exp()) + 0.08 * (t * 9.0).sin())
    });
    let current = (0..=1000).map(|i| {
        let t = f64::from(i) / 100.0;
        (t, 0.4 + 0.3 * (t * 1.7).sin() * (-t / 6.0).exp())
    });
    let enable = vec![(0.0, 2), (0.6, 0), (1.2, 1), (6.5, 0), (7.4, 1), (9.2, 2)];
    let mode = vec![
        (0.0, 0),
        (1.2, 1),
        (2.4, 2),
        (5.1, 3),
        (5.9, 0),
        (7.4, 1),
        (8.0, 2),
    ];
    let clock = (0..=100)
        .map(|i| (f64::from(i) / 10.0, usize::from(i % 2 == 1)))
        .collect();
    let bits = (0..8u64)
        .map(|bit| {
            (0..40u64)
                .map(|i| (i as f64 / 4.0, usize::from(noise(bit * 97 + i) > 0.5)))
                .collect()
        })
        .collect();
    Signals {
        voltage: Arc::new(LinkedChannel::new("voltage", "Voltage", voltage).unit("V")),
        current: Arc::new(
            LinkedChannel::new("current", "Current", current)
                .unit("A")
                .format_y(|value| format!("{value:.2}")),
        ),
        enable,
        mode,
        clock,
        bits,
    }
}

fn seconds(value: f64) -> String {
    format!("{value:.1} s")
}

fn state_style(segments: bool) -> StateStyle {
    if segments {
        StateStyle::Segments
    } else {
        StateStyle::Steps
    }
}

/// The signal sections of the linked line chart lab.
pub fn signals_lab(ui: &mut Ui, state: &mut SignalState) {
    if state.rows == 0 {
        state.rows = 5;
        state.readings = true;
    }
    section(
        ui,
        "State channels",
        "A state channel names its states and holds each until the next sample: as steps, a level per state with floating Hi-Z dashed at mid-height, or as labelled segments. Names show in each run that fits, in the cursor readings and on the axis; Fault draws in the danger tone.",
        |ui| {
            row(ui, |ui| {
                ui.add(Switch::new(&mut state.segments, "Mode as steps"));
                ui.add(Switch::new(&mut state.readings, "Readings table"));
            });
            ui.add_space(8.0);
            let signals = state.capture.get_or_insert_with(signals);
            let mode_style = state_style(!state.segments);
            LinkedLineChart::new("signals-stacked", "Power-up")
                .channel(Arc::clone(&signals.voltage))
                .channel(LinkedChannel::states(
                    "enable",
                    "Enable",
                    enable_states(),
                    signals.enable.clone(),
                ))
                .channel(
                    LinkedChannel::states("mode", "Mode", mode_states(), signals.mode.clone())
                        .state_style(mode_style),
                )
                .channel_height(120.0)
                .default_cursors(vec![ChartCursor::new("A", 1.0), ChartCursor::new("B", 5.5)])
                .show_readings(state.readings)
                .format_x(seconds)
                .x_label("Time")
                .show(ui);
        },
    );
    section(
        ui,
        "Rows",
        "The rows layout draws every channel as a compact row of one plot, like a logic analyzer: amplitudes fitted to what is visible with their low and high beside the name, states as steps or segments. Add and remove rows; the cursors and zoom stay.",
        |ui| {
            row(ui, |ui| {
                if ui.add(Button::new("Add row")).clicked() {
                    state.rows = (state.rows + 1).min(13);
                }
                if ui
                    .add(Button::new("Remove row").enabled(state.rows > 1))
                    .clicked()
                {
                    state.rows -= 1;
                }
            });
            ui.add_space(8.0);
            let signals = state.capture.get_or_insert_with(signals);
            let mut channels: Vec<Arc<LinkedChannel>> = vec![
                Arc::clone(&signals.voltage),
                Arc::new(LinkedChannel::states(
                    "enable",
                    "Enable",
                    enable_states(),
                    signals.enable.clone(),
                )),
                Arc::new(
                    LinkedChannel::states("mode", "Mode", mode_states(), signals.mode.clone())
                        .state_style(StateStyle::Segments),
                ),
                Arc::new(LinkedChannel::states(
                    "clock",
                    "Clock",
                    bit_states(),
                    signals.clock.clone(),
                )),
                Arc::clone(&signals.current),
            ];
            for (bit, samples) in signals.bits.iter().enumerate() {
                channels.push(Arc::new(LinkedChannel::states(
                    format!("d{bit}"),
                    format!("D{bit}"),
                    bit_states(),
                    samples.clone(),
                )));
            }
            let mut chart = LinkedLineChart::new("signals-rows", "Logic capture")
                .layout(LinkedLayout::Rows)
                .allows_y_zoom(true)
                .allows_y_pan(true)
                .default_cursors(vec![ChartCursor::new("A", 2.0), ChartCursor::new("B", 3.0)])
                .show_readings(state.readings)
                .format_x(seconds)
                .x_label("Time");
            for channel in channels.into_iter().take(state.rows) {
                chart = chart.channel(channel);
            }
            chart.show(ui);
        },
    );
    section(
        ui,
        "SPI bus",
        "Two SPI transfers in rows: the clock, chip select (active low), each data line's bits and the bytes decoded from them. Decoded rows mark the start and stop of each transfer and name the acknowledgement byte. Points mark where each data line is read: MOSI on the clock's rising edge, MISO 0.15 µs after it; choose the points' shape and color. Choose how values are written, or right-click a decoded row's name.",
        |ui| {
            row(ui, |ui| {
                ui.add(SegmentedChoice::new(
                    &mut state.radix,
                    [(0, "Hex"), (1, "Dec"), (2, "Bin")],
                ));
            });
            row(ui, |ui| {
                ui.add(SegmentedChoice::new(
                    &mut state.mark_shape,
                    SampleShape::ALL
                        .iter()
                        .enumerate()
                        .map(|(index, shape)| (index, shape.label())),
                ));
                ui.add(SegmentedChoice::new(
                    &mut state.mark_color,
                    [(0, "State color"), (1, "Warning"), (2, "Info")],
                ));
            });
            ui.add_space(8.0);
            let radix = [Radix::Hex, Radix::Dec, Radix::Bin][state.radix.min(2)];
            let mut mark = SampleMark::new(SampleShape::ALL[state.mark_shape.min(5)]);
            match state.mark_color {
                1 => mark = mark.tone(Tone::Warning),
                2 => mark = mark.tone(Tone::Info),
                _ => {}
            }
            let mut chart = LinkedLineChart::new("signals-spi", "SPI transfers")
                .layout(LinkedLayout::Rows)
                .default_cursors(vec![
                    ChartCursor::new("A", 2.0),
                    ChartCursor::new("B", 10.0),
                ])
                .show_readings(state.readings)
                .format_x(|value| format!("{value:.1} µs"))
                .x_label("Time");
            for channel in spi(radix, mark) {
                chart = chart.channel(channel);
            }
            chart.show(ui);
        },
    );
    section(
        ui,
        "I2C bus",
        "One I2C transaction at 100 kHz: a write of register 0x10 to device 0x50, then a repeated start and a one-byte read ended by NACK. SDA is read in the middle of each SCL high, 2.5 µs after the rising edge; the decoded row names start, address, direction, ACK, NACK and stop, shortened to a letter where a name does not fit until you zoom in.",
        |ui| {
            let radix = [Radix::Hex, Radix::Dec, Radix::Bin][state.radix.min(2)];
            let mut chart = LinkedLineChart::new("signals-i2c", "I2C transaction")
                .layout(LinkedLayout::Rows)
                .default_cursors(vec![
                    ChartCursor::new("A", 17.5),
                    ChartCursor::new("B", 97.5),
                ])
                .show_readings(state.readings)
                .format_x(|value| format!("{value:.1} µs"))
                .x_label("Time");
            for channel in i2c(radix) {
                chart = chart.channel(channel);
            }
            chart.show(ui);
        },
    );
    section(
        ui,
        "Live stream",
        "Channels stream in at different rates: the voltage 200 times a second, the clock 20, the mode and enable lines when they change. The view follows the newest 10 s; pan or zoom to pause it, press Live to follow again. Each stream keeps its last 60 s.",
        |ui| {
            row(ui, |ui| {
                ui.add(SegmentedChoice::new(
                    &mut state.live_layout,
                    [(0, "Rows"), (1, "Stacked"), (2, "Overlay")],
                ));
            });
            ui.add_space(8.0);
            let live = state.live.get_or_insert_with(|| Live::new(ui.ctx()));
            live.feed(ui.input(|input| input.time));
            let layout = match state.live_layout {
                1 => LinkedLayout::Stacked,
                2 => LinkedLayout::Overlay,
                _ => LinkedLayout::Rows,
            };
            let mut chart = LinkedLineChart::new(("signals-live", state.live_layout), "Live")
                .layout(layout)
                .live(10.0)
                .allows_y_zoom(true)
                .allows_y_pan(true)
                .channel_height(120.0)
                .show_readings(state.readings)
                .format_x(seconds)
                .x_label("Time");
            for stream in &live.streams {
                chart = chart.channel(stream.channel());
            }
            chart.show(ui);
            ui.ctx().request_repaint();
        },
    );
}

/// One SPI transfer: where chip select falls, and the bytes sent and received.
struct Transfer {
    at: f64,
    mosi: &'static [u64],
    miso: &'static [u64],
}

/// The byte a device sends to acknowledge a command, named ACK on the decoded row.
const ACK: u64 = 0x06;

/// Two SPI transfers (mode 0, MSB first, one bit a microsecond) as the rows of a capture.
fn spi(radix: Radix, mark: SampleMark) -> Vec<LinkedChannel> {
    let transfers = [
        Transfer {
            at: 1.0,
            mosi: &[0x9F, 0x00, 0x00],
            miso: &[ACK, 0xEF, 0x40],
        },
        Transfer {
            at: 35.0,
            mosi: &[0x05, 0x00],
            miso: &[ACK, 0x02],
        },
    ];
    let mut clock = vec![(0.0, 0)];
    let mut select = vec![(0.0, 1)];
    let mut mosi = vec![(0.0, 0)];
    let mut miso = vec![(0.0, 2)];
    let mut mosi_bus = vec![(0.0, BusValue::Idle)];
    let mut miso_bus = vec![(0.0, BusValue::Idle)];
    for transfer in &transfers {
        select.push((transfer.at, 0));
        let first = transfer.at + 3.0;
        mosi_bus.push((transfer.at, BusValue::Mark(0)));
        miso_bus.push((transfer.at, BusValue::Mark(0)));
        for (index, (&out, &back)) in transfer.mosi.iter().zip(transfer.miso).enumerate() {
            let start = first + 8.0 * index as f64;
            mosi_bus.push((start, BusValue::Value(out)));
            miso_bus.push((
                start,
                if back == ACK {
                    BusValue::Mark(1)
                } else {
                    BusValue::Value(back)
                },
            ));
            for bit in 0..8u32 {
                let t = start + f64::from(bit);
                let shift = 7 - bit;
                clock.push((t, 0));
                clock.push((t + 0.5, 1));
                mosi.push((t, usize::from((out >> shift) & 1 == 1)));
                miso.push((t, usize::from((back >> shift) & 1 == 1)));
            }
        }
        let end = first + 8.0 * transfer.mosi.len() as f64;
        clock.push((end, 0));
        mosi.push((end, 0));
        miso.push((end, 2));
        mosi_bus.push((end, BusValue::Mark(2)));
        miso_bus.push((end, BusValue::Mark(2)));
        select.push((end + 3.0, 1));
        mosi_bus.push((end + 3.0, BusValue::Idle));
        miso_bus.push((end + 3.0, BusValue::Idle));
    }
    let close = 60.0;
    for line in [&mut clock, &mut select, &mut mosi, &mut miso] {
        let last = line.last().map_or(0, |sample| sample.1);
        line.push((close, last));
    }
    mosi_bus.push((close, BusValue::Idle));
    miso_bus.push((close, BusValue::Idle));
    let marks = || {
        vec![
            ChannelState::new("Start").tone(Tone::Info),
            ChannelState::new("ACK").tone(Tone::Success),
            ChannelState::new("Stop"),
        ]
    };
    vec![
        LinkedChannel::states("clk", "CLK", bit_states(), clock).state_names(false),
        LinkedChannel::states(
            "cs",
            "CS",
            vec![
                ChannelState::new("Active").tone(Tone::Info),
                ChannelState::new("Idle"),
            ],
            select,
        ),
        // Mode 0: both lines are read on the clock's rising edge; MISO a little later, as its
        // device answers after a delay.
        LinkedChannel::states("mosi", "MOSI", bit_states(), mosi)
            .state_names(false)
            .sampled_on("clk", ClockEdge::Rising, 0.0)
            .sample_mark(mark),
        LinkedChannel::bus("mosi-bytes", "MOSI data", 8, marks(), mosi_bus).radix(radix),
        LinkedChannel::states(
            "miso",
            "MISO",
            vec![
                ChannelState::new("0"),
                ChannelState::new("1"),
                ChannelState::new("Hi-Z").floating(true),
            ],
            miso,
        )
        .state_names(false)
        .sampled_on("clk", ClockEdge::Rising, 0.15)
        .sample_mark(mark),
        LinkedChannel::bus("miso-bytes", "MISO data", 8, marks(), miso_bus).radix(radix),
    ]
}

/// The marks of a decoded I2C row, by index.
const I2C_START: usize = 0;
const I2C_WRITE: usize = 1;
const I2C_READ: usize = 2;
const I2C_ACK: usize = 3;
const I2C_NACK: usize = 4;
const I2C_STOP: usize = 5;

/// Builds an I2C capture: SCL and SDA levels and the decoded row, one bit 10 µs.
#[derive(Default)]
struct I2c {
    at: f64,
    scl: Vec<(f64, usize)>,
    sda: Vec<(f64, usize)>,
    decoded: Vec<(f64, BusValue)>,
}

impl I2c {
    /// A start (or repeated start): SDA falls while SCL is high.
    fn start(&mut self) {
        let t = self.at;
        self.decoded.push((t, BusValue::Mark(I2C_START)));
        self.sda.push((t + 1.0, 1));
        self.scl.push((t + 5.0, 1));
        self.sda.push((t + 7.5, 0));
        self.scl.push((t + 10.0, 0));
        self.at += 10.0;
    }

    /// One bit: SDA set while SCL is low, held through the SCL high.
    fn bit(&mut self, high: bool) {
        let t = self.at;
        self.sda.push((t + 1.0, usize::from(high)));
        self.scl.push((t + 5.0, 1));
        self.scl.push((t + 10.0, 0));
        self.at += 10.0;
    }

    /// `count` bits of `value`, most significant first, decoded as one value.
    fn value(&mut self, value: u64, count: u32) {
        self.decoded.push((self.at, BusValue::Value(value)));
        for bit in (0..count).rev() {
            self.bit((value >> bit) & 1 == 1);
        }
    }

    /// A one-bit field decoded as a mark: direction, ACK or NACK.
    fn mark(&mut self, high: bool, mark: usize) {
        self.decoded.push((self.at, BusValue::Mark(mark)));
        self.bit(high);
    }

    /// A stop: SDA rises while SCL is high.
    fn stop(&mut self) {
        let t = self.at;
        self.decoded.push((t, BusValue::Mark(I2C_STOP)));
        self.sda.push((t + 1.0, 0));
        self.scl.push((t + 5.0, 1));
        self.sda.push((t + 7.5, 1));
        self.decoded.push((t + 10.0, BusValue::Idle));
        self.at += 10.0;
    }
}

/// A register write then a one-byte read, through a repeated start, as I2C rows.
fn i2c(radix: Radix) -> Vec<LinkedChannel> {
    let mut bus = I2c {
        at: 5.0,
        scl: vec![(0.0, 1)],
        sda: vec![(0.0, 1)],
        decoded: vec![(0.0, BusValue::Idle)],
    };
    bus.start();
    bus.value(0x50, 7);
    bus.mark(false, I2C_WRITE);
    bus.mark(false, I2C_ACK);
    bus.value(0x10, 8);
    bus.mark(false, I2C_ACK);
    bus.start();
    bus.value(0x50, 7);
    bus.mark(true, I2C_READ);
    bus.mark(false, I2C_ACK);
    bus.value(0x5A, 8);
    bus.mark(true, I2C_NACK);
    bus.stop();
    let close = bus.at + 5.0;
    bus.scl.push((close, 1));
    bus.sda.push((close, 1));
    bus.decoded.push((close, BusValue::Idle));
    let marks = vec![
        ChannelState::new("Start").tone(Tone::Info),
        ChannelState::new("W"),
        ChannelState::new("R"),
        ChannelState::new("ACK").tone(Tone::Success),
        ChannelState::new("NACK").tone(Tone::Warning),
        ChannelState::new("Stop"),
    ];
    vec![
        LinkedChannel::states("scl", "SCL", bit_states(), bus.scl).state_names(false),
        LinkedChannel::states("sda", "SDA", bit_states(), bus.sda)
            .state_names(false)
            .sampled_on("scl", ClockEdge::Rising, 2.5),
        LinkedChannel::bus("sda-bytes", "SDA data", 8, marks, bus.decoded).radix(radix),
    ]
}

/// Streams fed from the frame clock, standing in for samples arriving from devices.
struct Live {
    streams: Vec<ChannelStream>,
    start: Option<f64>,
    /// The last time each stream was fed up to, in seconds since the start.
    fed: [f64; 4],
}

impl Live {
    fn new(ctx: &egui::Context) -> Self {
        let streams = vec![
            ChannelStream::new(LinkedChannel::new("voltage", "Voltage", []).unit("V")),
            ChannelStream::new(LinkedChannel::states(
                "enable",
                "Enable",
                enable_states(),
                [],
            )),
            ChannelStream::new(
                LinkedChannel::states("mode", "Mode", mode_states(), [])
                    .state_style(StateStyle::Segments),
            ),
            ChannelStream::new(LinkedChannel::states("clock", "Clock", bit_states(), [])),
        ];
        let streams: Vec<ChannelStream> = streams
            .into_iter()
            .map(|stream| stream.keep_span(60.0))
            .collect();
        for stream in &streams {
            stream.repaint_on_push(ctx);
        }
        Self {
            streams,
            start: None,
            fed: [0.0; 4],
        }
    }

    /// Pushes every sample due between the last frame and `time`, each stream at its own rate.
    fn feed(&mut self, time: f64) {
        let start = *self.start.get_or_insert(time);
        let now = time - start;
        // Voltage: 200 samples a second.
        let step = 1.0 / 200.0;
        while self.fed[0] + step <= now {
            self.fed[0] += step;
            let t = self.fed[0];
            let wobble = 0.3 * (t * 2.1).sin() + 0.05 * (t * 31.0).sin();
            self.streams[0].push(t, 2.5 + wobble + 0.04 * (noise((t * 200.0) as u64) - 0.5));
        }
        // Enable and mode: a change every half second or so, pushed only when it happens.
        while self.fed[1] + 0.5 <= now {
            self.fed[1] += 0.5;
            let tick = (self.fed[1] * 2.0) as u64;
            if noise(tick) < 0.35 {
                let state = if noise(tick + 7) < 0.15 {
                    2
                } else {
                    usize::from(noise(tick + 3) < 0.6)
                };
                self.streams[1].push_state(self.fed[1] + 0.13 * noise(tick + 1), state);
            }
            if noise(tick + 11) < 0.3 {
                let state = if noise(tick + 13) < 0.1 {
                    3
                } else {
                    (tick % 3) as usize
                };
                self.streams[2].push_state(self.fed[1] + 0.2 * noise(tick + 5), state);
            }
        }
        // Clock: 20 edges a second.
        while self.fed[3] + 0.05 <= now {
            self.fed[3] += 0.05;
            let tick = (self.fed[3] * 20.0).round() as u64;
            self.streams[3].push_state(self.fed[3], usize::from(tick % 2 == 1));
        }
    }
}
