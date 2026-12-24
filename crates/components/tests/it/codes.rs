//! QR codes and barcodes: the encoders against ui-components' reference vectors, and the widgets
//! driven through their accessibility tree.

use egui::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Barcode, BarcodeFormat, BarcodeInvalid, QrCode, QrErrorCorrection, QrSymbol, code128_values,
    ean_check_digit, encode_barcode, encode_qr,
};

/// The symbol drawn as rows of `#` (dark) and `.` (light).
fn draw_rows(symbol: &QrSymbol) -> Vec<String> {
    symbol
        .modules
        .iter()
        .map(|row| {
            row.iter()
                .map(|&dark| if dark { '#' } else { '.' })
                .collect()
        })
        .collect()
}

/// FNV-1a over the modules as `1` and `0`, row by row: ui-components' digest of large symbols.
fn digest(symbol: &QrSymbol) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for row in &symbol.modules {
        for &dark in row {
            hash = (hash ^ if dark { 49 } else { 48 }).wrapping_mul(0x0100_0193);
        }
    }
    format!("{hash:08x}")
}

// RC-QR-CODE-1.3: a known version 1 symbol, module for module.
#[test]
fn qr_draws_a_known_version_1_symbol() {
    let symbol = encode_qr("hello", QrErrorCorrection::Medium).expect("fits");
    assert_eq!((symbol.version, symbol.mask, symbol.size), (1, 0, 21));
    assert_eq!(
        draw_rows(&symbol),
        [
            "#######..##...#######",
            "#.....#.##....#.....#",
            "#.###.#..#.##.#.###.#",
            "#.###.#...##..#.###.#",
            "#.###.#.##..#.#.###.#",
            "#.....#.....#.#.....#",
            "#######.#.#.#.#######",
            "..........###........",
            "#.#.#.#..#.#....#..#.",
            "..#.##....#...#....##",
            ".#.#..#.###.#...#####",
            "##..#.........#....#.",
            ".##.#.##..#.#.#.#....",
            "........####.#.#..###",
            "#######...##.###..###",
            "#.....#...####.##....",
            "#.###.#.#.##.###...##",
            "#.###.#..#....##..##.",
            "#.###.#.###.#...#.#.#",
            "#.....#..#....#.#..#.",
            "#######.###.#.##...##",
        ]
    );
}

// RC-QR-CODE-1.3: a version 2 symbol with its alignment pattern.
#[test]
fn qr_draws_a_known_version_2_symbol() {
    let symbol = encode_qr("Requirement 12", QrErrorCorrection::Quartile).expect("fits");
    assert_eq!((symbol.version, symbol.mask, symbol.size), (2, 6, 25));
    assert_eq!(
        draw_rows(&symbol)[16..21],
        [
            "#.###.####.###.##########",
            "........#..#...##...#...#",
            "#######....#.##.#.#.#.#.#",
            "#.....#.#.#.##..#...##...",
            "#.###.#.##...########..#.",
        ]
    );
}

// RC-QR-CODE-1.1, RC-QR-CODE-1.2, RC-QR-CODE-1.3: versions, masks and modules match the reference
// symbols ui-components recorded from an independent encoder.
#[test]
fn qr_matches_the_reference_vectors() {
    use QrErrorCorrection::{High, Low, Medium, Quartile};
    let url = "https://example.com/recipes/42";
    let mixed = "Café crème — 東京 🍋";
    let x100 = "x".repeat(100);
    let q1200 = "q".repeat(1200);
    let k2331 = "k".repeat(2331);
    let vectors: [(&str, QrErrorCorrection, usize, u8, &str); 18] = [
        (url, Low, 2, 4, "3880f323"),
        (url, Medium, 3, 0, "81bc32a3"),
        (url, Quartile, 3, 0, "bf152167"),
        (url, High, 4, 0, "2cba1299"),
        (&x100, Low, 5, 0, "f13d504d"),
        (&x100, Medium, 6, 3, "5df8c42f"),
        (&x100, Quartile, 8, 0, "b2b908ed"),
        (&x100, High, 10, 0, "37054f11"),
        (&q1200, Low, 25, 0, "6da2f889"),
        (&q1200, Medium, 29, 4, "d6d83a74"),
        (&q1200, Quartile, 34, 1, "1ce58586"),
        (&q1200, High, 39, 4, "db1ac689"),
        (&k2331, Low, 36, 1, "73e005ae"),
        (&k2331, Medium, 40, 1, "b4c1b88e"),
        (mixed, Low, 2, 0, "bf907e3b"),
        (mixed, Medium, 3, 2, "86d5c94c"),
        (mixed, Quartile, 3, 3, "0be17805"),
        (mixed, High, 4, 1, "14a608ef"),
    ];
    for (index, (text, level, version, mask, expected)) in vectors.into_iter().enumerate() {
        let symbol = encode_qr(text, level).expect("fits");
        assert_eq!(
            (symbol.version, symbol.mask, symbol.size),
            (version, mask, version * 4 + 17),
            "vector {index}"
        );
        assert_eq!(digest(&symbol), expected, "vector {index}");
    }
}

