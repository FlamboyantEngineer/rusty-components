//! The machine-readable code labs: QR codes and barcodes.

use egui::Ui;
use rusty_components::{
    Barcode, BarcodeFormat, QrCode, QrErrorCorrection, SegmentedChoice, Size, TextField,
};

use crate::section::{caption, section};

/// What the code samples keep between frames.
#[derive(Debug)]
pub struct CodeState {
    qr_text: String,
    barcode_text: String,
    format: BarcodeFormat,
}

impl Default for CodeState {
    fn default() -> Self {
        Self {
            qr_text: "https://example.com/recipes/42".to_owned(),
            barcode_text: "PACK-0042-LISBON".to_owned(),
            format: BarcodeFormat::Code128,
        }
    }
}

fn row(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 24.0;
        content(ui);
    });
}

fn labelled(ui: &mut Ui, text: &str, content: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        content(ui);
        caption(ui, text);
    });
}

/// QR codes: a live text, every error correction level, quiet zones and sizes, names and limits.
pub fn qr_code(ui: &mut Ui, state: &mut CodeState) {
    section(
        ui,
        "Live text",
        "Type to encode; the code is encoded again only when the text changes.",
        |ui| {
            ui.set_max_width(360.0);
            TextField::new("Text to encode", &mut state.qr_text).show(ui);
            ui.add_space(12.0);
            ui.add(QrCode::new(state.qr_text.clone()));
        },
    );
    section(
        ui,
        "Error correction levels",
        "Low, medium, quartile and high survive about 7, 15, 25 and 30 percent damage; higher levels need more modules.",
        |ui| {
            row(ui, |ui| {
                for level in [
                    QrErrorCorrection::Low,
                    QrErrorCorrection::Medium,
                    QrErrorCorrection::Quartile,
                    QrErrorCorrection::High,
                ] {
                    labelled(ui, level.name(), |ui| {
                        ui.add(
                            QrCode::new("https://example.com/recipes/42")
                                .error_correction(level)
                                .module_size(3.0),
                        );
                    });
                }
            });
        },
    );
    section(
        ui,
        "Quiet zone and module size",
        "The default 4-module margin readers expect, a tight one, and larger modules.",
        |ui| {
            row(ui, |ui| {
                for (quiet, size, text) in [
                    (4, 4.0, "quiet zone 4, module 4"),
                    (1, 4.0, "quiet zone 1"),
                    (4, 6.0, "module 6"),
                ] {
                    labelled(ui, text, |ui| {
                        ui.add(
                            QrCode::new("https://example.com")
                                .quiet_zone(quiet)
                                .module_size(size),
                        );
                    });
                }
            });
        },
    );
    section(
        ui,
        "Names and limits",
        "A caller's name, the largest version (2,331 bytes at medium) and a text too long for any version.",
        |ui| {
            row(ui, |ui| {
                labelled(ui, "named \"Guest network\"", |ui| {
                    ui.add(QrCode::new("WIFI:T:WPA;S:Guest;P:lemon-tree;;").label("Guest network"));
                });
                labelled(ui, "version 40", |ui| {
                    ui.add(QrCode::new("k".repeat(2331)).module_size(1.0));
                });
                labelled(ui, "too long", |ui| {
                    ui.add(QrCode::new("k".repeat(2332)));
                });
            });
        },
    );
}

const FORMATS: [(BarcodeFormat, &str, &str); 4] = [
    (BarcodeFormat::Code128, "Code 128", "PACK-0042-LISBON"),
    (BarcodeFormat::Ean13, "EAN-13", "400638133393"),
    (BarcodeFormat::UpcA, "UPC-A", "03600029145"),
    (BarcodeFormat::Ean8, "EAN-8", "9638507"),
];

/// Barcodes: a live value in every format, sizes and quiet zones, names and invalid values.
pub fn barcode(ui: &mut Ui, state: &mut CodeState) {
    section(
        ui,
        "Live value",
        "Choose a format and type a value; the digit formats add their check digit.",
        |ui| {
            ui.set_max_width(420.0);
            ui.add(
                SegmentedChoice::new(&mut state.format, FORMATS.map(|(f, name, _)| (f, name)))
                    .size(Size::Sm),
            );
            ui.add_space(8.0);
            TextField::new("Value to encode", &mut state.barcode_text).show(ui);
            ui.add_space(12.0);
            ui.add(
                Barcode::new(state.barcode_text.clone())
                    .format(state.format)
                    .show_value(true),
            );
        },
    );
    section(
        ui,
        "Formats",
        "Each format with and without its human-readable value.",
        |ui| {
            for (format, name, value) in FORMATS {
                row(ui, |ui| {
                    for show in [true, false] {
                        labelled(ui, name, |ui| {
                            ui.add(Barcode::new(value).format(format).show_value(show));
                        });
                    }
                });
                ui.add_space(12.0);
            }
        },
    );
    section(
        ui,
        "Module width, height and quiet zone",
        "One-point modules, a short symbol, and a wider quiet zone than the format needs.",
        |ui| {
            row(ui, |ui| {
                labelled(ui, "module 1", |ui| {
                    ui.add(Barcode::new("C7").module_width(1.0));
                });
                labelled(ui, "height 32", |ui| {
                    ui.add(Barcode::new("C7").height(32.0));
                });
                labelled(ui, "quiet zone 20", |ui| {
                    ui.add(Barcode::new("C7").quiet_zone(20));
                });
            });
        },
    );
    section(
        ui,
        "Names and invalid values",
        "A caller's name, then a wrong check digit, a character Code 128 cannot hold and a length UPC-A does not take.",
        |ui| {
            row(ui, |ui| {
                labelled(ui, "named \"Pears, 1 kg\"", |ui| {
                    ui.add(
                        Barcode::new("96385074")
                            .format(BarcodeFormat::Ean8)
                            .label("Pears, 1 kg")
                            .show_value(true),
                    );
                });
                labelled(ui, "checksum", |ui| {
                    ui.add(Barcode::new("4006381333932").format(BarcodeFormat::Ean13));
                });
                labelled(ui, "characters", |ui| {
                    ui.add(Barcode::new("Café"));
                });
                labelled(ui, "length", |ui| {
                    ui.add(Barcode::new("12345").format(BarcodeFormat::UpcA));
                });
            });
        },
    );
}
