//! GPU renderer for the Solution Space panel (wgpu via egui_wgpu callbacks).
//!
//! Points are instanced gaussian sprites with additive blending, which gives
//! the glow ("bloom") without a post-processing pass; edges are a line list.
//! Every sprite's position, colour and opacity comes from the explorer data.

use crate::explorer::Explorer;
use crate::theme;
use bytemuck::{Pod, Zeroable};
use eframe::egui::{self, Color32};
use eframe::egui_wgpu::{self, wgpu};
use std::sync::Arc;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Sprite {
    pub pos: [f32; 3],
    /// radius in points
    pub size: f32,
    /// straight (non-premultiplied) rgba in 0..1
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct LineVertex {
    pub pos: [f32; 3],
    pub _pad: f32,
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    view_proj: [[f32; 4]; 4],
    /// viewport width px, height px, pixels per point, unused
    viewport: [f32; 4],
}

const SHADER: &str = r#"
struct U { view_proj: mat4x4<f32>, viewport: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;

struct PointOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_point(@builtin(vertex_index) vi: u32,
            @location(0) pos: vec3<f32>,
            @location(1) size: f32,
            @location(2) color: vec4<f32>) -> PointOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
    let c = corners[vi];
    var clip = u.view_proj * vec4<f32>(pos, 1.0);
    let px = size * u.viewport.z;
    clip.x = clip.x + c.x * px / u.viewport.x * 2.0 * clip.w;
    clip.y = clip.y + c.y * px / u.viewport.y * 2.0 * clip.w;
    var out: PointOut;
    out.clip = clip;
    out.uv = c;
    out.color = color;
    return out;
}

@fragment
fn fs_point(i: PointOut) -> @location(0) vec4<f32> {
    let r2 = dot(i.uv, i.uv);
    if (r2 > 1.0) { discard; }
    let core = 1.0 - smoothstep(0.02, 0.12, r2);
    let glow = exp(-r2 * 5.0);
    let a = i.color.a * (0.45 * glow + 0.95 * core);
    return vec4<f32>(i.color.rgb * a, 0.0);
}

struct LineOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_line(@location(0) pos: vec3<f32>, @location(1) color: vec4<f32>) -> LineOut {
    var out: LineOut;
    out.clip = u.view_proj * vec4<f32>(pos, 1.0);
    out.color = color;
    return out;
}

@fragment
fn fs_line(i: LineOut) -> @location(0) vec4<f32> {
    return vec4<f32>(i.color.rgb * i.color.a, 0.0);
}
"#;

struct Gpu {
    point_pipe: wgpu::RenderPipeline,
    line_pipe: wgpu::RenderPipeline,
    ubuf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    sprite_buf: wgpu::Buffer,
    sprite_cap: u64,
    line_buf: wgpu::Buffer,
    line_cap: u64,
    n_sprites: u32,
    n_lines: u32,
}

fn vbuf(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Create the pipelines once and store them in egui_wgpu's callback resources.
pub fn init(rs: &egui_wgpu::RenderState) {
    let device = &rs.device;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("tlab-scene"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("tlab-scene-bgl"),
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
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("tlab-scene-layout"),
        bind_group_layouts: &[Some(&bgl)],
        immediate_size: 0,
    });
    let additive = wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
    };
    let target = [Some(wgpu::ColorTargetState {
        format: rs.target_format,
        blend: Some(additive),
        write_mask: wgpu::ColorWrites::ALL,
    })];
    let sprite_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32, 2 => Float32x4];
    let line_attrs = [
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 16, shader_location: 1 },
    ];
    let make = |label: &str, vs: &str, fs: &str, step: wgpu::VertexStepMode, attrs: &[wgpu::VertexAttribute], stride: u64, topo: wgpu::PrimitiveTopology| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some(vs),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: stride, step_mode: step, attributes: attrs })],
            },
            primitive: wgpu::PrimitiveState { topology: topo, ..Default::default() },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(fs),
                compilation_options: Default::default(),
                targets: &target,
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let point_pipe = make(
        "tlab-points",
        "vs_point",
        "fs_point",
        wgpu::VertexStepMode::Instance,
        &sprite_attrs,
        std::mem::size_of::<Sprite>() as u64,
        wgpu::PrimitiveTopology::TriangleList,
    );
    let line_pipe = make(
        "tlab-lines",
        "vs_line",
        "fs_line",
        wgpu::VertexStepMode::Vertex,
        &line_attrs,
        std::mem::size_of::<LineVertex>() as u64,
        wgpu::PrimitiveTopology::LineList,
    );
    let ubuf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("tlab-uniforms"),
        size: std::mem::size_of::<Uniforms>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("tlab-scene-bg"),
        layout: &bgl,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }],
    });
    let sprite_cap = 1 << 16;
    let line_cap = 1 << 16;
    let gpu = Gpu {
        point_pipe,
        line_pipe,
        ubuf,
        bind_group,
        sprite_buf: vbuf(device, "tlab-sprites", sprite_cap * std::mem::size_of::<Sprite>() as u64),
        sprite_cap,
        line_buf: vbuf(device, "tlab-lines", line_cap * std::mem::size_of::<LineVertex>() as u64),
        line_cap,
        n_sprites: 0,
        n_lines: 0,
    };
    rs.renderer.write().callback_resources.insert(gpu);
}

