use std::fmt::Write;

use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

use crate::scene::{Anchor, Primitive, Rgb, Scene};

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("could not render a {0}x{1} image")]
    Size(u32, u32),
    #[error("png encoding failed: {0}")]
    Encode(String),
}

fn hex(color: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2])
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn anchor_name(anchor: Anchor) -> &'static str {
    match anchor {
        Anchor::Start => "start",
        Anchor::Middle => "middle",
        Anchor::End => "end",
    }
}

fn svg_element(primitive: &Primitive) -> String {
    match primitive {
        Primitive::Rect {
            x,
            y,
            width,
            height,
            fill,
        } => format!(
            "<rect x=\"{x:.2}\" y=\"{y:.2}\" width=\"{width:.2}\" height=\"{height:.2}\" fill=\"{}\"/>",
            hex(*fill)
        ),
        Primitive::Line {
            from,
            to,
            color,
            width,
        } => format!(
            "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"{}\" stroke-width=\"{width:.2}\"/>",
            from.0, from.1, to.0, to.1, hex(*color)
        ),
        Primitive::Polyline {
            points,
            color,
            width,
        } => {
            let mut list = String::new();
            for (x, y) in points {
                let _ = write!(list, "{x:.2},{y:.2} ");
            }
            format!(
                "<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{width:.2}\" stroke-linejoin=\"round\"/>",
                list.trim_end(),
                hex(*color)
            )
        }
        Primitive::Circle {
            center,
            radius,
            fill,
        } => format!(
            "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{radius:.2}\" fill=\"{}\"/>",
            center.0,
            center.1,
            hex(*fill)
        ),
        Primitive::Text {
            at,
            text,
            size,
            anchor,
            rotate,
        } => {
            let transform = if *rotate {
                format!(" transform=\"rotate(-90 {:.2} {:.2})\"", at.0, at.1)
            } else {
                String::new()
            };
            format!(
                "<text x=\"{:.2}\" y=\"{:.2}\" font-family=\"sans-serif\" font-size=\"{size:.2}\" text-anchor=\"{}\"{transform}>{}</text>",
                at.0,
                at.1,
                anchor_name(*anchor),
                escape(text)
            )
        }
    }
}

pub fn render_svg(scene: &Scene) -> String {
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n",
        w = scene.width,
        h = scene.height
    );
    for primitive in &scene.primitives {
        out.push_str(&svg_element(primitive));
        out.push('\n');
    }
    out.push_str("</svg>\n");
    out
}

fn paint(color: Rgb) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(color[0], color[1], color[2], 255));
    paint.anti_alias = true;
    paint
}

fn draw(pixmap: &mut Pixmap, primitive: &Primitive) {
    let identity = Transform::identity();
    match primitive {
        Primitive::Rect {
            x,
            y,
            width,
            height,
            fill,
        } => {
            if let Some(rect) = Rect::from_xywh(*x as f32, *y as f32, *width as f32, *height as f32)
            {
                pixmap.fill_rect(rect, &paint(*fill), identity, None);
            }
        }
        Primitive::Line {
            from,
            to,
            color,
            width,
        } => stroke(pixmap, &[*from, *to], *color, *width),
        Primitive::Polyline {
            points,
            color,
            width,
        } => stroke(pixmap, points, *color, *width),
        Primitive::Circle {
            center,
            radius,
            fill,
        } => {
            let mut builder = PathBuilder::new();
            builder.push_circle(center.0 as f32, center.1 as f32, *radius as f32);
            if let Some(path) = builder.finish() {
                pixmap.fill_path(&path, &paint(*fill), FillRule::Winding, identity, None);
            }
        }
        Primitive::Text { .. } => {}
    }
}

fn stroke(pixmap: &mut Pixmap, points: &[(f64, f64)], color: Rgb, width: f64) {
    let mut builder = PathBuilder::new();
    for (index, (x, y)) in points.iter().enumerate() {
        if index == 0 {
            builder.move_to(*x as f32, *y as f32);
        } else {
            builder.line_to(*x as f32, *y as f32);
        }
    }
    let Some(path) = builder.finish() else {
        return;
    };
    let line = Stroke {
        width: width as f32,
        ..Stroke::default()
    };
    pixmap.stroke_path(&path, &paint(color), &line, Transform::identity(), None);
}

pub fn render_png(scene: &Scene) -> Result<Vec<u8>, RenderError> {
    let mut pixmap = Pixmap::new(scene.width, scene.height)
        .ok_or(RenderError::Size(scene.width, scene.height))?;
    for primitive in &scene.primitives {
        draw(&mut pixmap, primitive);
    }
    pixmap
        .encode_png()
        .map_err(|error| RenderError::Encode(error.to_string()))
}
