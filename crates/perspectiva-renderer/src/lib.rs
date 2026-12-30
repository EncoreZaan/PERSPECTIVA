//! Draws the 3D viewport with wgpu into a texture, and the lines of the drawing into the window. It is
//! given triangles, lines and a matrix, and calculates nothing about the architecture.

mod lines;

use bytemuck::{Pod, Zeroable};
use glam::Mat4;
pub use lines::{Line, Lines, View};

/// A corner of a triangle or an end of a line. Positions are in metres near the origin.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    /// Zero for lines, which are not shaded.
    pub normal: [f32; 3],
    /// Red, green, blue, as shown on screen.
    pub color: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    matrix: [[f32; 4]; 4],
    light: [f32; 4],
}

/// Format of the texture drawn into. Colours are written as they show.
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;

const SHADER: &str = "
struct Uniforms { matrix: mat4x4<f32>, light: vec4<f32> }
@group(0) @binding(0) var<uniform> u: Uniforms;
struct Varying { @builtin(position) position: vec4<f32>, @location(0) color: vec3<f32> }
@vertex fn vertex(@location(0) p: vec3<f32>, @location(1) n: vec3<f32>, @location(2) c: vec3<f32>) -> Varying {
    var out: Varying;
    out.position = u.matrix * vec4<f32>(p, 1.0);
    let lit = select(1.0, 0.72 + 0.28 * dot(n, u.light.xyz), dot(n, n) > 0.0);
    out.color = c * lit;
    return out;
}
@fragment fn fragment(v: Varying) -> @location(0) vec4<f32> { return vec4<f32>(v.color, 1.0); }
";

struct Target {
    size: [u32; 2],
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    output: wgpu::TextureView,
}

struct Buffer {
    buffer: wgpu::Buffer,
    count: u32,
}

pub struct Viewport {
    faces: wgpu::RenderPipeline,
    lines: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bindings: wgpu::BindGroup,
    triangles: Option<Buffer>,
    segments: Option<Buffer>,
    target: Option<Target>,
}

fn upload(device: &wgpu::Device, queue: &wgpu::Queue, vertices: &[Vertex]) -> Option<Buffer> {
    if vertices.is_empty() {
        return None;
    }
    let bytes: &[u8] = bytemuck::cast_slice(vertices);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("viewport vertices"),
        size: bytes.len() as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&buffer, 0, bytes);
    Some(Buffer {
        buffer,
        count: vertices.len() as u32,
    })
}

impl Viewport {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("viewport"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("viewport"),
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
            label: Some("viewport uniforms"),
            size: size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("viewport"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("viewport"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline =
            |topology, cull_mode, bias| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("viewport"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vertex"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<Vertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3],
                    })],
                },
                primitive: wgpu::PrimitiveState { topology, cull_mode, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias,
                }),
                multisample: wgpu::MultisampleState { count: SAMPLES, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fragment"),
                    compilation_options: Default::default(),
                    targets: &[Some(FORMAT.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
            };
        // Faces are pushed back a little so that the edges lying on them show.
        let behind = wgpu::DepthBiasState {
            constant: 2,
            slope_scale: 1.5,
            clamp: 0.0,
        };
        Self {
            // Walls face the room: not drawing backs opens the room to a view from outside.
            faces: pipeline(
                wgpu::PrimitiveTopology::TriangleList,
                Some(wgpu::Face::Back),
                behind,
            ),
            lines: pipeline(
                wgpu::PrimitiveTopology::LineList,
                None,
                wgpu::DepthBiasState::default(),
            ),
            uniforms,
            bindings,
            triangles: None,
            segments: None,
            target: None,
        }
    }

    /// Replaces what is drawn: three vertices for a triangle, two for a line.
    pub fn set_geometry(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        triangles: &[Vertex],
        lines: &[Vertex],
    ) {
        self.triangles = upload(device, queue, triangles);
        self.segments = upload(device, queue, lines);
    }

    /// Draws at a size in pixels. Tells whether [`Viewport::output`] is a new texture.
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: [u32; 2],
        matrix: Mat4,
        background: [f64; 3],
    ) -> bool {
        let most = device.limits().max_texture_dimension_2d;
        let size = size.map(|s| s.clamp(1, most));
        let renewed = self.target.as_ref().is_none_or(|t| t.size != size);
        if renewed {
            self.target = Some(Target::new(device, size));
        }
        let Some(target) = &self.target else { return false };
        let light = glam::Vec3::new(-0.35, -0.55, 0.76)
            .normalize()
            .extend(0.0)
            .to_array();
        let uniforms = Uniforms {
            matrix: matrix.to_cols_array_2d(),
            light,
        };
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniforms));

        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let [r, g, b] = background;
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("viewport"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.color,
                    depth_slice: None,
                    resolve_target: Some(&target.output),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &target.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.bindings, &[]);
            for (pipeline, buffer) in [(&self.faces, &self.triangles), (&self.lines, &self.segments)] {
                if let Some(b) = buffer {
                    pass.set_pipeline(pipeline);
                    pass.set_vertex_buffer(0, b.buffer.slice(..));
                    pass.draw(0..b.count, 0..1);
                }
            }
        }
        queue.submit([encoder.finish()]);
        renewed
    }

    pub fn output(&self) -> Option<&wgpu::TextureView> {
        self.target.as_ref().map(|t| &t.output)
    }
}

impl Target {
    fn new(device: &wgpu::Device, size: [u32; 2]) -> Self {
        let texture = |format, samples, usage| {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("viewport"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
                view_formats: &[],
            });
            t.create_view(&Default::default())
        };
        Self {
            size,
            color: texture(FORMAT, SAMPLES, wgpu::TextureUsages::empty()),
            depth: texture(DEPTH, SAMPLES, wgpu::TextureUsages::empty()),
            output: texture(FORMAT, 1, wgpu::TextureUsages::TEXTURE_BINDING),
        }
    }
}