struct SceneCallback {
    uniforms: Uniforms,
    sprites: Arc<Vec<Sprite>>,
    lines: Arc<Vec<LineVertex>>,
}

impl egui_wgpu::CallbackTrait for SceneCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _sd: &egui_wgpu::ScreenDescriptor,
        _enc: &mut wgpu::CommandEncoder,
        res: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(gpu) = res.get_mut::<Gpu>() else { return Vec::new() };
        queue.write_buffer(&gpu.ubuf, 0, bytemuck::bytes_of(&self.uniforms));
        let ns = self.sprites.len() as u64;
        if ns > gpu.sprite_cap {
            gpu.sprite_cap = ns.next_power_of_two();
            gpu.sprite_buf = vbuf(device, "tlab-sprites", gpu.sprite_cap * std::mem::size_of::<Sprite>() as u64);
        }
        let nl = self.lines.len() as u64;
        if nl > gpu.line_cap {
            gpu.line_cap = nl.next_power_of_two();
            gpu.line_buf = vbuf(device, "tlab-lines", gpu.line_cap * std::mem::size_of::<LineVertex>() as u64);
        }
        if ns > 0 {
            queue.write_buffer(&gpu.sprite_buf, 0, bytemuck::cast_slice(&self.sprites));
        }
        if nl > 0 {
            queue.write_buffer(&gpu.line_buf, 0, bytemuck::cast_slice(&self.lines));
        }
        gpu.n_sprites = ns as u32;
        gpu.n_lines = nl as u32;
        Vec::new()
    }

    fn paint(&self, _info: egui::PaintCallbackInfo, rp: &mut wgpu::RenderPass<'static>, res: &egui_wgpu::CallbackResources) {
        let Some(gpu) = res.get::<Gpu>() else { return };
        rp.set_bind_group(0, &gpu.bind_group, &[]);
        if gpu.n_lines > 0 {
            rp.set_pipeline(&gpu.line_pipe);
            rp.set_vertex_buffer(0, gpu.line_buf.slice(..));
            rp.draw(0..gpu.n_lines, 0..1);
        }
        if gpu.n_sprites > 0 {
            rp.set_pipeline(&gpu.point_pipe);
            rp.set_vertex_buffer(0, gpu.sprite_buf.slice(..));
            rp.draw(0..6, 0..gpu.n_sprites);
        }
    }
}

// ---------------------------------------------------------------- camera ---

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Camera {
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera { yaw: 0.6, pitch: 0.35, dist: 3.2 }
    }
}

type Mat4 = [[f32; 4]; 4]; // column-major: m[col][row]

fn mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut r = [[0f32; 4]; 4];
    for c in 0..4 {
        for row in 0..4 {
            r[c][row] = (0..4).map(|k| a[k][row] * b[c][k]).sum();
        }
    }
    r
}

impl Camera {
    pub fn eye(&self) -> [f32; 3] {
        [
            self.dist * self.pitch.cos() * self.yaw.sin(),
            self.dist * self.pitch.sin(),
            self.dist * self.pitch.cos() * self.yaw.cos(),
        ]
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let e = self.eye();
        let len = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let norm = |v: [f32; 3]| {
            let l = len(v);
            [v[0] / l, v[1] / l, v[2] / l]
        };
        let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let f = norm([-e[0], -e[1], -e[2]]);
        let s = norm(cross(f, [0.0, 1.0, 0.0]));
        let u = cross(s, f);
        let view: Mat4 = [
            [s[0], u[0], -f[0], 0.0],
            [s[1], u[1], -f[1], 0.0],
            [s[2], u[2], -f[2], 0.0],
            [-dot(s, e), -dot(u, e), dot(f, e), 1.0],
        ];
        let fovy = 45f32.to_radians();
        let t = 1.0 / (fovy / 2.0).tan();
        let (near, far) = (0.05f32, 50.0f32);
        // right-handed, depth 0..1 (wgpu)
        let proj: Mat4 = [
            [t / aspect, 0.0, 0.0, 0.0],
            [0.0, t, 0.0, 0.0],
            [0.0, 0.0, far / (near - far), -1.0],
            [0.0, 0.0, near * far / (near - far), 0.0],
        ];
        mul(&proj, &view)
    }

