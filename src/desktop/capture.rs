//! Render the real panel into an offscreen GPU texture without a desktop session.
use super::{Launcher, Panel, egui};
use eframe::{
    egui_wgpu::{Renderer, ScreenDescriptor},
    wgpu as gpu,
};
use std::{error::Error, fs::OpenOptions, path::Path};
const W: u32 = 1500;
const H: u32 = 920;
const STRIDE: u32 = (W * 4).div_ceil(256) * 256;

pub fn render(app: Launcher, query: String, path: &Path) -> Result<(), Box<dyn Error>> {
    render_with(app, query, path, &crate::startup::Start::default())
}
pub fn render_with(
    app: Launcher,
    query: String,
    path: &Path,
    start: &crate::startup::Start,
) -> Result<(), Box<dyn Error>> {
    if !app.demo {
        return Err("capture requires --demo".into());
    }
    let instance = gpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
    let format = gpu::TextureFormat::Rgba8Unorm;
    let mut renderer = Renderer::new(&device, format, Default::default());
    let ctx = egui::Context::default();
    super::fonts::configure(&ctx);
    let mut panel = Panel::new(app);
    panel.query = query;
    panel.refresh();
    panel.selected = start.downs.min(panel.rows.len().saturating_sub(1));
    if start.pin
        && let Some(row) = panel.rows.get(panel.selected)
    {
        let key = row.key.clone();
        let pin = !panel.app.profile.pins().contains(&key);
        panel.app.pin(&key, pin)?;
        panel.refresh();
    }
    panel.actions = start.actions;
    let mut jobs = Vec::new();
    for frame_id in 0..start.ticks.unwrap_or(2).max(2) {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(750., 460.),
            )),
            time: Some(frame_id as f64 / 120.),
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(2.);
        let frame = ctx.run(input, |c| panel.draw(c));
        for (id, update) in frame.textures_delta.set {
            renderer.update_texture(&device, &queue, id, &update);
        }
        jobs = ctx.tessellate(frame.shapes, 2.);
    }
    let size = gpu::Extent3d {
        width: W,
        height: H,
        depth_or_array_layers: 1,
    };
    let tex = device.create_texture(&gpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: gpu::TextureDimension::D2,
        format,
        usage: gpu::TextureUsages::RENDER_ATTACHMENT | gpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&Default::default());
    let buf = device.create_buffer(&gpu::BufferDescriptor {
        label: None,
        size: u64::from(STRIDE * H),
        usage: gpu::BufferUsages::COPY_DST | gpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let screen = ScreenDescriptor {
        size_in_pixels: [W, H],
        pixels_per_point: 2.,
    };
    let mut encoder = device.create_command_encoder(&Default::default());
    let extra = renderer.update_buffers(&device, &queue, &mut encoder, &jobs, &screen);
    {
        let mut pass = encoder
            .begin_render_pass(&gpu::RenderPassDescriptor {
                color_attachments: &[Some(gpu::RenderPassColorAttachment {
                    view: &view,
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
        renderer.render(&mut pass, &jobs, &screen);
    }
    encoder.copy_texture_to_buffer(
        tex.as_image_copy(),
        gpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: gpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(STRIDE),
                rows_per_image: None,
            },
        },
        size,
    );
    queue.submit(extra.into_iter().chain([encoder.finish()]));
    let (tx, rx) = std::sync::mpsc::channel();
    buf.slice(..).map_async(gpu::MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    device.poll(gpu::PollType::wait_indefinitely())?;
    rx.recv()??;
    let mut pixels = Vec::with_capacity((W * H * 4) as usize);
    for line in buf
        .slice(..)
        .get_mapped_range()
        .as_chunks::<{ STRIDE as usize }>()
        .0
    {
        pixels.extend_from_slice(&line[..(W * 4) as usize]);
    }
    let output = OpenOptions::new().create_new(true).write(true).open(path)?;
    let mut png = png::Encoder::new(output, W, H);
    png.set_color(png::ColorType::Rgba);
    let mut writer = png.write_header()?;
    writer.write_image_data(&pixels)?;
    writer.finish()?;
    Ok(())
}