// RC-QR-CODE-1.1: text too long for version 40 has no symbol.
#[test]
fn qr_rejects_text_too_long_for_version_40() {
    assert_eq!(
        encode_qr(&"k".repeat(2331), QrErrorCorrection::Medium).map(|s| s.version),
        Some(40)
    );
    assert!(encode_qr(&"k".repeat(2332), QrErrorCorrection::Medium).is_none());
    assert_eq!(
        encode_qr(&"k".repeat(2953), QrErrorCorrection::Low).map(|s| s.version),
        Some(40)
    );
    assert!(encode_qr(&"é".repeat(1477), QrErrorCorrection::Low).is_none());
}

// RC-QR-CODE-1.3: finder, timing and version patterns.
#[test]
fn qr_draws_finder_timing_and_version_patterns() {
    let symbol = encode_qr(&"x".repeat(100), QrErrorCorrection::Quartile).expect("fits");
    let rows = draw_rows(&symbol);
    let last = symbol.size - 1;
    for (x, y) in [(0, 0), (last - 6, 0), (0, last - 6)] {
        assert_eq!(&rows[y][x..x + 7], "#######");
        assert_eq!(&rows[y + 2][x..x + 7], "#.###.#");
    }
    let timing = &rows[6][8..last - 7];
    assert!(
        timing
            .chars()
            .enumerate()
            .all(|(i, c)| c == if i % 2 == 0 { '#' } else { '.' })
    );
    let version_bits: Vec<&str> = rows[..6]
        .iter()
        .map(|row| &row[last - 10..last - 7])
        .collect();
    assert_eq!(version_bits, ["..#", "###", ".##", ".#.", "...", "#.."]);
}

// RC-QR-CODE-3.1, RC-QR-CODE-2.3: the image is named by its text, by a label, or as too long.
#[test]
fn qr_code_is_a_named_image() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(QrCode::new("https://example.com"));
        ui.add(QrCode::new("https://example.com/a").label("Download page"));
        ui.add(QrCode::new("k".repeat(2332)));
    });
    harness.run();
    harness.get_by_role_and_label(Role::Image, "QR code: https://example.com");
    harness.get_by_role_and_label(Role::Image, "Download page");
    harness.get_by_role_and_label(Role::Image, "The text is too long for a QR code.");
}

// RC-QR-CODE-2.1: one module per `module_size` points plus the quiet zone on every side.
#[test]
fn qr_code_size_follows_modules_and_quiet_zone() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(QrCode::new("hello").module_size(5.0).quiet_zone(2));
    });
    harness.run();
    let node = harness.get_by_role_and_label(Role::Image, "QR code: hello");
    let rect = node.rect();
    // Version 1 is 21 modules: (21 + 2 × 2) × 5 = 125.
    assert!((rect.width() - 125.0).abs() < 0.5, "{rect:?}");
    assert!((rect.height() - 125.0).abs() < 0.5, "{rect:?}");
}

