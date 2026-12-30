//! The lines of the drawing, kept by the graphics card. Thousands of lines and tens of thousands of
//! dashes are sent once and not at every frame, which is what a large building needs to be looked at.

use crate::layers::ink;
use crate::paper::{HALO, LINE, Screen, Shown};
use eframe::egui_wgpu::{Callback, CallbackResources, CallbackTrait, RenderState, ScreenDescriptor};
use eframe::wgpu;
use egui::Shape;
use perspectiva_construction::{Layer, LineStyle, Touched};
use perspectiva_geometry::{Rect2, spread};
use perspectiva_renderer::{Line, Lines, View};
use std::ops::Range;

/// How far around the view lines are sent, in views: moving a little sends nothing.
const AROUND: f64 = 1.0;
/// How many times larger than the view what was sent can be, for its single precision to be enough.
const TOO_LARGE: f64 = 64.0;

/// Which drawing is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Which {
    /// How many times the drawing changed.
    Drawing(u64),
    /// A stage of the drawing of a revision, how much of it is drawn, and whether over the others.
    Stage {
        revision: u64,
        stage: usize,
        done: f64,
        keep: bool,
    },
}

/// Everything the look of the lines comes from.
#[derive(Clone, PartialEq)]
struct Look {
    which: Which,
    styles: Vec<(Layer, LineStyle)>,
    lit: (Option<Layer>, Option<Touched>),
}

struct Sent {
    look: Look,
    /// The part of the drawing it holds.
    region: Rect2,
    ranks: Vec<(Layer, Range<u32>)>,
}

/// What the graphics card holds.
#[derive(Default)]
pub struct Strokes {
    sent: Option<Sent>,
}

impl Strokes {
    /// The lines as shapes, a layer each, for what is written of a layer to come between them. None
    /// when the graphics card does not take them.
    pub fn of(
        &mut self,
        render: &RenderState,
        shown: &Shown<'_>,
        screen: &Screen,
        density: f32,
    ) -> Option<Vec<(Layer, Shape)>> {
        let visible = screen.visible();
        let d = shown.document;
        let look = Look {
            which: shown.which,
            styles: Layer::ALL
                .into_iter()
                .filter(|l| d.shows(*l))
                .map(|l| (l, d.style(l)))
                .collect(),
            lit: (shown.layer, shown.touched),
        };
        let size = visible.size();
        let holds = |s: &&Sent| {
            s.look == look
                && s.region.contains(visible.min)
                && s.region.contains(visible.max)
                && s.region.size().x < TOO_LARGE * size.x
        };
        if self.sent.as_ref().filter(holds).is_none() {
            let region = Rect2 {
                min: visible.min - size * AROUND,
                max: visible.max + size * AROUND,
            };
            let (lines, ranks) = lines_of(shown, &look.styles, &region);
            let mut renderer = render.renderer.write();
            let held = renderer.callback_resources.entry::<Lines>();
            let held = held.or_insert_with(|| Lines::new(&render.device, render.target_format));
            if !held.set(&render.device, &render.queue, &lines) {
                self.sent = None;
                return None;
            }
            self.sent = Some(Sent { look, region, ranks });
        }
        let sent = self.sent.as_ref()?;
        let origin = screen.at(sent.region.center());
        let view = View {
            origin: [origin.x * density, origin.y * density],
            scale: (screen.k * f64::from(density)) as f32,
            density,
        };
        // The view is the same for all: the first to be drawn sets it.
        let mut view = Some(view);
        let shape = |(layer, ranks): &(Layer, Range<u32>)| {
            let drawn = Drawn {
                view: view.take(),
                ranks: ranks.clone(),
            };
            let shape = Shape::Callback(Callback::new_paint_callback(screen.view, drawn));
            (*layer, shape)
        };
        Some(
            sent.ranks
                .iter()
                .filter(|(_, r)| !r.is_empty())
                .map(shape)
                .collect(),
        )
    }
}

fn lines_of(
    shown: &Shown<'_>,
    styles: &[(Layer, LineStyle)],
    region: &Rect2,
) -> (Vec<Line>, Vec<(Layer, Range<u32>)>) {
    let layers = spread(styles, |(layer, style)| layer_of(shown, *layer, style, region));
    let mut ranks = Vec::with_capacity(styles.len());
    let mut end = 0;
    for ((layer, _), lines) in styles.iter().zip(&layers) {
        let start = end;
        end += u32::try_from(lines.len()).unwrap_or(u32::MAX - end);
        ranks.push((*layer, start..end));
    }
    (layers.concat(), ranks)
}

/// The lines of a layer, over what is under those that are lit.
fn layer_of(shown: &Shown<'_>, layer: Layer, style: &LineStyle, region: &Rect2) -> Vec<Line> {
    let origin = region.center();
    let color = ink(style).to_array();
    let width = (style.width * LINE).max(0.5);
    let dash = style.dash.map_or([0.0; 2], |d| d.map(|mm| mm * LINE));
    let (mut lines, mut halos) = (Vec::new(), Vec::new());
    for l in shown.drawing.layer(layer) {
        // Cut in f64: vanishing points can be very far.
        let Some([a, b]) = region.clip_segment([l.a, l.b]) else {
            continue;
        };
        let [p, q] = [a - origin, b - origin];
        let line = Line {
            ends: [p.x, p.y, q.x, q.y].map(|c| c as f32),
            before: (a - l.a).length() as f32,
            width,
            dash,
            color,
        };
        if shown.lit(layer, l.object) {
            halos.push(halo(line));
        }
        lines.push(line);
    }
    if halos.is_empty() {
        return lines;
    }
    halos.append(&mut lines);
    halos
}

fn halo(line: Line) -> Line {
    Line {
        width: line.width + 5.0,
        dash: [0.0; 2],
        color: HALO.to_array(),
        ..line
    }
}

/// The lines of a layer, as the window asks for them.
struct Drawn {
    view: Option<View>,
    ranks: Range<u32>,
}

impl CallbackTrait for Drawn {
    fn prepare(
        &self,
        _: &wgpu::Device,
        queue: &wgpu::Queue,
        window: &ScreenDescriptor,
        _: &mut wgpu::CommandEncoder,
        held: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let (Some(view), Some(lines)) = (&self.view, held.get::<Lines>()) {
            lines.look(queue, view, window.size_in_pixels);
        }
        Vec::new()
    }

    fn paint(
        &self,
        info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        held: &CallbackResources,
    ) {
        let [w, h] = info.screen_size_px.map(|s| s as f32);
        pass.set_viewport(0.0, 0.0, w, h, 0.0, 1.0);
        if let Some(lines) = held.get::<Lines>() {
            lines.draw(pass, self.ranks.clone());
        }
    }
}
