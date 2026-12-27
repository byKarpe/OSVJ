//! Composición de capas en GPU (wgpu) con presentación directa en egui.
//!
//! La GPU recibe las capas ya preparadas por [`crate::engine::prepare_layers`]
//! (decodificadas, con efectos y máscaras aplicados) y mezcla hasta cuatro
//! capas por fotograma con transformación, opacidad y los 13 modos de mezcla.
//! El resultado se publica como textura nativa de egui, de modo que la
//! previsualización y las ventanas de salida muestran la composición sin
//! subirla a la CPU.
//!
//! # Reglas
//!
//! - El shader replica exactamente las cuentas de `render_graph` (alfa recto,
//!   mezcla canal a canal y muestreo bilineal con clamp).
//! - Se usan dos texturas "ping-pong" porque una textura no puede leerse y
//!   escribirse en el mismo paso de render.
//! - Si no hay GPU o falla la inicialización, la aplicación sigue con la ruta
//!   de CPU; este módulo nunca deja la UI sin imagen.

use crate::engine::PreparedLayer;
use eframe::egui;
use eframe::wgpu;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::mpsc;
use std::task::{Context, Poll, Wake, Waker};

/// Textura intermedia y su vista.
struct CanvasTexture {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

/// Textura de una capa y su tamaño actual.
struct LayerTexture {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
}

/// Formato de textura comprimida que usa la GPU.
fn texture_format(format: dxv::DxtFormat) -> wgpu::TextureFormat {
    match format {
        dxv::DxtFormat::Bc1 => wgpu::TextureFormat::Bc1RgbaUnorm,
        dxv::DxtFormat::Bc3 => wgpu::TextureFormat::Bc3RgbaUnorm,
    }
}

/// Composición en GPU sin dependencia de egui.
///
/// Es la parte reutilizable por pruebas sin ventana. La capa de arriba,
/// [`GpuCompositor`], se encarga de registrar la textura en egui.
pub struct GpuComposer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniforms: Vec<wgpu::Buffer>,
    layers: Vec<LayerTexture>,
    ping: [Option<CanvasTexture>; 2],
    display: Option<CanvasTexture>,
    size: (u32, u32),
    bc: bool,
}

/// Tamaño del bloque de uniformes: tres `vec4<f32>`.
const UNIFORM_SIZE: u64 = 48;

/// Shader de composición. Un triángulo a pantalla completa por capa.
const COMPOSE_SHADER: &str = r#"
struct Uniforms {
    // x, y, escala y rotación en radianes.
    transform: vec4<f32>,
    // opacidad, código de mezcla, escala UV (ancho y alto visibles).
    params: vec4<f32>,
    // 1 si es la primera capa (el fondo es negro opaco).
    flags: vec4<f32>,
};

@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var src_sampler: sampler;
@group(0) @binding(2) var dst_tex: texture_2d<f32>;
@group(0) @binding(3) var<uniform> u: Uniforms;

