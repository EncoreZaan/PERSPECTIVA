//! Draws the lines of a drawing. They are kept by the graphics card, which works out by itself where
//! each falls on the screen, its width and its dashes: looking elsewhere sends it nothing but the view.

use bytemuck::{Pod, Zeroable};
use std::ops::Range;

/// A line of the drawing. Its ends are in the drawing's units, from a point near what is looked at.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Line {
    pub ends: [f32; 4],
    /// How much of the line comes before its first end, for the dashes to stay where they are.
    pub before: f32,
    /// Screen points.
    pub width: f32,
    /// Lengths of a dash and of the gap after it, screen points. No gap for a full line.
    pub dash: [f32; 2],
    /// Red, green, blue and opacity as shown on screen, the first three already multiplied by it.
    pub color: [u8; 4],
}

/// How the lines are looked at.
#[derive(Clone, Copy, Debug)]
pub struct View {
    /// Where the point the ends are given from falls, in pixels from the top left of the window.
    pub origin: [f32; 2],
    /// Pixels for a unit of the drawing.
    pub scale: f32,
    /// Pixels for a screen point.
    pub density: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    origin: [f32; 2],
    window: [f32; 2],
    scale: f32,
    density: f32,
    linear: f32,
    padding: f32,
}

/// Four corners for a line, half a pixel larger than it for its edges to be smooth. A line thinner
/// than a pixel is drawn a pixel wide and paler, as it would be seen, and an upright or level one is put
/// on whole pixels, to be sharp.
const SHADER: &str = "
struct Uniforms { origin: vec2<f32>, window: vec2<f32>, scale: f32, density: f32, linear: f32, padding: f32 }
@group(0) @binding(0) var<uniform> u: Uniforms;
struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) along: f32,
    @location(1) across: f32,
    @location(2) @interpolate(flat) length: f32,
    @location(3) @interpolate(flat) half: f32,
    @location(4) @interpolate(flat) dash: vec3<f32>,
    @location(5) @interpolate(flat) color: vec4<f32>,
}
@vertex fn vertex(
    @builtin(vertex_index) corner: u32,
    @location(0) ends: vec4<f32>,
    @location(1) before: f32,
    @location(2) width: f32,
    @location(3) dash: vec2<f32>,
    @location(4) color: vec4<f32>,
) -> Varying {
    let turn = vec2<f32>(u.scale, -u.scale);
    var a = u.origin + ends.xy * turn;
    let d = (ends.zw - ends.xy) * turn;
    let length = length(d);
    var forth = vec2<f32>(1.0, 0.0);
    if length > 0.0 { forth = d / length; }
    let aside = vec2<f32>(-forth.y, forth.x);
    let wide = width * u.density;
    let half = 0.5 * max(wide, 1.0);
    let to_middle = 0.5 * (round(2.0 * half) % 2.0);
    let sharp = floor(a - to_middle + 0.5) + to_middle;
    if abs(d.x) < 0.01 { a.x = sharp.x; } else if abs(d.y) < 0.01 { a.y = sharp.y; }
    let along = select(-1.0, length + 1.0, (corner & 1u) == 1u);
    let across = select(-half - 1.0, half + 1.0, corner > 1u);
    let p = a + forth * along + aside * across;
    let period = (dash.x + dash.y) * u.density;
    var start = 0.0;
    if dash.y > 0.0 { start = fract(before * u.scale / period) * period; }
    var paint = color;
    if u.linear > 0.5 && color.a > 0.0 {
        let c = color.rgb / color.a;
        let low = c / 12.92;
        let high = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
        paint = vec4<f32>(select(high, low, c < vec3<f32>(0.04045)) * color.a, color.a);
    }
    var out: Varying;
    out.position = vec4<f32>(2.0 * p.x / u.window.x - 1.0, 1.0 - 2.0 * p.y / u.window.y, 0.0, 1.0);
    out.along = along;
    out.across = across;
    out.length = length;
    out.half = half;
    out.dash = vec3<f32>(dash.x * u.density, period * step(0.0001, dash.y), start);
    out.color = paint * min(wide, 1.0);
    return out;
}
@fragment fn fragment(v: Varying) -> @location(0) vec4<f32> {
    var ink = clamp(v.half + 0.5 - abs(v.across), 0.0, 1.0);
    ink *= clamp(v.along + 0.5, 0.0, 1.0) * clamp(v.length - v.along + 0.5, 0.0, 1.0);
    if v.dash.y > 0.0 {
        let t = (v.along + v.dash.z) / v.dash.y;
        let from_start = (t - floor(t)) * v.dash.y;
        let from_middle = abs(from_start - 0.5 * v.dash.x);
        let nearest = min(from_middle, v.dash.y - from_middle);
        ink *= clamp(0.5 * v.dash.x - nearest + 0.5, 0.0, 1.0);
    }
    return v.color * ink;
}
";