fn bars(value: &str, format: BarcodeFormat) -> String {
    encode_barcode(value, format)
        .map(|s| {
            s.modules
                .iter()
                .map(|&d| if d { '1' } else { '0' })
                .collect()
        })
        .unwrap_or_default()
}

// RC-BARCODE-1.4: the standards' examples, as an independent reader decoded them.
#[test]
fn barcode_matches_the_standard_vectors() {
    let vectors = [
        (
            BarcodeFormat::Ean13,
            "4006381333931",
            "10100011010100111010111101111010001001011001101010100001010000101000010111010010000101100110101",
        ),
        (
            BarcodeFormat::UpcA,
            "036000291452",
            "10100011010111101010111100011010001101000110101010110110011101001100110101110010011101101100101",
        ),
        (
            BarcodeFormat::Ean8,
            "96385074",
            "1010001011010111101111010110111010101001110111001010001001011100101",
        ),
        (
            BarcodeFormat::Code128,
            "Wikipedia",
            "11010010000111010001101000011010011000010010100001101001010011110010110010000100001001101000011010010010110000111100100101100011101011",
        ),
        (
            BarcodeFormat::Code128,
            "PACK-0042-LISBON",
            "1101001000011101110110101000110001000100011010110001110100110111001001110110010011101100110010011101100111001010011011100100011011101100010001011011101000100010110001000111011010111000110100011000101100011101011",
        ),
    ];
    for (format, value, expected) in vectors {
        assert_eq!(bars(value, format), expected, "{value}");
        assert_eq!(
            encode_barcode(value, format).map(|s| s.text),
            Ok(value.to_owned())
        );
    }
    assert_eq!(
        code128_values("Wikipedia"),
        [104, 55, 73, 75, 73, 80, 69, 68, 73, 65, 88]
    );
}

// RC-BARCODE-1.1: the symbol, its text and quiet zones, or why there is none.
#[test]
fn barcode_returns_symbol_or_reason() {
    let ean = encode_barcode("400638133393", BarcodeFormat::Ean13).expect("valid");
    assert_eq!(
        (ean.text.as_str(), ean.quiet_zone),
        ("4006381333931", [11, 7])
    );
    let code = encode_barcode("ABC", BarcodeFormat::Code128).expect("valid");
    assert_eq!((code.text.as_str(), code.quiet_zone), ("ABC", [10, 10]));
    let upc = encode_barcode("03600029145", BarcodeFormat::UpcA).expect("valid");
    assert_eq!(upc.quiet_zone, [9, 9]);
    let ean8 = encode_barcode("9638507", BarcodeFormat::Ean8).expect("valid");
    assert_eq!(ean8.quiet_zone, [7, 7]);
    assert_eq!(
        encode_barcode("4006381333932", BarcodeFormat::Ean13),
        Err(BarcodeInvalid::Checksum)
    );
}

// RC-BARCODE-1.2: code sets follow the characters ahead, and the check symbol closes them.
#[test]
fn code128_chooses_code_sets() {
    assert_eq!(code128_values("123456"), [105, 12, 34, 56, 44]);
    assert_eq!(code128_values("12345"), [105, 12, 34, 100, 21, 54]);
    assert_eq!(
        code128_values("A1234567B"),
        [104, 33, 17, 99, 23, 45, 67, 100, 34, 99]
    );
    assert_eq!(code128_values("X12345"), [104, 56, 17, 99, 23, 45, 87]);
    assert_eq!(code128_values("A123B"), [104, 33, 17, 18, 19, 34, 59]);
    assert_eq!(
        code128_values("Tab\there"),
        [104, 52, 65, 66, 101, 73, 100, 72, 69, 82, 69, 11]
    );
    assert_eq!(code128_values("\tA")[0], 103);
    for value in ["00", "Wikipedia", "Tab\there", "a\u{1}b", &"~".repeat(80)] {
        let modules = encode_barcode(value, BarcodeFormat::Code128)
            .expect("valid")
            .modules;
        // Start, data and check symbols are 11 modules each; the stop pattern is 13.
        assert_eq!((modules.len() - 13) % 11, 0, "{value}");
        assert!(modules[0] && modules[modules.len() - 1]);
    }
}

