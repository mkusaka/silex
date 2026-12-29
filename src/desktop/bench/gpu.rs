//! Keep the offscreen device and renderer alive across views.
use super::egui;
use eframe::{
    egui_wgpu::{Renderer, ScreenDescriptor},
    wgpu as gpu,
};

pub(super) struct Target {
    device: gpu::Device,
    queue: gpu::Queue,
    view: gpu::TextureView,
    renderer: Renderer,
    screen: ScreenDescriptor,
}

const FORMAT: gpu::TextureFormat = gpu::TextureFormat::Rgba8Unorm;

impl Target {
    pub(super) fn new(quick: bool) -> Option<Self> {
        let scale = if quick { 1 } else { 2 };
        let screen = ScreenDescriptor {
            size_in_pixels: [750 * scale, 460 * scale],
            pixels_per_point: scale as f32,
        };
        let instance = gpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok()?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).ok()?;
        let view = device
            .create_texture(&gpu::TextureDescriptor {
                label: Some("screen benchmark"),
                size: gpu::Extent3d {
                    width: screen.size_in_pixels[0],
                    height: screen.size_in_pixels[1],
                    depth_or_array_layers: 1,
                },
                dimension: gpu::TextureDimension::D2,
                mip_level_count: 1,
                sample_count: 1,
                format: FORMAT,
                usage: gpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let renderer = Renderer::new(&device, FORMAT, Default::default());
        Some(Self {
            device,
            queue,
            view,
            renderer,
            screen,
        })
    }

    pub(super) fn upload(&mut self, delta: &egui::TexturesDelta) {
        for (id, update) in &delta.set {
            self.renderer
                .update_texture(&self.device, &self.queue, *id, update);
        }
    }

    pub(super) fn free(&mut self, delta: egui::TexturesDelta) {
        for id in delta.free {
            self.renderer.free_texture(&id);
        }
    }

    pub(super) fn present(&mut self, jobs: &[egui::ClippedPrimitive]) -> Result<(), String> {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let extra = self.renderer.update_buffers(
            &self.device,
            &self.queue,
            &mut encoder,
            jobs,
            &self.screen,
        );
        {
            let mut pass = encoder
                .begin_render_pass(&gpu::RenderPassDescriptor {
                    color_attachments: &[Some(gpu::RenderPassColorAttachment {
                        view: &self.view,
                        resolve_target: None,
                        depth_slice: None,
                        ops: gpu::Operations {
                            load: gpu::LoadOp::Clear(gpu::Color::BLACK),
                            store: gpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                })
                .forget_lifetime();
            self.renderer.render(&mut pass, jobs, &self.screen);
        }
        self.queue
            .submit(extra.into_iter().chain([encoder.finish()]));
        self.device
            .poll(gpu::PollType::wait_indefinitely())
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}
