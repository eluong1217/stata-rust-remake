use crate::scale::{nice_axis, Axis};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerKind {
    Scatter,
    Line,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub kind: LayerKind,
    pub label: String,
    pub runs: Vec<Vec<Point>>,
}

impl Layer {
    pub fn scatter(label: impl Into<String>, points: Vec<Point>) -> Layer {
        Layer {
            kind: LayerKind::Scatter,
            label: label.into(),
            runs: vec![points],
        }
    }

    pub fn line(label: impl Into<String>, runs: Vec<Vec<Point>>) -> Layer {
        Layer {
            kind: LayerKind::Line,
            label: label.into(),
            runs,
        }
    }

    pub fn points(&self) -> impl Iterator<Item = &Point> {
        self.runs.iter().flatten()
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct GraphSpec {
    pub title: Option<String>,
    pub x_title: String,
    pub y_title: String,
    pub layers: Vec<Layer>,
}

impl GraphSpec {
    pub fn x_axis(&self) -> Axis {
        nice_axis(self.layers.iter().flat_map(Layer::points).map(|p| p.x))
    }

    pub fn y_axis(&self) -> Axis {
        nice_axis(self.layers.iter().flat_map(Layer::points).map(|p| p.y))
    }
}
