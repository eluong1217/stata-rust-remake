use crate::scale::Axis;
use crate::spec::{GraphSpec, LayerKind};

pub const DEFAULT_WIDTH: u32 = 1243;
const ASPECT_HEIGHT: f64 = 4.0;
const ASPECT_WIDTH: f64 = 5.5;
const REFERENCE_WIDTH: f64 = 550.0;

pub type Rgb = [u8; 3];

const OUTER: Rgb = [234, 242, 243];
const PLOT: Rgb = [255, 255, 255];
const GRID: Rgb = [234, 242, 243];
const AXIS: Rgb = [0, 0, 0];
const SERIES: Rgb = [26, 71, 111];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Primitive {
    Rect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        fill: Rgb,
    },
    Line {
        from: (f64, f64),
        to: (f64, f64),
        color: Rgb,
        width: f64,
    },
    Polyline {
        points: Vec<(f64, f64)>,
        color: Rgb,
        width: f64,
    },
    Circle {
        center: (f64, f64),
        radius: f64,
        fill: Rgb,
    },
    Text {
        at: (f64, f64),
        text: String,
        size: f64,
        anchor: Anchor,
        rotate: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub width: u32,
    pub height: u32,
    pub x_axis: Axis,
    pub y_axis: Axis,
    pub primitives: Vec<Primitive>,
}

impl Scene {
    pub fn count(&self, matching: impl Fn(&Primitive) -> bool) -> usize {
        self.primitives.iter().filter(|p| matching(p)).count()
    }

    pub fn texts(&self) -> impl Iterator<Item = &str> {
        self.primitives.iter().filter_map(|p| match p {
            Primitive::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
    }
}

pub fn default_height(width: u32) -> u32 {
    ((f64::from(width) * ASPECT_HEIGHT / ASPECT_WIDTH).round() as u32).max(1)
}

struct Frame {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

impl Frame {
    fn map(&self, x_axis: &Axis, y_axis: &Axis, x: f64, y: f64) -> (f64, f64) {
        (
            self.left + x_axis.position(x) * self.width,
            self.top + (1.0 - y_axis.position(y)) * self.height,
        )
    }
}

pub fn build_scene(spec: &GraphSpec, width: u32, height: u32) -> Scene {
    let scale = f64::from(width) / REFERENCE_WIDTH;
    let x_axis = spec.x_axis();
    let y_axis = spec.y_axis();
    let top_margin = if spec.title.is_some() { 50.0 } else { 20.0 } * scale;
    let frame = Frame {
        left: 75.0 * scale,
        top: top_margin,
        width: (f64::from(width) - 95.0 * scale).max(1.0),
        height: (f64::from(height) - top_margin - 65.0 * scale).max(1.0),
    };
    let mut primitives = vec![
        Primitive::Rect {
            x: 0.0,
            y: 0.0,
            width: f64::from(width),
            height: f64::from(height),
            fill: OUTER,
        },
        Primitive::Rect {
            x: frame.left,
            y: frame.top,
            width: frame.width,
            height: frame.height,
            fill: PLOT,
        },
    ];
    axis_primitives(&mut primitives, &frame, &x_axis, &y_axis, scale);
    for layer in &spec.layers {
        for run in &layer.runs {
            let mapped: Vec<(f64, f64)> = run
                .iter()
                .map(|p| frame.map(&x_axis, &y_axis, p.x, p.y))
                .collect();
            match layer.kind {
                LayerKind::Scatter => {
                    for center in mapped {
                        primitives.push(Primitive::Circle {
                            center,
                            radius: 3.5 * scale,
                            fill: SERIES,
                        });
                    }
                }
                LayerKind::Line if mapped.len() > 1 => primitives.push(Primitive::Polyline {
                    points: mapped,
                    color: SERIES,
                    width: 1.5 * scale,
                }),
                LayerKind::Line => {}
            }
        }
    }
    titles(&mut primitives, spec, &frame, width, height, scale);
    Scene {
        width,
        height,
        x_axis,
        y_axis,
        primitives,
    }
}

fn axis_primitives(
    primitives: &mut Vec<Primitive>,
    frame: &Frame,
    x_axis: &Axis,
    y_axis: &Axis,
    scale: f64,
) {
    let bottom = frame.top + frame.height;
    for &tick in &y_axis.ticks {
        let (_, y) = frame.map(x_axis, y_axis, x_axis.min, tick);
        primitives.push(Primitive::Line {
            from: (frame.left, y),
            to: (frame.left + frame.width, y),
            color: GRID,
            width: scale,
        });
        primitives.push(Primitive::Text {
            at: (frame.left - 8.0 * scale, y + 4.0 * scale),
            text: y_axis.tick_label(tick),
            size: 11.0 * scale,
            anchor: Anchor::End,
            rotate: false,
        });
    }
    for &tick in &x_axis.ticks {
        let (x, _) = frame.map(x_axis, y_axis, tick, y_axis.min);
        primitives.push(Primitive::Line {
            from: (x, bottom),
            to: (x, bottom + 5.0 * scale),
            color: AXIS,
            width: scale,
        });
        primitives.push(Primitive::Text {
            at: (x, bottom + 19.0 * scale),
            text: x_axis.tick_label(tick),
            size: 11.0 * scale,
            anchor: Anchor::Middle,
            rotate: false,
        });
    }
    primitives.push(Primitive::Line {
        from: (frame.left, frame.top),
        to: (frame.left, bottom),
        color: AXIS,
        width: scale,
    });
    primitives.push(Primitive::Line {
        from: (frame.left, bottom),
        to: (frame.left + frame.width, bottom),
        color: AXIS,
        width: scale,
    });
}

fn titles(
    primitives: &mut Vec<Primitive>,
    spec: &GraphSpec,
    frame: &Frame,
    width: u32,
    height: u32,
    scale: f64,
) {
    let center_x = frame.left + frame.width / 2.0;
    if let Some(title) = &spec.title {
        primitives.push(Primitive::Text {
            at: (f64::from(width) / 2.0, 28.0 * scale),
            text: title.clone(),
            size: 15.0 * scale,
            anchor: Anchor::Middle,
            rotate: false,
        });
    }
    if !spec.x_title.is_empty() {
        primitives.push(Primitive::Text {
            at: (center_x, f64::from(height) - 12.0 * scale),
            text: spec.x_title.clone(),
            size: 12.0 * scale,
            anchor: Anchor::Middle,
            rotate: false,
        });
    }
    if !spec.y_title.is_empty() {
        primitives.push(Primitive::Text {
            at: (16.0 * scale, frame.top + frame.height / 2.0),
            text: spec.y_title.clone(),
            size: 12.0 * scale,
            anchor: Anchor::Middle,
            rotate: true,
        });
    }
}
