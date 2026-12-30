//! Render the real panel into an offscreen GPU texture without a desktop session.
mod sequence;
use super::{Launcher, Panel, egui};
use eframe::{
    egui_wgpu::{Renderer, ScreenDescriptor},
    wgpu as gpu,
};
use std::{error::Error, fs::OpenOptions, path::Path};
const W: u32 = 1500;
const H: u32 = 920;
const STRIDE: u32 = (W * 4).div_ceil(256) * 256;

/// Rebuild the same inert catalog and forward only presentation state.
/// Socket capture must never inherit a shader path or a desktop effect.
pub fn control_scene(app: &Launcher) -> Result<Launcher, String> {
    if !app.demo {
        return Err("capture requires --demo".into());
    }
    let mut scene = Launcher::demo_catalog(
        app.home.clone(),
        app.options.contains_key("_synthetic_catalog"),
    );
    scene.set_mode(&app.mode)?;
    for key in [
        "_dev_view",
        "_dev_actions",
        "_dev_inspect",
        "_dev_script",
        "_reduced_motion",
        "appearance",
    ] {
        if let Some(v) = app.options.get(key) {
            scene.options.insert(key.into(), v.clone());
        }
    }
    Ok(scene)
}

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
    let trace = start.perf || std::env::var_os("SILEX_CAPTURE_STATS").is_some();
    let begin = std::time::Instant::now();
    let instance = gpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
    let format = gpu::TextureFormat::Rgba8Unorm;
    let mut renderer = Renderer::new(&device, format, Default::default());
    let ctx = egui::Context::default();
    super::fonts::configure(&ctx);
    if app.options.get("appearance").is_some_and(|v| v == "light") {
        ctx.set_visuals(egui::Visuals::light());
    }
    let reduced =
        start.reduced || app.options.get("_reduced_motion").and_then(|v| v.as_bool()) == Some(true);
    if reduced {
        ctx.style_mut(|style| style.animation_time = 0.);
    }
    let preview = app
        .options
        .get("_shader_dir")
        .and_then(|s| s.as_str())
        .map(|dir| super::shader::compile(Path::new(dir), &device, format))
        .transpose()?;
    let mut panel = Panel::new(app);
    panel.query = query;
    panel.refresh();
    panel.selected = start.downs.min(panel.rows.len().saturating_sub(1));
    panel.actions = start.actions;
    if let Some(scene) = silex::dev_session::Scene::current(&panel.app) {
        panel.restore_view(&scene.view);
        panel.preview_script(&scene);
        panel.actions = scene.actions;
        if let Some(index) = scene.inspect {
            panel.open_inspection(index);
        }
    }
    panel.actions_query.clone_from(&start.actions_query);
    if let Some(query) = crate::preferences::prepare_card(&mut panel.app) {
        panel.query = query;
        panel.refresh();
        panel.actions = panel.app.options["_card"] == "alias-deleted";
    }
    let mut jobs = Vec::new();
    let sequence = sequence::Sequence::prepare(&mut panel, start.pin, start.ticks);
    let ticks = sequence.frames;
    let setup_us = begin.elapsed().as_micros();
    let mut cpu = Vec::new();
    let mut upload_bytes = 0_u64;
    let mut repaint = 0_u64;
    let mut free = Vec::new();
    for frame_id in 0..ticks {
        let before = std::time::Instant::now();
        for id in free.drain(..) {
            renderer.free_texture(&id);
        }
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
        input.modifiers.command = start.command;
        sequence.advance(frame_id, &mut panel, &mut input);
        let frame = ctx.run(input, |c| {
            panel.draw(c);
            if let Some(pipeline) = &preview {
                super::shader::paint(c, pipeline);
            }
            crate::preferences::draw_card(c, &panel.app);
            if let Some(ms) = start.confetti {
                super::studio::paint_at(c, ms as f32 / 1000., start.seed, reduced, format);
            }
        });
        if trace
            && frame.viewport_output[&egui::ViewportId::ROOT]
                .repaint_delay
                .is_zero()
        {
            repaint += 1;
        }
        free = frame.textures_delta.free;
        for (id, update) in frame.textures_delta.set {
            if trace {
                let [w, h] = update.image.size();
                upload_bytes += w as u64 * h as u64 * 4;
            }
            renderer.update_texture(&device, &queue, id, &update);
        }
        // Only the final pass reaches the GPU. Preserve prior texture changes.
        if frame_id + 1 == ticks {
            jobs = ctx.tessellate(frame.shapes, 2.);
        }
        if trace {
            cpu.push(before.elapsed().as_micros());
        }
    }
    let gpu_start = std::time::Instant::now();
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
    let readback_us = gpu_start.elapsed().as_micros();
    let encode = std::time::Instant::now();
    let output = OpenOptions::new().create_new(true).write(true).open(path)?;
    let mut png = png::Encoder::new(output, W, H);
    png.set_color(png::ColorType::Rgba);
    let mut writer = png.write_header()?;
    writer.write_image_data(&pixels)?;
    writer.finish()?;
    if trace {
        let png_us = encode.elapsed().as_micros();
        let final_us = cpu.pop().unwrap();
        cpu.sort_unstable();
        eprintln!(
            "{}",
            serde_json::json!({
                "ticks": ticks, "setup_us": setup_us, "texture_bytes": upload_bytes,
                "immediate_repaints": repaint, "final_prepare_us": final_us,
                "prepare_median_us": cpu[(cpu.len()-1)/2],
                "prepare_p95_us": cpu[(cpu.len()*95).div_ceil(100)-1],
                "draw_readback_us": readback_us, "png_us": png_us
            })
        );
    }
    Ok(())
}

#[test]
fn socket_capture_keeps_selected_demo_script_and_accessibility_settings() {
    for synthetic in [true, false] {
        let mut app = Launcher::demo_catalog(Default::default(), synthetic);
        app.options.insert("_reduced_motion".into(), true.into());
        app.options.insert("appearance".into(), "light".into());
        app.options
            .insert("_shader_dir".into(), "never-open".into());
        let mut session = silex::automation::Session {
            socket_policy: Some(false),
            ..Default::default()
        };
        session
            .execute(
                &mut app,
                &["dev.set".into(), r#"{"active_script":"local-ip"}"#.into()],
            )
            .unwrap();
        let capture = control_scene(&app).unwrap();
        let scene = silex::dev_session::Scene::current(&capture).unwrap();
        assert_eq!(scene.script.as_deref(), Some("script:local-ip.js"));
        assert_eq!(capture.profile.pins(), app.profile.pins());
        assert_eq!(capture.options["appearance"], "light");
        assert_eq!(capture.options["_reduced_motion"], true);
        assert!(!capture.options.contains_key("_shader_dir"));
        app.demo = false;
        assert!(control_scene(&app).is_err());
    }
}
