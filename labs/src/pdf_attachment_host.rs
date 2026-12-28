//! The lab's stand-in for a host's file reader: the PDF viewer leaves 3D models and other files
//! to its caller, so the lab draws an STL mesh it can turn, a STEP file's header and a text file.

use egui::{Color32, Mesh, Pos2, Sense, Shape, Ui, pos2, vec2};
use rusty_components::PdfAttachmentFile;
use rusty_theme::Theme;

use crate::section::caption;

type Point = [f32; 3];
type Triangle = [Point; 3];

/// The triangles of an ASCII STL: each three `vertex` lines in turn.
fn read_stl(bytes: &[u8]) -> Vec<Triangle> {
    let text = String::from_utf8_lossy(bytes);
    let points: Vec<Point> = text
        .lines()
        .filter_map(|line| line.trim().strip_prefix("vertex"))
        .filter_map(|rest| {
            let mut numbers = rest.split_whitespace().map(str::parse::<f32>);
            match (numbers.next(), numbers.next(), numbers.next()) {
                (Some(Ok(x)), Some(Ok(y)), Some(Ok(z))) => Some([x, y, z]),
                _ => None,
            }
        })
        .collect();
    points.as_chunks::<3>().0.to_vec()
}

fn subtract(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn rotate([x, y, z]: Point, yaw: f32, pitch: f32) -> Point {
    let x1 = x * yaw.cos() - y * yaw.sin();
    let y1 = x * yaw.sin() + y * yaw.cos();
    [
        x1,
        y1 * pitch.cos() - z * pitch.sin(),
        y1 * pitch.sin() + z * pitch.cos(),
    ]
}

/// The middle of the points along `axis`.
fn middle(points: &[Point], axis: usize) -> f32 {
    let values = points.iter().filter_map(|point| point.get(axis).copied());
    let (low, high) = values.fold((f32::MAX, f32::MIN), |(low, high), value| {
        (low.min(value), high.max(value))
    });
    f32::midpoint(low, high)
}

/// An STL mesh, flat shaded with the far triangles first, turned by dragging.
fn mesh_view(ui: &mut Ui, file: &PdfAttachmentFile) {
    let theme = Theme::of(ui);
    let triangles = read_stl(&file.bytes);
    let id = ui.make_persistent_id(("lab-mesh", &file.attachment.name));
    let (mut yaw, mut pitch) = ui
        .data(|data| data.get_temp(id))
        .unwrap_or((-0.7_f32, 0.45_f32));
    let size = vec2(ui.available_width().min(480.0), 320.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::drag());
    if response.dragged() {
        let moved = response.drag_delta() / 100.0;
        yaw += moved.x;
        pitch += moved.y;
        ui.data_mut(|data| data.insert_temp(id, (yaw, pitch)));
    }
    let label = format!("{}, {} triangles", file.attachment.name, triangles.len());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &label));
    let all: Vec<Point> = triangles.iter().flatten().copied().collect();
    let centre = [middle(&all, 0), middle(&all, 1), middle(&all, 2)];
    let turned: Vec<Triangle> = triangles
        .iter()
        .map(|triangle| triangle.map(|point| rotate(subtract(point, centre), yaw, pitch)))
        .collect();
    let extent = turned
        .iter()
        .flatten()
        .map(|point| point[0].abs().max(point[2].abs()))
        .fold(0.0_f32, f32::max);
    let scale = rect.width().min(rect.height()) * 0.42 / extent.max(1.0);
    let mut ordered: Vec<&Triangle> = turned.iter().collect();
    // Far triangles first: the painter's order hides those behind.
    ordered.sort_by(|a, b| {
        let depth = |triangle: &Triangle| triangle.iter().map(|point| point[1]).sum::<f32>();
        depth(b).total_cmp(&depth(a))
    });
    let place = |point: &Point| -> Pos2 {
        pos2(
            rect.center().x + point[0] * scale,
            rect.center().y - point[2] * scale,
        )
    };
    let ink = theme.text();
    let paper = theme.canvas();
    let mut mesh = Mesh::default();
    for [a, b, c] in ordered {
        let normal = cross(subtract(*b, *a), subtract(*c, *a));
        let length = normal
            .iter()
            .map(|part| part * part)
            .sum::<f32>()
            .sqrt()
            .max(1e-6);
        // Lit from the viewer's upper left; faces turned away are not drawn.
        if normal[1] > 0.0 {
            continue;
        }
        let light = ((-normal[1] * 0.6 + normal[2] * 0.6 - normal[0] * 0.3) / length).max(0.25);
        let mix = (1.0 - light) * 0.6 + 0.15;
        let color = Color32::from_rgb(
            lerp(paper.r(), ink.r(), mix),
            lerp(paper.g(), ink.g(), mix),
            lerp(paper.b(), ink.b(), mix),
        );
        let base = u32::try_from(mesh.vertices.len()).unwrap_or(u32::MAX);
        for point in [a, b, c] {
            mesh.colored_vertex(place(point), color);
        }
        mesh.add_triangle(base, base + 1, base + 2);
    }
    ui.painter().with_clip_rect(rect).add(Shape::mesh(mesh));
    caption(
        ui,
        &format!(
            "Host model viewer (lab stand-in): {} triangles. Drag to turn.",
            triangles.len()
        ),
    );
}

fn lerp(from: u8, to: u8, amount: f32) -> u8 {
    (f32::from(from) + (f32::from(to) - f32::from(from)) * amount)
        .round()
        .clamp(0.0, 255.0) as u8
}

/// A STEP file's header, as a host's reader might summarise one before tessellating it.
fn step_summary(ui: &mut Ui, file: &PdfAttachmentFile) {
    let text = String::from_utf8_lossy(&file.bytes);
    let header: Vec<&str> = text
        .lines()
        .skip_while(|line| *line != "HEADER;")
        .take_while(|line| *line != "ENDSEC;")
        .collect();
    let entities = text.lines().filter(|line| line.starts_with('#')).count();
    ui.add(egui::Label::new(
        egui::RichText::new(header.join("\n")).monospace(),
    ));
    caption(
        ui,
        &format!(
            "Host STEP reader (lab stand-in): {entities} entities. A real host tessellates the model and shows it in its 3D view here."
        ),
    );
}

/// Draws the files the PDF viewer leaves to the host; `false` keeps the viewer's notice.
pub fn read_lab_attachment(ui: &mut Ui, file: &PdfAttachmentFile) -> bool {
    let extension = std::path::Path::new(&file.attachment.name)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    // `.lab-model-view { padding: 16px }`
    let frame = egui::Frame::new().inner_margin(egui::Margin::same(16));
    if file.attachment.media_type == "model/stl" {
        frame.show(ui, |ui| mesh_view(ui, file));
        true
    } else if file.attachment.media_type == "model/step" {
        frame.show(ui, |ui| step_summary(ui, file));
        true
    } else if extension.as_deref() == Some("txt") {
        frame.show(ui, |ui| {
            ui.add(egui::Label::new(
                egui::RichText::new(String::from_utf8_lossy(&file.bytes)).monospace(),
            ));
        });
        true
    } else {
        false
    }
}
