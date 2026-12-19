//! Read back on a worker where GPUI has no native surface import. One set
//! of textures and one staging buffer per viewport, with one job in flight.
use super::{Frame, Vertex};
use gpui_kit::RenderImage;
use std::sync::Arc;
use wgpu::{util::DeviceExt, *};

struct Target {
    extent: Extent3d,
    color: Texture,
    depth: TextureView,
    staging: Buffer,
}

impl Target {
    fn new(device: &Device, extent: Extent3d) -> Self {
        let texture = |format, usage| {
            device.create_texture(&TextureDescriptor {
                label: None,
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        Self {
            extent,
            color: texture(
                TextureFormat::Bgra8Unorm,
                TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            ),
            depth: texture(
                TextureFormat::Depth32Float,
                TextureUsages::RENDER_ATTACHMENT,
            )
            .create_view(&Default::default()),
            staging: device.create_buffer(&BufferDescriptor {
                label: None,
                size: u64::from(extent.width) * u64::from(extent.height) * 4,
                usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
                mapped_at_creation: false,
            }),
        }
    }
}
pub(super) struct Portable {
    device: Device,
    queue: Queue,
    pipeline: RenderPipeline,
    vertices: Buffer,
    count: u32,
    uniform: Buffer,
    bindings: BindGroup,
    target: Option<Target>,
}
impl Portable {
    pub(super) fn new(mesh: &[Vertex]) -> anyhow::Result<Self> {
        let instance = Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&DeviceDescriptor::default()))?;
        let module = device.create_shader_module(include_wgsl!("cloud.wgsl"));
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: VertexState {
                module: &module,
                entry_point: Some("project"),
                compilation_options: Default::default(),
                buffers: &[Some(VertexBufferLayout {
                    array_stride: size_of::<Vertex>() as u64,
                    step_mode: VertexStepMode::Vertex,
                    attributes: &vertex_attr_array![0=>Float32x4,1=>Float32x4,2=>Float32x4],
                })],
            },
            primitive: Default::default(),
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(FragmentState {
                module: &module,
                entry_point: Some("shade"),
                compilation_options: Default::default(),
                targets: &[Some(TextureFormat::Bgra8Unorm.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let vertices = device.create_buffer_init(&util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(mesh),
            usage: BufferUsages::VERTEX,
        });
        let uniform = device.create_buffer(&BufferDescriptor {
            label: None,
            size: size_of::<Frame>() as u64,
            usage: BufferUsages::COPY_DST | BufferUsages::UNIFORM,
            mapped_at_creation: false,
        });
        let bindings = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        Ok(Self {
            device,
            queue,
            pipeline,
            vertices,
            count: mesh.len() as u32,
            uniform,
            bindings,
            target: None,
        })
    }
    pub(super) fn draw(
        &mut self,
        [width, height]: [u32; 2],
        frame: &Frame,
    ) -> Option<Arc<RenderImage>> {
        // Aligned rows allow GPUI to consume BGRA bytes without repacking.
        let extent = Extent3d {
            width: width.next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT / 4),
            height,
            depth_or_array_layers: 1,
        };
        if self.target.as_ref().is_none_or(|t| t.extent != extent) {
            self.target = Some(Target::new(&self.device, extent));
        }
        let target = self.target.as_ref()?;
        self.queue
            .write_buffer(&self.uniform, 0, bytemuck::bytes_of(frame));
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let view = target.color.create_view(&Default::default());
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::BLACK),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &target.depth,
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(1.),
                        store: StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bindings, &[]);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.draw(0..self.count, 0..1);
        }
        encoder.copy_texture_to_buffer(
            target.color.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &target.staging,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(extent.width * 4),
                    rows_per_image: None,
                },
            },
            extent,
        );
        self.queue.submit([encoder.finish()]);
        let slice = target.staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        self.device.poll(PollType::wait_indefinitely()).ok()?;
        rx.recv().ok()?.ok()?;
        let bytes = slice.get_mapped_range().ok()?.to_vec();
        target.staging.unmap();
        let image = image::RgbaImage::from_raw(extent.width, height, bytes)?;
        Some(Arc::new(RenderImage::new([image::Frame::new(image)])))
    }
}