// RC-BARCODE-1.2: empty, long and non-ASCII values.
#[test]
fn code128_rejects_empty_long_and_non_ascii() {
    let code = |value: &str| encode_barcode(value, BarcodeFormat::Code128).map(|_| ());
    assert_eq!(code(""), Err(BarcodeInvalid::Length));
    assert_eq!(code(&"x".repeat(81)), Err(BarcodeInvalid::Length));
    assert_eq!(code(&"x".repeat(80)), Ok(()));
    assert_eq!(code("Café"), Err(BarcodeInvalid::Characters));
    assert_eq!(code("🍋"), Err(BarcodeInvalid::Characters));
}

// RC-BARCODE-1.3: the check digit is added or checked; other values are refused.
#[test]
fn ean_adds_or_checks_the_check_digit() {
    assert_eq!(ean_check_digit("400638133393"), 1);
    assert_eq!(ean_check_digit("03600029145"), 2);
    assert_eq!(ean_check_digit("9638507"), 4);
    assert_eq!(ean_check_digit("590123412345"), 7);
    let reason = |value: &str, format| encode_barcode(value, format).err();
    assert_eq!(
        reason("96385075", BarcodeFormat::Ean8),
        Some(BarcodeInvalid::Checksum)
    );
    assert_eq!(
        reason("036000291453", BarcodeFormat::UpcA),
        Some(BarcodeInvalid::Checksum)
    );
    assert_eq!(
        reason("40063813339", BarcodeFormat::Ean13),
        Some(BarcodeInvalid::Length)
    );
    assert_eq!(
        reason("40063813339312", BarcodeFormat::Ean13),
        Some(BarcodeInvalid::Length)
    );
    assert_eq!(
        reason("", BarcodeFormat::Ean8),
        Some(BarcodeInvalid::Length)
    );
    assert_eq!(
        reason("4006-38133393", BarcodeFormat::Ean13),
        Some(BarcodeInvalid::Characters)
    );
    assert_eq!(
        reason("٤٠٠٦٣٨١٣٣٣٩٣", BarcodeFormat::Ean13),
        Some(BarcodeInvalid::Characters)
    );
    assert_eq!(bars("400638133393", BarcodeFormat::Ean13).len(), 95);
    assert_eq!(
        bars("03600029145", BarcodeFormat::UpcA),
        bars("0036000291452", BarcodeFormat::Ean13)
    );
    assert_eq!(bars("9638507", BarcodeFormat::Ean8).len(), 67);
}

// RC-BARCODE-3.1, RC-BARCODE-2.4: named by format and value, by a label, or as not encodable.
#[test]
fn barcode_is_a_named_image() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(
            Barcode::new("400638133393")
                .format(BarcodeFormat::Ean13)
                .show_value(true),
        );
        ui.add(Barcode::new("PACK-7").label("Parcel label"));
        ui.add(Barcode::new("Café"));
    });
    harness.run();
    harness.get_by_role_and_label(Role::Image, "EAN-13 barcode: 4006381333931");
    harness.get_by_role_and_label(Role::Image, "Parcel label");
    harness.get_by_role_and_label(Role::Image, "This value cannot be encoded in Code 128.");
}

// RC-BARCODE-2.1: the width is the modules and quiet zones times the module width; the quiet
// zone is never smaller than the format's.
#[test]
fn barcode_width_follows_modules() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(
            Barcode::new("9638507")
                .format(BarcodeFormat::Ean8)
                .module_width(3.0)
                .height(40.0),
        );
        ui.add(
            Barcode::new("9638507")
                .format(BarcodeFormat::Ean8)
                .module_width(1.0)
                .quiet_zone(2)
                .label("Narrow"),
        );
    });
    harness.run();
    let wide = harness
        .get_by_role_and_label(Role::Image, "EAN-8 barcode: 96385074")
        .rect();
    // EAN-8: 7 + 67 + 7 = 81 modules at 3 points.
    assert!((wide.width() - 243.0).abs() < 0.5, "{wide:?}");
    assert!(
        (wide.height() - 48.0).abs() < 0.5,
        "{wide:?}: never under the 48 point minimum"
    );
    let narrow = harness.get_by_role_and_label(Role::Image, "Narrow").rect();
    // The asked quiet zone of 2 is below EAN-8's 7, so 81 modules at 1 point; the frame keeps its
    // 120 point minimum.
    assert!((narrow.width() - 120.0).abs() < 0.5, "{narrow:?}");
}

