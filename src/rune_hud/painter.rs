//! GPU shader pipeline and render-pass helpers for Dot scope (`rune_hud.wgsl`).

use crate::dictation::indicator::DotFrame;
use crate::rune_hud::classic::ClassicFrame;
use crate::rune_hud::hud_placement::Layout;

use super::{
    DOT_BYTES, DOT_UNIFORM_BINDING, DOT_UNIFORM_BYTES, DotUniforms, Target, bytes, packed_dots,
};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Surface {
    Hud,
    Meeting,
    #[cfg(test)]
    Dots,
}

/// The HUD's shaders, ready to draw into targets of one format.
pub(crate) struct Painter {
    pub(crate) format: wgpu::TextureFormat,
    /// `None` when `DotUniforms` travel as immediates, set in the pass with
    /// no buffer write.
    dot_uniforms: Option<wgpu::Buffer>,
    dots: wgpu::Buffer,
    bind: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
    surface: Surface,
    classic_pipeline: Option<wgpu::RenderPipeline>,
    stipple_pipeline: Option<wgpu::RenderPipeline>,
}

impl Painter {
    /// What a compositor drawing with a `Painter` asks its device for.
    pub(crate) const FEATURES: wgpu::Features = wgpu::Features::IMMEDIATES;

    pub(crate) fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Painter {
        Self::with_color_space(device, format, format.is_srgb())
    }

    /// Rune's isolated layers may be linear float targets rather than sRGB
    /// textures; the compositor supplies their blend space explicitly.
    pub(crate) fn with_color_space(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        linear: bool,
    ) -> Painter {
        Self::pipeline(device, format, linear, Surface::Hud)
    }

    /// A compact, caption-free signal in the existing meeting header.
    pub(crate) fn meeting(device: &wgpu::Device, format: wgpu::TextureFormat) -> Painter {
        Self::pipeline(device, format, format.is_srgb(), Surface::Meeting)
    }

    #[cfg(test)]
    pub(crate) fn dots_only(device: &wgpu::Device, format: wgpu::TextureFormat) -> Painter {
        Self::pipeline(device, format, format.is_srgb(), Surface::Dots)
    }

    #[cfg(test)]
    pub(super) fn study(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        source: &str,
    ) -> Painter {
        Self::from_source(device, format, format.is_srgb(), Surface::Hud, source)
    }

    pub(super) const SHADER: &str = concat!(
        include_str!("../rune_hud.wgsl"),
        "\n",
        include_str!("wisp.wgsl")
    );

    fn pipeline(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        linear: bool,
        surface: Surface,
    ) -> Painter {
        Self::from_source(device, format, linear, surface, Self::SHADER)
    }

