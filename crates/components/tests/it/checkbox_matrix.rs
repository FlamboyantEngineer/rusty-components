//! Behaviour of the checkbox matrix, driven by role and label as a user would.

use egui::{Key, Role, accesskit::Toggled};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::CheckboxMatrix;

use super::support::{Drive as _, focused_label, page_of};

#[derive(Default)]
struct Notices {
    mail: [bool; 2],
    push: [bool; 2],
    single: [bool; 1],
    changes: u32,
    rows: u32,
}

fn matrix(width: f32) -> Harness<'static, Notices> {
    let mut harness = page_of(Notices::default(), move |ui, notices| {
        ui.set_width(width);
        let shown = CheckboxMatrix::new("Notifications", ["Work", "Home"]).show(ui, |rows| {
            let mail = rows.row("Send a mail", &mut notices.mail);
            let push = rows.row("Show a message on every device", &mut notices.push);
            rows.row("Call", &mut notices.single);
            u32::from(mail) + u32::from(push)
        });
        notices.rows += shown.inner;
        notices.changes += u32::from(shown.response.changed());
    });
    harness.run();
    harness
}

// RC-CHECKBOX-MATRIX-1.1, RC-CHECKBOX-MATRIX-1.2: the column names stand once, centred over their
// checkboxes, which line up beside the row names.
#[test]
fn checkboxes_line_up_under_their_column() {
    let harness = matrix(360.0);
    let _ = harness.get_by_role_and_label(Role::Group, "Notifications");
    assert_eq!(harness.query_all_by_label("Work").count(), 1);
    for column in ["Work", "Home"] {
        let name = harness.rect_of(Role::Label, column).center().x;
        for row in ["Send a mail", "Show a message on every device"] {
            let check = harness.rect_of(Role::CheckBox, &format!("{column} · {row}"));
            assert!((check.center().x - name).abs() < 1.5, "{column} {row}");
            let text = harness.rect_of(Role::Label, row);
            assert!((check.center().y - text.center().y).abs() < 2.0, "{row}");
            assert!(text.right() < check.left());
        }
    }
    let apart = harness.rect_of(Role::Label, "Home").center().x
        - harness.rect_of(Role::Label, "Work").center().x;
    assert!((apart - 76.0).abs() < 1.0, "{apart}");
    let heights = ["Work", "Home"].map(|column| harness.rect_of(Role::Label, column).center().y);
    assert!((heights[0] - heights[1]).abs() < 0.5, "{heights:?}");
}

// RC-CHECKBOX-MATRIX-1.3, RC-CHECKBOX-MATRIX-2.3: with too little room for the names the rows stack,
// and the checkboxes keep their names.
#[test]
fn a_narrow_matrix_stacks_its_rows() {
    let harness = matrix(240.0);
    let row = harness.rect_of(Role::Label, "Send a mail");
    let check = harness.rect_of(Role::CheckBox, "Work · Send a mail");
    assert!(check.top() >= row.bottom());
    assert!(
        !harness.shows(Role::Label, "Work"),
        "no line of column names"
    );
    assert!(harness.shows(Role::CheckBox, "Home · Show a message on every device"));
}

// RC-CHECKBOX-MATRIX-2.1, RC-CHECKBOX-MATRIX-2.2, RC-CHECKBOX-MATRIX-2.3: a press and Space flip the
// value of their cell and report it once; Tab goes through a row, and a missing value has no box.
#[test]
fn a_cell_flips_its_own_value() {
    for width in [360.0, 240.0] {
        let mut harness = matrix(width);
        harness.click(Role::CheckBox, "Home · Send a mail").run();
        assert_eq!(harness.state().mail, [false, true]);
        assert_eq!(harness.state().push, [false, false]);
        assert_eq!(
            harness.toggled(Role::CheckBox, "Home · Send a mail"),
            Some(Toggled::True)
        );
        harness.focus(Role::CheckBox, "Work · Send a mail").run();
        harness.press(Key::Tab).run();
        harness.press(Key::Tab).run();
        let third = "Work · Show a message on every device";
        assert_eq!(focused_label(&harness).as_deref(), Some(third));
        harness.press(Key::Space).run();
        assert_eq!(harness.state().push, [true, false]);
        assert_eq!((harness.state().changes, harness.state().rows), (2, 2));
        assert!(harness.shows(Role::CheckBox, "Work · Call"));
        assert!(!harness.shows(Role::CheckBox, "Home · Call"));
    }
}