// RC-QR-CODE-2.1, RC-BARCODE-2.1: a quiet zone has an upper limit, whatever number is asked for.
#[test]
fn quiet_zones_have_a_limit() {
    let mut harness = Harness::new_ui(|ui| {
        egui::ScrollArea::both().show(ui, |ui| {
            for modules in [1000, usize::MAX] {
                ui.add(
                    QrCode::new("hello")
                        .module_size(1.0)
                        .quiet_zone(modules)
                        .label(format!("Square {}", modules == 1000)),
                );
                ui.add(
                    Barcode::new("9638507")
                        .format(BarcodeFormat::Ean8)
                        .module_width(1.0)
                        .quiet_zone(modules)
                        .label(format!("Bars {}", modules == 1000)),
                );
            }
        });
    });
    harness.run();
    for (name, modules) in [("Square", 21.0), ("Bars", 67.0)] {
        for asked in [true, false] {
            let label = format!("{name} {asked}");
            let rect = harness.get_by_role_and_label(Role::Image, &label).rect();
            assert!(
                (rect.width() - (modules + 2000.0)).abs() < 0.5,
                "{label}: {rect:?}"
            );
        }
    }
}

/// The dark bars a barcode paints, left to right: the squares of its one mesh.
fn painted_bars<S>(harness: &Harness<'_, S>) -> Vec<egui::Rect> {
    let mut bars: Vec<egui::Rect> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            let egui::Shape::Mesh(mesh) = &clipped.shape else {
                return None;
            };
            Some(mesh.vertices.chunks(4))
        })
        .flatten()
        .map(|square| {
            let corners: Vec<egui::Pos2> = square.iter().map(|vertex| vertex.pos).collect();
            egui::Rect::from_points(&corners)
        })
        .collect();
    bars.sort_by(|a, b| a.left().total_cmp(&b.left()));
    bars
}

// RC-BARCODE-2.2: `format` chooses the symbology; Code 128 by default.
#[test]
fn barcode_format_defaults_to_code_128() {
    let draw = |format: Option<BarcodeFormat>| {
        let mut harness = Harness::new_ui(move |ui| {
            let barcode = Barcode::new("12345670");
            ui.add(match format {
                Some(format) => barcode.format(format),
                None => barcode,
            });
        });
        harness.run();
        let name = harness
            .get_by_role(Role::Image)
            .accesskit_node()
            .label()
            .unwrap_or_default();
        let bars = painted_bars(&harness);
        (name, bars.len(), bars)
    };
    let (default_name, default_bars, default_rects) = draw(None);
    let (code128_name, code128_bars, code128_rects) = draw(Some(BarcodeFormat::Code128));
    let (ean_name, ean_bars, ean_rects) = draw(Some(BarcodeFormat::Ean8));
    assert_eq!(default_name, "Code 128 barcode: 12345670");
    assert_eq!(
        (default_name.as_str(), default_bars),
        (code128_name.as_str(), code128_bars)
    );
    assert_eq!(ean_name, "EAN-8 barcode: 12345670");
    assert_eq!(default_rects, code128_rects);
    assert_ne!(
        ean_rects, default_rects,
        "another symbology draws other bars"
    );
    let expected = |format| {
        let symbol = encode_barcode("12345670", format).expect("encodes");
        let mut runs = 0;
        let mut last = false;
        for dark in symbol.modules {
            if dark && !last {
                runs += 1;
            }
            last = dark;
        }
        runs
    };
    assert_eq!(default_bars, expected(BarcodeFormat::Code128));
    assert_eq!(ean_bars, expected(BarcodeFormat::Ean8));
}