pub struct Lines {
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bindings: wgpu::BindGroup,
    linear: bool,
    buffer: Option<wgpu::Buffer>,
    count: u32,
}

impl Lines {
    /// For a window of this format, drawn into without depth or samples.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("lines"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lines"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lines view"),
            size: size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lines"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("lines"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32, 2 => Float32, 3 => Float32x2, 4 => Unorm8x4
        ];
        let over = |src_factor, dst_factor| wgpu::BlendComponent {
            src_factor,
            dst_factor,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lines"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Line>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attributes,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    // As the rest of the window is.
                    blend: Some(wgpu::BlendState {
                        color: over(wgpu::BlendFactor::One, wgpu::BlendFactor::OneMinusSrcAlpha),
                        alpha: over(wgpu::BlendFactor::OneMinusDstAlpha, wgpu::BlendFactor::One),
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            pipeline,
            uniforms,
            bindings,
            linear: format.is_srgb(),
            buffer: None,
            count: 0,
        }
    }

    /// Replaces the lines. False when they are more than the graphics card takes: there are none then.
    pub fn set(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, lines: &[Line]) -> bool {
        let bytes: &[u8] = bytemuck::cast_slice(lines);
        let size = bytes.len() as u64;
        self.count = 0;
        if size > device.limits().max_buffer_size {
            self.buffer = None;
            return false;
        }
        if size == 0 {
            return true;
        }
        // Lines that grow under one's eyes are a few more every time.
        let held = self.buffer.take();
        let fits = |b: &wgpu::Buffer| (size..=size.saturating_mul(4).max(1 << 20)).contains(&b.size());
        let buffer = held.filter(fits).unwrap_or_else(|| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("lines"),
                size: (size + size / 4)
                    .next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT)
                    .min(device.limits().max_buffer_size),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        queue.write_buffer(&buffer, 0, bytes);
        self.buffer = Some(buffer);
        self.count = u32::try_from(lines.len()).unwrap_or(u32::MAX);
        true
    }

    /// Looks at the lines in a window of a size in pixels.
    pub fn look(&self, queue: &wgpu::Queue, view: &View, window: [u32; 2]) {
        let uniforms = Uniforms {
            origin: view.origin,
            window: window.map(|s| s.max(1) as f32),
            scale: view.scale,
            density: view.density,
            linear: if self.linear { 1.0 } else { 0.0 },
            padding: 0.0,
        };
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniforms));
    }

    /// Draws some of the lines, by their ranks, the last over the others. The pass covers the window.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, ranks: Range<u32>) {
        let (start, end) = (ranks.start, ranks.end.min(self.count));
        let Some(buffer) = self.buffer.as_ref().filter(|_| start < end) else {
            return;
        };
        let one = size_of::<Line>() as u64;
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bindings, &[]);
        // Browsers without WebGPU can only count from the first line of what they are given.
        pass.set_vertex_buffer(0, buffer.slice(u64::from(start) * one..u64::from(end) * one));
        pass.draw(0..4, 0..end - start);
    }
}
