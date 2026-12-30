//! Additive thickness field followed by a single premultiplied composite.
use super::{DRAG, Frame, Stage, generate, gravity, lifetime};
use eframe::{
    egui,
    egui_wgpu::{CallbackResources, CallbackTrait, ScreenDescriptor},
};
use wgpu::{util::DeviceExt, *};

pub(super) struct Resources {
    stage: Stage,
    pixels: [u32; 2],
    field: RenderPipeline,
    surface: RenderPipeline,
    instances: Buffer,
    count: u32,
    uniforms: Buffer,
    draw: BindGroup,
    shade: BindGroup,
    view: TextureView,
}

fn pipeline(
    device: &Device,
    module: &ShaderModule,
    target: TextureFormat,
    field: bool,
) -> RenderPipeline {
    let layout = VertexBufferLayout {
        array_stride: 48,
        step_mode: VertexStepMode::Instance,
        attributes: &vertex_attr_array![0=>Float32x4,1=>Float32x4,2=>Float32x3,3=>Uint32],
    };
    let add = BlendComponent {
        src_factor: BlendFactor::One,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Add,
    };
    let blend = if field {
        BlendState {
            color: add,
            alpha: add,
        }
    } else {
        BlendState::PREMULTIPLIED_ALPHA_BLENDING
    };
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some("Flood"),
        layout: None,
        vertex: VertexState {
            module,
            entry_point: Some(if field { "field_vs" } else { "screen_vs" }),
            buffers: if field {
                std::slice::from_ref(&layout)
            } else {
                &[]
            },
            compilation_options: Default::default(),
        },
        fragment: Some(FragmentState {
            module,
            entry_point: Some(if field { "field_fs" } else { "composite_fs" }),
            targets: &[Some(ColorTargetState {
                format: target,
                blend: Some(blend),
                write_mask: ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview: None,
        cache: None,
    })
}

impl Resources {
    fn new(device: &Device, stage: Stage, pixels: [u32; 2]) -> Self {
        let module = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("Flood"),
            source: ShaderSource::Wgsl(include_str!("field.wgsl").into()),
        });
        let field = pipeline(device, &module, TextureFormat::Rg16Float, true);
        let surface = pipeline(device, &module, stage.format, false);
        let [w, h] = stage.size;
        let particles = generate::particles(stage.seed, w, h, stage.reduced);
        let count = particles.len() as u32;
        let mut bytes = Vec::with_capacity(particles.len() * 48);
        for p in particles {
            for v in [
                p.x0,
                p.y0,
                p.vx,
                p.vy,
                p.radius_pt,
                p.span_s,
                p.shape,
                p.amp,
                p.film,
                p.delay_s,
                p.life_s,
            ] {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
            bytes.extend_from_slice(&p.kind_seed.to_le_bytes());
        }
        if bytes.is_empty() {
            bytes.resize(48, 0)
        }
        let instances = device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("Flood particles"),
            contents: &bytes,
            usage: BufferUsages::VERTEX,
        });
        let uniforms = device.create_buffer(&BufferDescriptor {
            label: Some("Flood uniforms"),
            size: 80,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let view = device
            .create_texture(&TextureDescriptor {
                label: Some("Flood thickness"),
                size: Extent3d {
                    width: pixels[0],
                    height: pixels[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rg16Float,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let sampler = device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        let uniform = || BindGroupEntry {
            binding: 0,
            resource: uniforms.as_entire_binding(),
        };
        let draw = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &field.get_bind_group_layout(0),
            entries: &[uniform()],
        });
        let shade = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &surface.get_bind_group_layout(0),
            entries: &[
                uniform(),
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(&view),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::Sampler(&sampler),
                },
            ],
        });
        Self {
            stage,
            pixels,
            field,
            surface,
            instances,
            count,
            uniforms,
            draw,
            shade,
            view,
        }
    }
}
impl Frame {
    fn uniforms(&self, pixels: [u32; 2], width: u32) -> [u8; 80] {
        let [w, h] = self.stage.size;
        let flags = u32::from(self.stage.reduced)
            | u32::from(self.proof) << 1
            | u32::from(self.dark) << 2
            | u32::from(!self.stage.format.is_srgb()) << 3;
        let (bg, rest, peak, spec) = if self.dark {
            (
                [0.002601, 0.003309, 0.004611],
                [0.784298, 0.058073, 0.044352],
                [0.991849, 0.074055, 0.056504],
                0.88,
            )
        } else {
            (
                [1.; 3],
                [0.521271, 0.026909, 0.021790],
                [0.429351, 0., 0.004783],
                0.62,
            )
        };
        let mut bytes = [0; 80];
        let data = [
            w,
            h,
            self.seconds,
            gravity(h),
            DRAG,
            lifetime(self.stage.reduced),
            width as f32 / w,
            spec,
            bg[0],
            bg[1],
            bg[2],
            f32::from_bits(flags),
            rest[0],
            rest[1],
            rest[2],
            1. / pixels[0] as f32,
            peak[0],
            peak[1],
            peak[2],
            1. / pixels[1] as f32,
        ];
        for (slot, v) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(data) {
            slot.copy_from_slice(&v.to_le_bytes());
        }
        bytes
    }
}
impl CallbackTrait for Frame {
    fn prepare(
        &self,
        device: &Device,
        queue: &Queue,
        screen: &ScreenDescriptor,
        encoder: &mut CommandEncoder,
        resources: &mut CallbackResources,
    ) -> Vec<CommandBuffer> {
        let mut pixels = screen.size_in_pixels;
        if u64::from(pixels[0]) * u64::from(pixels[1]) > 9_600_000 {
            pixels = pixels.map(|x| x / 2);
        }
        pixels = pixels.map(|x| x.clamp(1, device.limits().max_texture_dimension_2d));
        if resources
            .get::<Resources>()
            .is_none_or(|r| r.stage != self.stage || r.pixels != pixels)
        {
            resources.insert(Resources::new(device, self.stage, pixels));
        }
        let r = resources
            .get::<Resources>()
            .expect("prepared flood resources");
        queue.write_buffer(
            &r.uniforms,
            0,
            &self.uniforms(pixels, screen.size_in_pixels[0]),
        );
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("Flood accumulation"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &r.view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::TRANSPARENT),
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&r.field);
        pass.set_bind_group(0, &r.draw, &[]);
        pass.set_vertex_buffer(0, r.instances.slice(..));
        pass.draw(0..6, 0..r.count);
        Vec::new()
    }
    fn paint(
        &self,
        _: egui::PaintCallbackInfo,
        pass: &mut RenderPass<'static>,
        resources: &CallbackResources,
    ) {
        if let Some(r) = resources.get::<Resources>() {
            pass.set_pipeline(&r.surface);
            pass.set_bind_group(0, &r.shade, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
