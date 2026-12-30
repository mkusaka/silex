//! Explicit developer overlay. The last successfully compiled pipeline remains
//! active while the next version is built on the same device off the UI thread.
use eframe::{
    egui,
    egui_wgpu::{Callback, CallbackResources, CallbackTrait},
};
use std::{
    fs,
    io::Read,
    path::Path,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant, SystemTime},
};
use wgpu::{Device, RenderPipeline, TextureFormat};
type Stamp = [(SystemTime, u64); 2];
const PARTS: [&str; 2] = ["ui_types.wgsl", "shaders.wgsl"];
const LIMIT: u64 = 512 * 1024;
const ENTRY: &str = r#"
struct PreviewVertex {
  @builtin(position) position: vec4<f32>,
  @location(0) uv: vec2<f32>,
}
@vertex fn preview_vs(@builtin(vertex_index) index: u32) -> PreviewVertex {
  let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
  return PreviewVertex(vec4<f32>(uv * vec2<f32>(2., -2.) + vec2<f32>(-1., 1.),0.,1.), uv);
}
@fragment fn preview_fs(in: PreviewVertex) -> @location(0) vec4<f32> {
  return panel(in.uv);
}
"#;

fn stamp(dir: &Path) -> Option<Stamp> {
    let stat = |name: &str| {
        let meta = dir.join(name).symlink_metadata().ok()?;
        if !meta.is_file() || !(1..=LIMIT).contains(&meta.len()) {
            return None;
        }
        Some((meta.modified().ok()?, meta.len()))
    };
    Some([stat(PARTS[0])?, stat(PARTS[1])?])
}
fn read(dir: &Path) -> Result<String, &'static str> {
    let before = stamp(dir).ok_or("Expected ui_types.wgsl and shaders.wgsl")?;
    let mut source = String::new();
    for (part, (_, size)) in PARTS.into_iter().zip(before) {
        let count = fs::File::open(dir.join(part))
            .and_then(|f| f.take(LIMIT + 1).read_to_string(&mut source))
            .map_err(|_| "Cannot read WGSL source")?;
        if count as u64 != size {
            return Err("Shader changed during load");
        }
        source.push('\n');
    }
    if stamp(dir) != Some(before) {
        return Err("Shader changed during load");
    }
    source.push_str(ENTRY);
    Ok(source)
}
pub(super) fn compile(
    dir: &Path,
    device: &Device,
    format: TextureFormat,
) -> Result<RenderPipeline, &'static str> {
    let source = read(dir)?;
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Developer overlay"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor::default());
    let result = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Developer overlay"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("preview_vs"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("preview_fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview: None,
        cache: None,
    });
    if pollster::block_on(device.pop_error_scope()).is_some() {
        Err("Shader error: invalid WGSL pipeline")
    } else {
        Ok(result)
    }
}

struct Overlay(RenderPipeline);
impl CallbackTrait for Overlay {
    fn paint(
        &self,
        _: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        _: &CallbackResources,
    ) {
        pass.set_pipeline(&self.0);
        pass.draw(0..3, 0..1);
    }
}
pub(super) fn paint(ctx: &egui::Context, shader: &RenderPipeline) {
    let rect = ctx.content_rect();
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("shader-preview"),
    ))
    .add(Callback::new_paint_callback(rect, Overlay(shader.clone())));
}
#[derive(Default)]
pub(super) struct Watch {
    last: Option<Option<Stamp>>,
    next: Option<Instant>,
    job: Option<Receiver<Result<RenderPipeline, &'static str>>>,
    active: Option<RenderPipeline>,
}
impl Watch {
    pub(super) fn update(
        &mut self,
        ctx: &egui::Context,
        state: &eframe::egui_wgpu::RenderState,
        app: &mut silex::Launcher,
        notice: &mut String,
    ) {
        let Some(dir) = app
            .options
            .get("_shader_dir")
            .and_then(|v| v.as_str())
            .map(std::path::PathBuf::from)
        else {
            return;
        };
        if let Some(job) = &self.job {
            match job.try_recv() {
                Ok(Ok(pipeline)) => {
                    self.active = Some(pipeline);
                    let generation = app
                        .options
                        .get("_shader_gen")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    app.options
                        .insert("_shader_gen".into(), generation.saturating_add(1).into());
                    *notice = "Shaders reloaded".into();
                    self.job = None;
                }
                Ok(Err(msg)) => {
                    *notice = msg.into();
                    self.job = None;
                }
                Err(TryRecvError::Disconnected) => {
                    *notice = "Shader worker stopped".into();
                    self.job = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        let now = Instant::now();
        if self.job.is_none() && app.options.remove("_shader_reload").is_some() {
            self.next = None;
        }
        if self.job.is_none() && self.next.is_none_or(|t| t <= now) {
            let current = stamp(&dir);
            if self.last != Some(current) || self.next.is_none() {
                self.last = Some(current);
                let (tx, rx) = mpsc::sync_channel(1);
                let device = state.device.clone();
                let format = state.target_format;
                let wake = ctx.clone();
                if std::thread::Builder::new()
                    .name("silex-wgsl".into())
                    .spawn(move || {
                        let _ = tx.send(compile(&dir, &device, format));
                        wake.request_repaint();
                    })
                    .is_ok()
                {
                    self.job = Some(rx);
                } else {
                    *notice = "Cannot start shader worker".into();
                }
            }
            self.next = Some(now + Duration::from_millis(100));
        }
        if let Some(active) = &self.active {
            paint(ctx, active);
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

#[test]
fn assemble_bounded_source_in_order_and_reject_an_incomplete_update() {
    let root = std::env::temp_dir().join(format!("silex-wgsl-{}", getrandom::u64().unwrap()));
    fs::create_dir(&root).unwrap();
    assert!(read(&root).is_err());
    fs::write(root.join(PARTS[0]), "// types").unwrap();
    fs::write(root.join(PARTS[1]), "// shader").unwrap();
    assert!(read(&root).unwrap().starts_with("// types\n// shader\n"));
    fs::write(root.join(PARTS[1]), [0xff]).unwrap();
    assert!(read(&root).is_err());
    fs::write(root.join(PARTS[0]), vec![b'x'; LIMIT as usize + 1]).unwrap();
    assert!(stamp(&root).is_none());
    fs::remove_dir_all(root).unwrap();
}