    pub fn handle(&mut self, resp: &egui::Response, ui: &egui::Ui) {
        if resp.dragged() {
            let d = resp.drag_delta();
            self.yaw -= d.x * 0.008;
            self.pitch = (self.pitch + d.y * 0.008).clamp(-1.5, 1.5);
        }
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.dist = (self.dist * (1.0 - scroll * 0.002)).clamp(0.8, 12.0);
            }
        }
    }
}

// ----------------------------------------------------------------- scene ---

fn rgba(c: Color32, a: f32) -> [f32; 4] {
    [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0, a]
}

fn lerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t]
}

pub struct SceneOpts {
    pub show_edges: bool,
    pub highlight_bar: Option<usize>,
}

/// Build sprites and lines for the explorer at continuous prefix `mc`.
pub fn build_scene(ex: &Explorer, mc: f64, opts: &SceneOpts) -> (Vec<Sprite>, Vec<LineVertex>) {
    let m = mc.floor() as usize;
    let nv = ex.verts.len();
    let alive = ex.size_at(m);
    let base_size = if alive > 8000 {
        3.2
    } else if alive > 2000 {
        4.5
    } else {
        6.0
    };
    let danger = rgba(theme::DANGER, 1.0);
    let mut sprites = Vec::with_capacity(nv + 256);
    for v in 0..nv {
        let life = ex.life(ex.last_v[v], mc);
        if life <= 0.0 {
            continue;
        }
        let rank = ex.comp_rank[v];
        let c = if rank == u32::MAX { theme::DIM } else { theme::cluster_color(rank as usize) };
        let col = lerp(rgba(c, 0.85), danger, 1.0 - life);
        sprites.push(Sprite { pos: ex.pos[v], size: base_size * (0.6 + 0.4 * life), color: [col[0], col[1], col[2], col[3] * life] });
    }
    let mut lines = Vec::new();
    if opts.show_edges {
        for (e, &[a, b]) in ex.edges.iter().enumerate() {
            let life = ex.life(ex.last_e[e], mc);
            if life <= 0.0 {
                continue;
            }
            let rank = ex.comp_rank[a as usize];
            let c = if rank == u32::MAX { theme::DIM } else { theme::cluster_color(rank as usize) };
            let col = rgba(c, 0.16 * life);
            lines.push(LineVertex { pos: ex.pos[a as usize], _pad: 0.0, color: col });
            lines.push(LineVertex { pos: ex.pos[b as usize], _pad: 0.0, color: col });
        }
    }
    // live β₁ representatives in amber; a selected bar's cycle brighter
    let amber = rgba(theme::AMBER, 1.0);
    let glow_edge =|a: u32, b: u32, strength: f32, sprites: &mut Vec<Sprite>, lines: &mut Vec<LineVertex>| {
        let (pa, pb) = (ex.pos[a as usize], ex.pos[b as usize]);
        let col = [amber[0], amber[1], amber[2], strength];
        lines.push(LineVertex { pos: pa, _pad: 0.0, color: col });
        lines.push(LineVertex { pos: pb, _pad: 0.0, color: col });
        for t in [0.25f32, 0.5, 0.75] {
            let p = [pa[0] + (pb[0] - pa[0]) * t, pa[1] + (pb[1] - pa[1]) * t, pa[2] + (pb[2] - pa[2]) * t];
            sprites.push(Sprite { pos: p, size: base_size * 1.6, color: [col[0], col[1], col[2], strength * 0.45] });
        }
    };
    for pair in ex.cycle_edges.chunks_exact(2) {
        glow_edge(pair[0], pair[1], 0.7, &mut sprites, &mut lines);
    }
    if let Some(i) = opts.highlight_bar {
        if let Some(Some(rep)) = ex.reps.get(i) {
            let bar = &ex.barcode.bars[i];
            let alive = bar.birth_m <= m && bar.death_m.map_or(true, |d| m < d);
            for &[a, b] in rep {
                glow_edge(a, b, if alive { 1.0 } else { 0.35 }, &mut sprites, &mut lines);
            }
        }
    }
    (sprites, lines)
}

/// Paint the scene into `rect` through a wgpu callback.
pub fn paint(ui: &mut egui::Ui, rect: egui::Rect, cam: &Camera, sprites: Vec<Sprite>, lines: Vec<LineVertex>) {
    let ppp = ui.ctx().pixels_per_point();
    let uniforms = Uniforms {
        view_proj: cam.view_proj(rect.width() / rect.height().max(1.0)),
        viewport: [rect.width() * ppp, rect.height() * ppp, ppp, 0.0],
    };
    let cb = SceneCallback { uniforms, sprites: Arc::new(sprites), lines: Arc::new(lines) };
    ui.painter().add(egui_wgpu::Callback::new_paint_callback(rect, cb));
}