    fn from_source(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        linear: bool,
        surface: Surface,
        source: &str,
    ) -> Painter {
        let dots_only = surface != Surface::Hud;
        let immediates = device.features().contains(wgpu::Features::IMMEDIATES)
            && device.limits().max_immediate_size >= DOT_UNIFORM_BYTES;
        assert!(source.contains(DOT_UNIFORM_BINDING));
        let source = if immediates {
            source.replace(DOT_UNIFORM_BINDING, "var<immediate> u: DotUniforms;")
        } else {
            source.to_owned()
        };
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("hex hud"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let buffer = |label, size: u64| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let dot_uniforms =
            (!immediates).then(|| buffer("hex hud dot uniforms", u64::from(DOT_UNIFORM_BYTES)));
        let dots = buffer("hex hud dots", DOT_BYTES);
        let entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: if binding == 0 {
                wgpu::ShaderStages::VERTEX_FRAGMENT
            } else {
                wgpu::ShaderStages::FRAGMENT
            },
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        // Static coverage including the outline. The HUD never shapes text
        // or updates a texture on the recording path.
        use wgpu::util::DeviceExt;
        let mask: &[u8; 16384] = include_bytes!("../../assets/icons/cantrip-readout.bin");
        let captions = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Cantrip readout"),
            contents: mask,
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let mut entries = vec![entry(1), entry(2)];
        let mut bindings = vec![
            wgpu::BindGroupEntry {
                binding: 1,
                resource: dots.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: captions.as_entire_binding(),
            },
        ];
        if let Some(buffer) = &dot_uniforms {
            entries.push(entry(0));
            bindings.push(wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            });
        }
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("hex hud"),
            entries: &entries,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("hex hud"),
            layout: &layout,
            entries: &bindings,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("hex hud"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: if immediates { DOT_UNIFORM_BYTES } else { 0 },
        });
        // Display values; a linear target decodes them.
        let make_pipeline = |vertex: &str, entry_point: &str, constants: &[(&str, f64)]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry_point),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry_point),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants,
                        ..Default::default()
                    },
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let dot_constants = [
            ("linear_target", f64::from(linear)),
            ("dots_only", f64::from(dots_only)),
        ];
        let classic_constants = [("linear_target", f64::from(linear))];
        let pipeline = if surface == Surface::Meeting {
            make_pipeline("meeting_vertex", "stipple_fragment", &classic_constants)
        } else {
            make_pipeline("indicator_vertex", "dot_scope_fragment", &dot_constants)
        };
        let classic_pipeline = (!dots_only).then(|| {
            make_pipeline(
                "indicator_vertex",
                "classic_indicator_fragment",
                &classic_constants,
            )
        });
        let stipple_pipeline = (!dots_only)
            .then(|| make_pipeline("stipple_vertex", "stipple_fragment", &classic_constants));
        Painter {
            format,
            dot_uniforms,
            dots,
            bind,
            pipeline,
            surface,
            classic_pipeline,
            stipple_pipeline,
        }
    }

    /// Writes `frame`'s buffers through `write` and returns its uniforms,
    /// for the draw.
    pub(crate) fn write(
        &self,
        frame: &DotFrame,
        layout: Layout,
        target: Target,
        write: impl FnMut(&wgpu::Buffer, &[u8]),
    ) -> DotUniforms {
        self.write_with_hud(frame, layout, target, false, 0.0, write)
    }

    pub(crate) fn write_with_hud(
        &self,
        frame: &DotFrame,
        layout: Layout,
        target: Target,
        glass_hud: bool,
        right_ext: f32,
        write: impl FnMut(&wgpu::Buffer, &[u8]),
    ) -> DotUniforms {
        let uniforms =
            DotUniforms::new_for_surface(frame, layout, target, glass_hud, right_ext, self.surface);
        self.upload(frame, &uniforms, write);
        uniforms
    }

    pub(super) fn upload(
        &self,
        frame: &DotFrame,
        uniforms: &DotUniforms,
        mut write: impl FnMut(&wgpu::Buffer, &[u8]),
    ) {
        if let Some(buffer) = &self.dot_uniforms {
            write(buffer, bytes(uniforms));
        }
        if self.surface != Surface::Meeting {
            write(&self.dots, &packed_dots(frame));
        }
    }

    /// Writes `frame`'s classic uniforms through `write` and returns them.
    pub(crate) fn write_classic(
        &self,
        frame: &ClassicFrame,
        layout: Layout,
        target: Target,
        mut write: impl FnMut(&wgpu::Buffer, &[u8]),
    ) -> DotUniforms {
        let uniforms = DotUniforms::classic(frame, layout, target);
        if let Some(buffer) = &self.dot_uniforms {
            write(buffer, bytes(&uniforms));
        }
        uniforms
    }

    /// Clears `view` and draws the classic indicator into it.
    pub(crate) fn draw_classic(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        uniforms: &DotUniforms,
    ) {
        let pipeline = self.classic_pipeline.as_ref().expect("full HUD painter");
        let mut pass = clear_pass(encoder, view);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        if self.dot_uniforms.is_none() {
            pass.set_immediates(0, bytes(uniforms));
        }
        pass.draw(0..3, 0..1);
    }

    /// Clears `view` and draws Dot scope into it.
    pub(crate) fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        uniforms: &DotUniforms,
    ) {
        self.draw_in(&mut clear_pass(encoder, view), uniforms);
    }

    fn draw_in(&self, pass: &mut wgpu::RenderPass<'_>, uniforms: &DotUniforms) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        if self.dot_uniforms.is_none() {
            pass.set_immediates(0, bytes(uniforms));
        }
        if self.surface == Surface::Meeting {
            pass.draw(0..3, 0..crate::stipple::COUNT);
            return;
        }
        // Match the Wisp selector in dot_scope_fragment. Silent input has
        // only a stationary sign, so skip the particle pass.
        if uniforms.field[1] < -0.5
            && uniforms.field[1] != -10.0
            && let Some(stipple) = &self.stipple_pipeline
        {
            pass.set_pipeline(stipple);
            pass.draw(0..3, 0..crate::stipple::COUNT);
            pass.set_pipeline(&self.pipeline);
        }
        pass.draw(0..3, 0..1);
    }

    /// Draws Dot scope over what `view` holds, in `target`'s viewport and
    /// clip only.
    pub(crate) fn draw_over(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        target: Target,
        uniforms: &DotUniforms,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("hex hud preview"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        self.draw_slot(&mut pass, target, uniforms);
    }

    /// Draw inside Rune's effect-slot pass, preserving its painter order and
    /// the containing layer's opacity.
    pub(crate) fn draw_slot(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        target: Target,
        uniforms: &DotUniforms,
    ) {
        let [x, y, width, height] = target.viewport;
        pass.set_viewport(x, y, width, height, 0.0, 1.0);
        let [cx, cy, cw, ch] = target.clip;
        pass.set_scissor_rect(cx, cy, cw, ch);
        self.draw_in(pass, uniforms);
    }
}

/// A pass over `view` that starts transparent.
pub(super) fn clear_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("hex hud"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}