fn blend_channel(mode: u32, dst: f32, src: f32) -> f32 {
    switch mode {
        case 0u: { return src; }
        case 1u: { return dst + src; }
        case 2u: { return dst * src; }
        case 3u: { return dst + src - dst * src; }
        case 4u: { return min(dst, src); }
        case 5u: { return max(dst, src); }
        case 6u: {
            if (dst <= 0.5) {
                return 2.0 * dst * src;
            }
            return 1.0 - 2.0 * (1.0 - dst) * (1.0 - src);
        }
        case 7u: { return abs(dst - src); }
        case 8u: { return dst + src - 2.0 * dst * src; }
        case 9u: {
            if (src >= 1.0) {
                return 1.0;
            }
            return min(dst / (1.0 - src), 1.0);
        }
        case 10u: {
            if (src <= 0.0) {
                return 0.0;
            }
            return 1.0 - min((1.0 - dst) / src, 1.0);
        }
        case 11u: {
            if (src <= 0.5) {
                return 2.0 * src * dst;
            }
            return 1.0 - 2.0 * (1.0 - src) * (1.0 - dst);
        }
        default: {
            if (src <= 0.5) {
                return dst - (1.0 - 2.0 * src) * dst * (1.0 - dst);
            }
            var d: f32;
            if (dst <= 0.25) {
                d = ((16.0 * dst - 12.0) * dst + 4.0) * dst;
            } else {
                d = sqrt(dst);
            }
            return dst + (2.0 * src - 1.0) * (d - dst);
        }
    }
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    var points = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    return vec4<f32>(points[index], 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let canvas = vec2<f32>(textureDimensions(dst_tex, 0));
    let uv = position.xy / canvas;

    var dst = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    if (u.flags.x < 0.5) {
        dst = textureLoad(dst_tex, vec2<i32>(position.xy), 0);
    }

    let cu = uv.x * 2.0 - 1.0;
    let cv = uv.y * 2.0 - 1.0;
    let c = cos(u.transform.w);
    let s = sin(u.transform.w);
    let rx = cu * c + cv * s;
    let ry = -cu * s + cv * c;
    let scale = max(u.transform.z, 0.01);
    let sx = (rx - u.transform.x) / scale;
    let sy = (ry - u.transform.y) / scale;
    if (sx < -1.0 || sx > 1.0 || sy < -1.0 || sy > 1.0) {
        return dst;
    }

    let src_uv = vec2<f32>((sx + 1.0) * 0.5, (sy + 1.0) * 0.5);
    // Las texturas DXT se alinean a 16×4: se recorta el relleno para no
    // estirar el fotograma.
    let src = textureSample(src_tex, src_sampler, src_uv * u.params.zw);
    let alpha = clamp(src.a * u.params.x, 0.0, 1.0);
    if (alpha <= 0.0) {
        return dst;
    }

    // DXV3/DXT4 guarda color premultiplicado: se recupera el color recto para
    // mezclar con el destino sin oscurecer los bordes.
    var src_rgb = src.rgb;
    if (u.flags.y > 0.5 && src.a > 0.0) {
        src_rgb = clamp(src.rgb / src.a, vec3<f32>(0.0), vec3<f32>(1.0));
    }

    let mode = u32(u.params.y + 0.5);
    var blended = src_rgb;
    if (mode != 0u) {
        blended = vec3<f32>(
            blend_channel(mode, dst.r, src_rgb.r),
            blend_channel(mode, dst.g, src_rgb.g),
            blend_channel(mode, dst.b, src_rgb.b),
        );
    }
    let rgb = clamp(blended * alpha + dst.rgb * (1.0 - alpha), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(rgb, 1.0);
}
"#;

impl GpuComposer {
    /// Crea la composición en GPU. Devuelve `None` si wgpu rechaza el shader.
    ///
    /// El tamaño inicial se ajusta en la primera llamada a [`Self::compose`].
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Option<Self> {
        let bc = device
            .features()
            .contains(wgpu::Features::TEXTURE_COMPRESSION_BC);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("osvj-compose"),
            source: wgpu::ShaderSource::Wgsl(COMPOSE_SHADER.into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("osvj-compose-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(UNIFORM_SIZE),
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("osvj-compose-pipeline-layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("osvj-compose-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("osvj-compose-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        Some(Self {
            device,
            queue,
            pipeline,
            bind_group_layout,
            sampler,
            uniforms: Vec::new(),
            layers: Vec::new(),
            ping: [None, None],
            display: None,
            size: (0, 0),
            bc,
        })
    }

    /// Tamaño de la composición.
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Crea un compositor sin ventana para el autodiagnóstico.
    ///
    /// Devuelve también una descripción legible del adaptador elegido.
    #[must_use]
    pub fn headless() -> Option<(Self, String)> {
        let instance = wgpu::Instance::default();
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .ok()?;
        let info = adapter.get_info();
        let descriptor = wgpu::DeviceDescriptor {
            required_features: adapter.features() & wgpu::Features::TEXTURE_COMPRESSION_BC,
            ..Default::default()
        };
        let (device, queue) = block_on(adapter.request_device(&descriptor)).ok()?;
        let composer = Self::new(device, queue)?;
        Some((composer, format!("{} ({:?})", info.name, info.backend)))
    }

    /// Vista de la textura final, lista para registrar en egui.
    #[must_use]
    pub fn display_view(&self) -> Option<&wgpu::TextureView> {
        self.display.as_ref().map(|canvas| &canvas.view)
    }

    /// Compone las capas en la GPU y deja el resultado en la textura final.
    ///
    /// `blackout` fuerza un fotograma negro sin dibujar capas.
    pub fn compose(&mut self, layers: &[PreparedLayer<'_>], blackout: bool, size: (u32, u32)) {
        let size = (size.0.max(1), size.1.max(1));
        self.ensure_canvas(size);

        if blackout || layers.is_empty() {
            self.clear_display();
            return;
        }

        self.ensure_resources(layers);

        for (index, layer) in layers.iter().enumerate() {
            let bytes = uniform_bytes(layer, index == 0, self.bc);
            self.queue.write_buffer(&self.uniforms[index], 0, &bytes);
        }

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("osvj-compose-encoder"),
            });

        let count = layers.len();
        for index in 0..count {
            let last = index + 1 == count;
            let current = self.ping[index % 2].as_ref().map(|canvas| &canvas.view);
            let target = if last {
                self.display.as_ref().map(|canvas| &canvas.view)
            } else {
                self.ping[(index + 1) % 2]
                    .as_ref()
                    .map(|canvas| &canvas.view)
            };
            let (Some(current), Some(target)) = (current, target) else {
                return;
            };

            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("osvj-compose-bind"),
                layout: &self.bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&self.layers[index].view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(current),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: self.uniforms[index].as_entire_binding(),
                    },
                ],
            });

            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("osvj-compose-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }

        self.queue.submit([encoder.finish()]);
    }

    /// Copia la textura final a una `Frame` de CPU (solo pruebas y diagnóstico).
    ///
    /// Es una operación costosa: obliga a esperar a la GPU. La aplicación no la
    /// usa en el bucle de directo; forma parte del autodiagnóstico.
    pub fn readback(&self) -> Option<render_graph::Frame> {
        let (width, height) = self.size;
        if width == 0 || height == 0 {
            return None;
        }
        let canvas = self.display.as_ref()?;
        let unpadded = width * 4;
        let padded = unpadded.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("osvj-gpu-readback"),
            size: u64::from(padded) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("osvj-gpu-readback-encoder"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &canvas.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish()]);

        let (sender, receiver) = mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |result| {
            let _ = sender.send(result);
        });
        if self
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .is_err()
        {
            return None;
        }
        if receiver.recv().ok()?.is_err() {
            return None;
        }

        let view = buffer.get_mapped_range(..).ok()?;
        let mut data = Vec::with_capacity((width as usize) * (height as usize) * 4);
        for row in 0..height as usize {
            let start = row * padded as usize;
            data.extend_from_slice(&view[start..start + unpadded as usize]);
        }
        drop(view);
        buffer.unmap();
        render_graph::Frame::from_rgba(width, height, data)
    }

    fn ensure_canvas(&mut self, size: (u32, u32)) {
        if self.size == size
            && self.display.is_some()
            && self.ping[0].is_some()
            && self.ping[1].is_some()
        {
            return;
        }
        self.size = size;
        self.ping = [
            Some(self.create_canvas("osvj-compose-a")),
            Some(self.create_canvas("osvj-compose-b")),
        ];
        self.display = Some(self.create_canvas("osvj-compose-display"));
    }

    fn create_canvas(&self, label: &str) -> CanvasTexture {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: self.size.0,
                height: self.size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        CanvasTexture { texture, view }
    }

    fn ensure_resources(&mut self, layers: &[PreparedLayer<'_>]) {
        #[derive(Clone, Copy)]
        struct Plan {
            format: wgpu::TextureFormat,
            width: u32,
            height: u32,
            compressed: bool,
        }

        let plans: Vec<Plan> = layers
            .iter()
            .map(|layer| {
                if let Some(compressed) = layer.compressed
                    && self.bc
                {
                    Plan {
                        format: texture_format(compressed.format),
                        width: compressed.texture_width.max(1),
                        height: compressed.texture_height.max(1),
                        compressed: true,
                    }
                } else {
                    let (width, height) = layer.size();
                    Plan {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        width: width.max(1),
                        height: height.max(1),
                        compressed: false,
                    }
                }
            })
            .collect();

        let rebuild = self.layers.len() != plans.len()
            || self.layers.iter().zip(&plans).any(|(texture, plan)| {
                texture.width != plan.width
                    || texture.height != plan.height
                    || texture.format != plan.format
            });

        if rebuild {
            self.layers = plans
                .iter()
                .enumerate()
                .map(|(index, plan)| {
                    let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                        label: Some(&format!("osvj-capa-{index}")),
                        size: wgpu::Extent3d {
                            width: plan.width,
                            height: plan.height,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: plan.format,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                        view_formats: &[],
                    });
                    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                    LayerTexture {
                        texture,
                        view,
                        width: plan.width,
                        height: plan.height,
                        format: plan.format,
                    }
                })
                .collect();
        }

        if self.uniforms.len() != layers.len() {
            self.uniforms = (0..layers.len())
                .map(|index| {
                    self.device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some(&format!("osvj-uniformes-{index}")),
                        size: UNIFORM_SIZE,
                        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    })
                })
                .collect();
        }

        for (index, layer) in layers.iter().enumerate() {
            let plan = plans[index];
            let texture = &self.layers[index];
            if plan.compressed
                && let Some(compressed) = layer.compressed
            {
                let block = compressed.format.block_bytes() as u32;
                self.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &texture.texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &compressed.data,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some((plan.width / 4) * block),
                        rows_per_image: Some(plan.height / 4),
                    },
                    wgpu::Extent3d {
                        width: plan.width,
                        height: plan.height,
                        depth_or_array_layers: 1,
                    },
                );
                continue;
            }
            let owned;
            let data = if let Some(frame) = &layer.frame {
                &frame.data
            } else if let Some(compressed) = layer.compressed {
                owned = compressed.to_rgba();
                &owned
            } else {
                continue;
            };
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(plan.width * 4),
                    rows_per_image: Some(plan.height),
                },
                wgpu::Extent3d {
                    width: plan.width,
                    height: plan.height,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    fn clear_display(&mut self) {
        let Some(display) = self.display.as_ref() else {
            return;
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("osvj-compose-clear"),
            });
        {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("osvj-compose-clear-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &display.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        }
        self.queue.submit([encoder.finish()]);
    }
}

/// Uniformes de una capa. El shader espera tres `vec4<f32>` (48 bytes).
fn uniform_bytes(
    layer: &PreparedLayer<'_>,
    first: bool,
    bc_enabled: bool,
) -> [u8; UNIFORM_SIZE as usize] {
    let actual = layer.transform;
    let (width, height) = layer.size();
    let (tex_width, tex_height) = layer.texture_size();
    let uv_x = if tex_width == 0 {
        1.0
    } else {
        width as f32 / tex_width as f32
    };
    let uv_y = if tex_height == 0 {
        1.0
    } else {
        height as f32 / tex_height as f32
    };
    let values = [
        actual.x,
        actual.y,
        actual.scale,
        actual.rotation_deg.to_radians(),
        layer.opacity,
        blend_code(layer.blend) as f32,
        uv_x,
        uv_y,
        if first { 1.0 } else { 0.0 },
        if bc_enabled
            && layer
                .compressed
                .is_some_and(|c| c.format == dxv::DxtFormat::Bc3)
        {
            1.0
        } else {
            0.0
        },
        0.0,
        0.0,
    ];
    let mut bytes = [0_u8; UNIFORM_SIZE as usize];
    for (index, value) in values.iter().enumerate() {
        bytes[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }
    bytes
}

/// Código numérico de mezcla, compartido con el `switch` del shader.
fn blend_code(mode: project_model::BlendMode) -> u32 {
    use project_model::BlendMode;
    match mode {
        BlendMode::Normal => 0,
        BlendMode::Add => 1,
        BlendMode::Multiply => 2,
        BlendMode::Screen => 3,
        BlendMode::Darken => 4,
        BlendMode::Lighten => 5,
        BlendMode::Overlay => 6,
        BlendMode::Difference => 7,
        BlendMode::Exclusion => 8,
        BlendMode::ColorDodge => 9,
        BlendMode::ColorBurn => 10,
        BlendMode::HardLight => 11,
        BlendMode::SoftLight => 12,
    }
}

/// Compositor registrado en egui: mantiene la textura nativa y su `TextureId`.
pub struct GpuCompositor {
    composer: GpuComposer,
    renderer: Arc<egui::epaint::mutex::RwLock<eframe::egui_wgpu::Renderer>>,
    device: wgpu::Device,
    texture_id: egui::TextureId,
    registered_size: (u32, u32),
}

impl GpuCompositor {
    /// Inicializa la composición GPU a partir del estado de render de eframe.
    ///
    /// Devuelve `None` si no hay adaptador utilizable; en ese caso la
    /// aplicación conserva la ruta de CPU.
    pub fn new(render_state: &eframe::egui_wgpu::RenderState, size: (u32, u32)) -> Option<Self> {
        let device = render_state.device.clone();
        let queue = render_state.queue.clone();
        let mut composer = GpuComposer::new(device.clone(), queue)?;
        composer.compose(&[], false, size);
        let view = composer.display_view()?;
        let texture_id = render_state.renderer.write().register_native_texture(
            &render_state.device,
            view,
            wgpu::FilterMode::Linear,
        );
        let registered_size = composer.size();
        Some(Self {
            composer,
            renderer: render_state.renderer.clone(),
            device,
            texture_id,
            registered_size,
        })
    }

    /// Identificador egui de la textura de composición.
    #[must_use]
    pub fn texture_id(&self) -> egui::TextureId {
        self.texture_id
    }

    /// Compone y actualiza la textura visible.
    pub fn compose(&mut self, layers: &[PreparedLayer<'_>], blackout: bool, size: (u32, u32)) {
        self.composer.compose(layers, blackout, size);
        let current = self.composer.size();
        if current != self.registered_size {
            if let Some(view) = self.composer.display_view() {
                self.renderer.write().update_egui_texture_from_wgpu_texture(
                    &self.device,
                    view,
                    wgpu::FilterMode::Linear,
                    self.texture_id,
                );
                self.registered_size = current;
            }
        }
    }

    /// Copia la última composición a CPU (diagnóstico y pruebas).
    #[must_use]
    pub fn readback(&self) -> Option<render_graph::Frame> {
        self.composer.readback()
    }
}

/// Ejecutor mínimo para las llamadas asíncronas de wgpu sin ventana.
fn block_on<F: Future>(future: F) -> F::Output {
    struct ThreadWake {
        thread: std::thread::Thread,
    }
    impl Wake for ThreadWake {
        fn wake(self: Arc<Self>) {
            self.thread.unpark();
        }
        fn wake_by_ref(self: &Arc<Self>) {
            self.thread.unpark();
        }
    }

    let mut future = Pin::from(Box::new(future));
    let waker = Waker::from(Arc::new(ThreadWake {
        thread: std::thread::current(),
    }));
    let mut context = Context::from_waker(&waker);
    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(output) => return output,
            Poll::Pending => std::thread::park(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use project_model::BlendMode;
    use render_graph::{Frame, Transform};
    use std::borrow::Cow;

    fn solid(width: u32, height: u32, color: [u8; 4]) -> Frame {
        let mut frame = Frame::black(width, height);
        frame.fill(color);
        frame
    }

    fn layer(
        frame: Frame,
        transform: Transform,
        opacity: f32,
        blend: BlendMode,
    ) -> PreparedLayer<'static> {
        PreparedLayer {
            frame: Some(Cow::Owned(frame)),
            compressed: None,
            transform,
            opacity,
            blend,
        }
    }

    fn headless() -> Option<GpuComposer> {
        let instance = wgpu::Instance::default();
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .ok()?;
        let descriptor = wgpu::DeviceDescriptor {
            required_features: adapter.features() & wgpu::Features::TEXTURE_COMPRESSION_BC,
            ..Default::default()
        };
        let (device, queue) = block_on(adapter.request_device(&descriptor)).ok()?;
        GpuComposer::new(device, queue)
    }

    #[test]
    fn compressed_dxv_layers_match_cpu() {
        let Some(mut composer) = headless() else {
            eprintln!("sin adaptador wgpu; prueba GPU omitida");
            return;
        };
        if !composer.bc {
            eprintln!("sin TEXTURE_COMPRESSION_BC; prueba DXT omitida");
            return;
        }
        let size = (64u32, 48u32);

        for (label, dxt5, color) in [
            ("BC1", false, [90u8, 160, 40, 255]),
            ("BC3", true, [200u8, 80, 30, 128]),
        ] {
            let mut rgba = vec![0u8; (size.0 * size.1 * 4) as usize];
            for pixel in rgba.chunks_exact_mut(4) {
                pixel.copy_from_slice(&color);
            }
            let packet = dxv::encode_frame(&rgba, size.0, size.1, dxt5);
            let compressed = dxv::decode_packet(&packet, size.0, size.1).expect("decodificar");
            let make = || PreparedLayer {
                frame: None,
                compressed: Some(&compressed),
                transform: Transform::default(),
                opacity: 1.0,
                blend: BlendMode::Normal,
            };
            composer.compose(&[make()], false, size);
            let gpu = composer.readback().expect("lectura GPU");
            let mut cpu = Frame::black(size.0, size.1);
            crate::engine::compose_prepared(&[make()], &mut cpu);
            assert_close(&gpu, &cpu, 6, label);
        }
    }

    fn assert_close(gpu: &Frame, cpu: &Frame, tolerance: i32, label: &str) {
        assert_eq!((gpu.width, gpu.height), (cpu.width, cpu.height));
        let mut worst = 0_i32;
        for (a, b) in gpu.data.chunks_exact(4).zip(cpu.data.chunks_exact(4)) {
            for channel in 0..3 {
                worst = worst.max((i32::from(a[channel]) - i32::from(b[channel])).abs());
            }
        }
        assert!(
            worst <= tolerance,
            "{label}: diferencia máxima {worst} > {tolerance}"
        );
    }

    #[test]
    fn gpu_matches_cpu_composition() {
        let Some(mut composer) = headless() else {
            eprintln!("sin adaptador wgpu; prueba GPU omitida");
            return;
        };
        let size = (64, 48);
        let scenes: Vec<(Vec<PreparedLayer<'static>>, &str)> = vec![
            (
                vec![layer(
                    solid(64, 48, [255, 0, 0, 255]),
                    Transform::default(),
                    1.0,
                    BlendMode::Normal,
                )],
                "capa opaca",
            ),
            (
                vec![
                    layer(
                        solid(64, 48, [30, 60, 90, 255]),
                        Transform::default(),
                        1.0,
                        BlendMode::Normal,
                    ),
                    layer(
                        solid(64, 48, [200, 100, 50, 255]),
                        Transform::default(),
                        0.5,
                        BlendMode::Normal,
                    ),
                ],
                "opacidad 0.5",
            ),
            (
                vec![
                    layer(
                        solid(64, 48, [40, 120, 200, 255]),
                        Transform::default(),
                        1.0,
                        BlendMode::Normal,
                    ),
                    layer(
                        solid(64, 48, [200, 90, 10, 255]),
                        Transform::default(),
                        0.7,
                        BlendMode::Add,
                    ),
                ],
                "suma",
            ),
            (
                vec![
                    layer(
                        solid(64, 48, [70, 130, 190, 255]),
                        Transform::default(),
                        1.0,
                        BlendMode::Normal,
                    ),
                    layer(
                        solid(64, 48, [180, 100, 40, 255]),
                        Transform::default(),
                        0.8,
                        BlendMode::Screen,
                    ),
                ],
                "trama",
            ),
            (
                vec![
                    layer(
                        solid(64, 48, [0, 0, 0, 255]),
                        Transform::default(),
                        1.0,
                        BlendMode::Normal,
                    ),
                    layer(
                        solid(64, 48, [255, 200, 40, 255]),
                        Transform {
                            x: 0.25,
                            y: -0.1,
                            scale: 0.6,
                            rotation_deg: 15.0,
                        },
                        0.9,
                        BlendMode::Normal,
                    ),
                ],
                "transformación",
            ),
        ];

        for (layers, label) in scenes {
            composer.compose(&layers, false, size);
            let gpu = composer.readback().expect("lectura GPU");
            let mut cpu = Frame::black(size.0, size.1);
            crate::engine::compose_prepared(&layers, &mut cpu);
            assert_close(&gpu, &cpu, 2, label);
        }

        // Los 13 modos de mezcla, con opacidad parcial.
        let modes = [
            BlendMode::Normal,
            BlendMode::Add,
            BlendMode::Multiply,
            BlendMode::Screen,
            BlendMode::Darken,
            BlendMode::Lighten,
            BlendMode::Overlay,
            BlendMode::Difference,
            BlendMode::Exclusion,
            BlendMode::ColorDodge,
            BlendMode::ColorBurn,
            BlendMode::HardLight,
            BlendMode::SoftLight,
        ];
        for mode in modes {
            let scene = vec![
                layer(
                    solid(size.0, size.1, [70, 130, 190, 255]),
                    Transform::default(),
                    1.0,
                    BlendMode::Normal,
                ),
                layer(
                    solid(size.0, size.1, [190, 90, 40, 255]),
                    Transform::default(),
                    0.65,
                    mode,
                ),
            ];
            composer.compose(&scene, false, size);
            let gpu = composer.readback().expect("lectura GPU");
            let mut cpu = Frame::black(size.0, size.1);
            crate::engine::compose_prepared(&scene, &mut cpu);
            assert_close(&gpu, &cpu, 2, &format!("mezcla {mode:?}"));
        }
    }

    #[test]
    fn egui_native_texture_is_registered() {
        use eframe::egui::epaint::mutex::RwLock;
        use eframe::egui_wgpu::{RenderState, Renderer};

        let instance = wgpu::Instance::default();
        let Some(adapter) = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .ok() else {
            eprintln!("sin adaptador wgpu; prueba GPU omitida");
            return;
        };
        let Some((device, queue)) =
            block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()
        else {
            eprintln!("sin dispositivo wgpu; prueba GPU omitida");
            return;
        };
        let renderer = Renderer::new(&device, wgpu::TextureFormat::Rgba8Unorm, Default::default());
        let render_state = RenderState {
            adapter,
            available_adapters: Vec::new(),
            instance,
            device,
            queue,
            target_format: wgpu::TextureFormat::Rgba8Unorm,
            renderer: Arc::new(RwLock::new(renderer)),
        };

        let mut compositor = GpuCompositor::new(&render_state, (32, 32)).expect("compositor");
        let layers = vec![layer(
            solid(32, 32, [10, 220, 90, 255]),
            Transform::default(),
            1.0,
            BlendMode::Normal,
        )];
        compositor.compose(&layers, false, (32, 32));
        let frame = compositor.readback().expect("lectura GPU");
        let px = frame.get_clamped(16, 16);
        assert!((i32::from(px[0]) - 10).abs() <= 2, "px = {px:?}");
        assert!((i32::from(px[1]) - 220).abs() <= 2, "px = {px:?}");
        assert!((i32::from(px[2]) - 90).abs() <= 2, "px = {px:?}");
        assert!(matches!(compositor.texture_id(), egui::TextureId::User(_)));
    }

    #[test]
    fn gpu_blackout_is_black() {
        let Some(mut composer) = headless() else {
            eprintln!("sin adaptador wgpu; prueba GPU omitida");
            return;
        };
        let layers = vec![layer(
            solid(32, 32, [255, 255, 255, 255]),
            Transform::default(),
            1.0,
            BlendMode::Normal,
        )];
        composer.compose(&layers, true, (32, 32));
        let gpu = composer.readback().expect("lectura GPU");
        assert!(
            gpu.data
                .chunks_exact(4)
                .all(|px| px[0] == 0 && px[1] == 0 && px[2] == 0)
        );
    }
}
