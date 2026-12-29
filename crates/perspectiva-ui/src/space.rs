use eframe::egui_wgpu::RenderState;
use egui::{Color32, PointerButton, Rect, Sense, TextureId, Ui, Vec2};
use glam::DMat4;
use perspectiva_camera::Orbit;
use perspectiva_construction::observer_marks;
use perspectiva_geometry::{Plane3, Point2, Point3, Ray3, UprightBox, Vector3, triangle_normal};
use perspectiva_projection::Projector;
use perspectiva_renderer::{Vertex, Viewport};
use perspectiva_scene::{Category, Scene};

const BACKGROUND: [f64; 3] = [0.90, 0.92, 0.94];

/// The 3D view of the scene and its observer.
pub struct SpaceView {
    orbit: Orbit,
    gpu: Option<(Viewport, Option<TextureId>)>,
    /// What the graphics card holds: the document's revision and the selection.
    uploaded: Option<(u64, Option<String>)>,
    origin: Point3,
    /// The next click on the floor places the observer.
    pub placing: bool,
}

pub enum Click {
    Select(Option<String>),
    /// Coordinates on the floor.
    Place(Point3),
}

fn around(volume: &UprightBox) -> Orbit {
    Orbit {
        target: volume.center(),
        distance: volume.size.length() * 1.9,
        azimuth: volume.yaw - 1.95,
        elevation: 0.75,
    }
}

fn color(category: Category) -> [f32; 3] {
    match category {
        Category::Wall => [0.95, 0.94, 0.91],
        Category::Floor => [0.83, 0.76, 0.66],
        Category::Ceiling => [0.97, 0.97, 0.97],
        Category::Door => [0.76, 0.61, 0.46],
        Category::Window => [0.70, 0.83, 0.93],
        Category::Furniture | Category::Fixture => [0.64, 0.71, 0.78],
        Category::Unclassified => [0.82, 0.84, 0.86],
    }
}

impl SpaceView {
    pub fn new(render: Option<&RenderState>, volume: &UprightBox) -> Self {
        Self {
            orbit: around(volume),
            gpu: render.map(|r| (Viewport::new(&r.device), None)),
            uploaded: None,
            origin: Point3::ZERO,
            placing: false,
        }
    }

    pub fn frame(&mut self, volume: &UprightBox) {
        self.orbit = around(volume);
    }

    fn upload(
        &mut self,
        render: &RenderState,
        scene: &Scene,
        observer: Option<&Projector>,
        selected: Option<&str>,
    ) {
        // Single precision is only accurate near the origin.
        self.origin = scene.volume.center();
        let vertex = |p: Point3, normal: Vector3, color| Vertex {
            position: (p - self.origin).as_vec3().to_array(),
            normal: normal.as_vec3().to_array(),
            color,
        };
        let (mut faces, mut lines) = (Vec::new(), Vec::new());
        for (_, o) in scene.visible() {
            let chosen = selected == Some(o.id.as_str());
            let paint = if chosen {
                [1.0, 0.76, 0.35]
            } else {
                color(o.category)
            };
            for t in o.mesh.faces() {
                if let Some(n) = triangle_normal(t) {
                    faces.extend(t.map(|p| vertex(p, n, paint)));
                }
            }
            for e in o.mesh.edges().iter().filter(|e| e.is_crease()) {
                lines.extend([e.a, e.b].map(|p| vertex(p, Vector3::ZERO, [0.28, 0.30, 0.33])));
            }
        }
        if let Some(p) = observer {
            for ends in observer_marks(p, scene.volume.floor_z(), 0.8) {
                lines.extend(ends.map(|p| vertex(p, Vector3::ZERO, [0.85, 0.15, 0.12])));
            }
        }
        if let Some((viewport, _)) = &mut self.gpu {
            viewport.set_geometry(&render.device, &render.queue, &faces, &lines);
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        render: Option<&RenderState>,
        scene: &Scene,
        observer: Option<&Projector>,
        selected: Option<&str>,
        revision: u64,
    ) -> Option<Click> {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        if rect.width() < 20.0 || rect.height() < 20.0 {
            return None;
        }
        self.navigate(ui, rect, &response);
        let camera = self.orbit.camera(f64::from(rect.aspect_ratio()));
        let projector = Projector::new(&camera).ok()?;

        let key = (revision, selected.map(String::from));
        if let Some(render) = render {
            if self.uploaded.as_ref() != Some(&key) {
                self.upload(render, scene, observer, selected);
                self.uploaded = Some(key);
            }
            let far = self.orbit.distance * 4.0 + scene.volume.size.length() * 4.0;
            let matrix = projector.clip_matrix(far) * DMat4::from_translation(self.origin);
            if let Some((viewport, id)) = &mut self.gpu {
                let scale = ui.pixels_per_point();
                let size = [rect.width(), rect.height()].map(|s| (s * scale).round() as u32);
                let renewed =
                    viewport.render(&render.device, &render.queue, size, matrix.as_mat4(), BACKGROUND);
                if let Some(view) = viewport.output().filter(|_| renewed || id.is_none()) {
                    let filter = eframe::wgpu::FilterMode::Linear;
                    let mut renderer = render.renderer.write();
                    match id {
                        Some(id) => {
                            renderer.update_egui_texture_from_wgpu_texture(&render.device, view, filter, *id)
                        }
                        None => *id = Some(renderer.register_native_texture(&render.device, view, filter)),
                    }
                }
                if let Some(id) = *id {
                    let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    ui.painter().image(id, rect, uv, Color32::WHITE);
                }
            }
        } else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "La vue 3D demande WebGPU ou WebGL 2",
                egui::FontId::proportional(14.0),
                ui.visuals().text_color(),
            );
        }

        if self.placing {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        let p = response.interact_pointer_pos().filter(|_| response.clicked())?;
        let window = projector.window();
        let along = (p - rect.min) / rect.size();
        let picture = Point2::new(f64::from(along.x), 1.0 - f64::from(along.y)) * window.size() + window.min;
        let ray: Ray3 = projector.sight(picture);
        if self.placing {
            let floor = Plane3::through(scene.volume.origin, Vector3::Z)?;
            let t = floor.intersect(&ray)?;
            self.placing = false;
            return Some(Click::Place(ray.at(t)));
        }
        Some(Click::Select(scene.pick(&ray).map(|o| o.id.clone())))
    }

    fn navigate(&mut self, ui: &Ui, rect: Rect, response: &egui::Response) {
        let width = f64::from(rect.width());
        let pan = |o: &mut Orbit, d: Vec2| o.pan(-f64::from(d.x) / width, f64::from(d.y) / width);
        if let Some(t) = ui
            .input(|i| i.multi_touch())
            .filter(|t| rect.contains(t.center_pos))
        {
            self.orbit.zoom(f64::from(t.zoom_delta));
            pan(&mut self.orbit, t.translation_delta);
            return;
        }
        let d = response.drag_delta();
        let slide = ui.input(|i| i.modifiers.shift);
        if response.dragged_by(PointerButton::Secondary)
            || response.dragged_by(PointerButton::Middle)
            || (slide && response.dragged())
        {
            pan(&mut self.orbit, d);
        } else if response.dragged() {
            self.orbit.turn(-f64::from(d.x) * 0.008, f64::from(d.y) * 0.008);
        }
        if response.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            self.orbit
                .zoom(f64::from(pinch) * f64::from(scroll * 0.003).exp());
        }
    }
}