// RC-BARCODE-2.3: `show_value` draws the text under the bars, centred, mono at the sm size with
// 0.08em letter spacing, 2 px below the bars and 4 px above the bottom.
#[test]
fn barcode_value_sits_under_the_bars() {
    let mut harness = Harness::new_ui(|ui| {
        rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
        ui.add(
            Barcode::new("400638133393")
                .format(BarcodeFormat::Ean13)
                .height(60.0)
                .show_value(true),
        );
    });
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let image = harness
        .get_by_role_and_label(Role::Image, "EAN-13 barcode: 4006381333931")
        .rect();
    let bars = painted_bars(&harness);
    let bottom = bars.iter().map(egui::Rect::bottom).fold(f32::MIN, f32::max);
    assert!(
        (bottom - (image.top() + 60.0)).abs() < 0.5,
        "{bottom} {image:?}"
    );
    let value = crate::drawing::painted_text(&harness, "4006381333931");
    let size = theme.tokens.font_size_sm;
    assert_eq!(value.format.font_id, theme.mono(size));
    assert!((value.format.extra_letter_spacing - size * 0.08).abs() < 0.01);
    assert!(
        (value.rect.top() - bottom - 2.0).abs() < 0.5,
        "{:?}",
        value.rect
    );
    assert!(
        (image.bottom() - value.rect.bottom() - 4.0).abs() < 0.5,
        "{:?} {image:?}",
        value.rect
    );
    assert!(
        (value.rect.center().x - image.center().x).abs() < 0.5,
        "centred"
    );
}

// RC-QR-CODE-2.2: `error_correction` chooses the level, and a stronger level needs more modules.
#[test]
fn qr_error_correction_chooses_the_level() {
    let text = "https://example.com/pages/42";
    let width = |level: Option<QrErrorCorrection>| {
        let mut harness = Harness::new_ui(move |ui| {
            let code = QrCode::new(text).module_size(4.0).quiet_zone(0);
            ui.add(match level {
                Some(level) => code.error_correction(level),
                None => code,
            });
        });
        harness.run();
        harness.get_by_role(Role::Image).rect().width()
    };
    for level in [QrErrorCorrection::Low, QrErrorCorrection::High] {
        let symbol = encode_qr(text, level).expect("fits");
        assert_eq!(symbol.error_correction, level);
        assert!(
            (width(Some(level)) - symbol.size as f32 * 4.0).abs() < 0.5,
            "{level:?}"
        );
    }
    let medium = encode_qr(text, QrErrorCorrection::Medium).expect("fits");
    assert!(
        (width(None) - medium.size as f32 * 4.0).abs() < 0.5,
        "Medium by default"
    );
    assert!(
        encode_qr(text, QrErrorCorrection::High).map(|s| s.size)
            > encode_qr(text, QrErrorCorrection::Low).map(|s| s.size)
    );
}

// RC-QR-CODE-2.1, RC-BARCODE-2.1: a symbol paints as one shape however many modules it has, on
// whole pixels at a fractional module size.
#[test]
fn a_symbol_paints_in_a_few_shapes() {
    let text = "grow ".repeat(200);
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 900.0))
        .build_ui(move |ui| {
            ui.add(QrCode::new(&text).module_size(3.3));
            ui.add(Barcode::new("CRATE-0042"));
        });
    harness.run();
    let painted = &harness.output().shapes;
    assert!(painted.len() < 12, "{} shapes", painted.len());
    let corners: Vec<egui::Pos2> = painted
        .iter()
        .filter_map(|shape| {
            let egui::Shape::Mesh(mesh) = &shape.shape else {
                return None;
            };
            Some(mesh.vertices.iter().map(|vertex| vertex.pos))
        })
        .flatten()
        .collect();
    assert!(corners.len() > 4_000, "{} corners", corners.len());
    assert!(
        corners
            .iter()
            .all(|at| at.x.fract() == 0.0 && at.y.fract() == 0.0)
    );
}
