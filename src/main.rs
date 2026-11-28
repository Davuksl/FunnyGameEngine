mod camera;
mod editor;
mod light;
mod map;
mod model;
mod physics;

use std::sync::Arc;
use std::time::Instant;
use wgpu::util::DeviceExt;
use winit::{
    dpi::PhysicalSize,
    event::*,
    event_loop::{ControlFlow, EventLoop},
    window::{Window, WindowBuilder},
};

use camera::{Camera, CameraController, CameraUniform, Projection};
use editor::EditorState;
use light::{LightSettings, LightUniform};
use map::{build_gm_construct_playground, rebuild_physics_from_entities};
use model::{Entity, InstanceRaw, Mesh, Vertex};
use physics::FunnyPhysicsWorld;

struct EngineState {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    size: PhysicalSize<u32>,
    window: Arc<Window>,
    // Render Pipeline
    render_pipeline: wgpu::RenderPipeline,
    depth_texture: wgpu::TextureView,
    cube_mesh: Mesh,
    // Camera
    camera: Camera,
    projection: Projection,
    camera_controller: CameraController,
    camera_uniform: CameraUniform,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    // Lighting & Render Modes
    lights: LightSettings,
    light_buffer: wgpu::Buffer,
    light_bind_group: wgpu::BindGroup,
    // Entities & Instancing
    entities: Vec<Entity>,
    instance_buffer: wgpu::Buffer,
    instance_buffer_capacity: usize,
    // Physics
    physics: FunnyPhysicsWorld,
    need_rebuild_physics: bool,
    // Editor UI
    editor: EditorState,
    egui_ctx: egui::Context,
    egui_state: egui_winit::State,
    egui_renderer: egui_wgpu::Renderer,
    // Mouse state
    right_mouse_down: bool,
    last_cursor_pos: Option<(f64, f64)>,
    // Timing
    start_time: Instant,
    last_frame_time: Instant,
    frame_count: u32,
    fps_timer: Instant,
}

impl EngineState {
    async fn new(window: Arc<Window>) -> Self {
        let size = window.inner_size();

        // 1. WGPU instance, surface, adapter, device, queue
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..Default::default()
        });

        let surface = instance.create_surface(window.clone()).unwrap();

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .expect("Failed to find suitable GPU adapter");

        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::default(),
                    label: Some("Engine Device"),
                },
                None,
            )
            .await
            .expect("Failed to create device");

        let surface_caps = surface.get_capabilities(&adapter);
        let surface_format = surface_caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(surface_caps.formats[0]);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: surface_caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        // 2. Camera setup - Friendly angle viewing the GM Construct playground
        let camera = Camera::new((0.0, 4.0, 16.0), cgmath::Deg(-90.0), cgmath::Deg(-14.0));
        let projection = Projection::new(
            config.width,
            config.height,
            cgmath::Deg(60.0),
            0.1,
            250.0,
        );
        let camera_controller = CameraController::new(9.0, 0.4);

        let mut camera_uniform = CameraUniform::new();
        camera_uniform.update_view_proj(&camera, &projection);

        let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Camera Buffer"),
            contents: bytemuck::cast_slice(&[camera_uniform]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let camera_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
                label: Some("camera_bind_group_layout"),
            });

        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout: &camera_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
            label: Some("camera_bind_group"),
        });

        // 3. Lighting setup
        let lights = LightSettings::default();
        let light_uniform: LightUniform = lights.to_uniform();
        let light_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Light Buffer"),
            contents: bytemuck::cast_slice(&[light_uniform]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let light_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
                label: Some("light_bind_group_layout"),
            });

        let light_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout: &light_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: light_buffer.as_entire_binding(),
            }],
            label: Some("light_bind_group"),
        });

        // 4. Mesh & Build GM Construct Playground
        let cube_mesh = Mesh::new_cube(&device);
        let mut entities = Vec::new();
        let mut physics = FunnyPhysicsWorld::new();
        build_gm_construct_playground(&mut entities, &mut physics);

        let initial_capacity = 256;

        let mut raw_instances: Vec<InstanceRaw> = entities.iter().map(|e| e.to_raw()).collect();
        raw_instances.resize(initial_capacity, entities[0].to_raw());

        let instance_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Instance Buffer"),
            contents: bytemuck::cast_slice(&raw_instances),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });

        // 5. Depth texture
        let depth_texture = Self::create_depth_texture(&device, &config);

        // 6. Shader & Render Pipeline
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let render_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Render Pipeline Layout"),
                bind_group_layouts: &[&camera_bind_group_layout, &light_bind_group_layout],
                push_constant_ranges: &[],
            });

        let render_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Render Pipeline"),
            layout: Some(&render_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_main",
                buffers: &[Vertex::desc(), InstanceRaw::desc()],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview: None,
        });

        // 7. Egui Editor setup
        let egui_ctx = egui::Context::default();
        let egui_state = egui_winit::State::new(
            egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
        );
        let egui_renderer = egui_wgpu::Renderer::new(&device, config.format, None, 1);
        let editor = EditorState::new();

        Self {
            surface,
            device,
            queue,
            config,
            size,
            window,
            render_pipeline,
            depth_texture,
            cube_mesh,
            camera,
            projection,
            camera_controller,
            camera_uniform,
            camera_buffer,
            camera_bind_group,
            lights,
            light_buffer,
            light_bind_group,
            entities,
            instance_buffer,
            instance_buffer_capacity: initial_capacity,
            physics,
            need_rebuild_physics: false,
            editor,
            egui_ctx,
            egui_state,
            egui_renderer,
            right_mouse_down: false,
            last_cursor_pos: None,
            start_time: Instant::now(),
            last_frame_time: Instant::now(),
            frame_count: 0,
            fps_timer: Instant::now(),
        }
    }

    fn create_depth_texture(
        device: &wgpu::Device,
        config: &wgpu::SurfaceConfiguration,
    ) -> wgpu::TextureView {
        let size = wgpu::Extent3d {
            width: config.width.max(1),
            height: config.height.max(1),
            depth_or_array_layers: 1,
        };
        let desc = wgpu::TextureDescriptor {
            label: Some("Depth Texture"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        };
        let texture = device.create_texture(&desc);
        texture.create_view(&wgpu::TextureViewDescriptor::default())
    }

    fn resize(&mut self, new_size: PhysicalSize<u32>) {
        if new_size.width > 0 && new_size.height > 0 {
            self.size = new_size;
            self.config.width = new_size.width;
            self.config.height = new_size.height;
            self.surface.configure(&self.device, &self.config);
            self.depth_texture = Self::create_depth_texture(&self.device, &self.config);
            self.projection.resize(new_size.width, new_size.height);
        }
    }

    fn update(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_frame_time).as_secs_f32();
        self.last_frame_time = now;

        // FPS calculation
        self.frame_count += 1;
        if self.fps_timer.elapsed().as_secs_f32() >= 0.5 {
            let elapsed = self.fps_timer.elapsed().as_secs_f32();
            self.editor.fps = self.frame_count as f32 / elapsed;
            self.editor.frame_time_ms = (elapsed / self.frame_count as f32) * 1000.0;
            self.frame_count = 0;
            self.fps_timer = Instant::now();
        }

        // Rebuild physics mappings if entities were added/deleted
        if self.need_rebuild_physics {
            rebuild_physics_from_entities(&mut self.entities, &mut self.physics);
            self.need_rebuild_physics = false;
        }

        // Step Physics
        self.physics.step(dt);

        // Sync physics transforms back to entities
        for body in &self.physics.bodies {
            if let Some(e_idx) = body.entity_index {
                if e_idx < self.entities.len() {
                    self.entities[e_idx].position = body.position;
                    self.entities[e_idx].rotation = body.rotation;
                    // If bottle leaking, adjust color/alpha
                    if body.is_water_bottle && body.is_leaking {
                        self.entities[e_idx].color[3] = 0.3 + 0.5 * body.liquid_level;
                    }
                }
            }
        }

        let time_elapsed = self.start_time.elapsed().as_secs_f32();

        // Update lights & render uniform
        self.lights.update(time_elapsed);
        let light_uniform = self.lights.to_uniform();
        self.queue.write_buffer(
            &self.light_buffer,
            0,
            bytemuck::cast_slice(&[light_uniform]),
        );

        // Update camera
        self.camera_controller.update_camera(&mut self.camera, dt);
        self.camera_uniform
            .update_view_proj(&self.camera, &self.projection);
        self.queue.write_buffer(
            &self.camera_buffer,
            0,
            bytemuck::cast_slice(&[self.camera_uniform]),
        );

        // Update instances buffer safely (entities + active liquid droplets)
        let mut raw_instances: Vec<InstanceRaw> = self.entities.iter().map(|e| e.to_raw()).collect();
        for droplet in &self.physics.particles.droplets {
            let model = cgmath::Matrix4::from_translation(droplet.position)
                * cgmath::Matrix4::from_scale(droplet.radius);
            let alpha = (droplet.life / droplet.max_life).clamp(0.1, 0.9);
            // Dynamic droplet instance
            let raw = Entity::new(
                "Droplet",
                droplet.position,
                cgmath::Vector3::new(droplet.radius, droplet.radius, droplet.radius),
                [0.15, 0.6, 0.95, alpha],
            ).to_raw();
            raw_instances.push(raw);
        }
        if raw_instances.len() > self.instance_buffer_capacity {
            let new_capacity = (raw_instances.len() * 2).max(128);
            let mut expanded_raw = raw_instances.clone();
            expanded_raw.resize(new_capacity, raw_instances[0]);
            self.instance_buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Instance Buffer"),
                contents: bytemuck::cast_slice(&expanded_raw),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
            self.instance_buffer_capacity = new_capacity;
        } else if !raw_instances.is_empty() {
            self.queue.write_buffer(
                &self.instance_buffer,
                0,
                bytemuck::cast_slice(&raw_instances),
            );
        }
    }

    fn render(&mut self) -> Result<(), wgpu::SurfaceError> {
        let output = self.surface.get_current_texture()?;
        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        // Prepare egui UI
        let raw_input = self.egui_state.take_egui_input(&self.window);
        self.egui_ctx.begin_frame(raw_input);

        self.editor.ui(
            &self.egui_ctx,
            &mut self.entities,
            &mut self.lights,
            &mut self.camera,
            &mut self.camera_controller,
            &mut self.physics,
            &mut self.need_rebuild_physics,
        );

        let full_output = self.egui_ctx.end_frame();
        self.egui_state
            .handle_platform_output(&self.window, full_output.platform_output);

        let tris = self
            .egui_ctx
            .tessellate(full_output.shapes, full_output.pixels_per_point);

        for (id, image_delta) in &full_output.textures_delta.set {
            self.egui_renderer
                .update_texture(&self.device, &self.queue, *id, image_delta);
        }

        let screen_descriptor = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [self.config.width, self.config.height],
            pixels_per_point: self.window.scale_factor() as f32,
        };

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Render Encoder"),
            });

        self.egui_renderer
            .update_buffers(&self.device, &self.queue, &mut encoder, &tris, &screen_descriptor);

        // Friendly sky color for GM Construct (Sunny, open, pleasant blue sky)
        let clear_color = match self.lights.render_mode {
            light::RenderMode::Normal => wgpu::Color { r: 0.52, g: 0.72, b: 0.92, a: 1.0 },
            light::RenderMode::RtxCuda => wgpu::Color { r: 0.45, g: 0.65, b: 0.88, a: 1.0 },
            light::RenderMode::CyclesBlender => wgpu::Color { r: 0.55, g: 0.75, b: 0.95, a: 1.0 },
            light::RenderMode::AmdFidelityFx => wgpu::Color { r: 0.50, g: 0.70, b: 0.90, a: 1.0 },
        };

        // 3D Scene Pass
        {
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("3D Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear_color),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_texture,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                occlusion_query_set: None,
                timestamp_writes: None,
            });

            render_pass.set_pipeline(&self.render_pipeline);
            render_pass.set_bind_group(0, &self.camera_bind_group, &[]);
            render_pass.set_bind_group(1, &self.light_bind_group, &[]);

            render_pass.set_vertex_buffer(0, self.cube_mesh.vertex_buffer.slice(..));
            render_pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
            render_pass.set_index_buffer(
                self.cube_mesh.index_buffer.slice(..),
                wgpu::IndexFormat::Uint16,
            );

            render_pass.draw_indexed(
                0..self.cube_mesh.num_elements,
                0,
                0..(self.entities.len() + self.physics.particles.droplets.len()) as u32,
            );
        }

        // Egui UI Pass
        {
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Egui Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });

            self.egui_renderer
                .render(&mut render_pass, &tris, &screen_descriptor);
        }

        for id in &full_output.textures_delta.free {
            self.egui_renderer.free_texture(id);
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        output.present();

        Ok(())
    }
}

pub fn main() {
    env_logger::init();
    let event_loop = EventLoop::new().unwrap();
    let window = Arc::new(
        WindowBuilder::new()
            .with_title("FunnyGameEngine - GM Construct NextGen Playground")
            .with_inner_size(winit::dpi::LogicalSize::new(1366.0, 768.0))
            .build(&event_loop)
            .unwrap(),
    );

    let mut state = pollster::block_on(EngineState::new(window.clone()));

    event_loop.set_control_flow(ControlFlow::Poll);

    let _ = event_loop.run(move |event, target| match event {
        Event::WindowEvent {
            ref event,
            window_id,
        } if window_id == state.window.id() => {
            // Let egui inspect all input events
            let response = state.egui_state.on_window_event(&state.window, event);

            match event {
                WindowEvent::CloseRequested => target.exit(),
                WindowEvent::Resized(physical_size) => {
                    state.resize(*physical_size);
                }
                WindowEvent::ScaleFactorChanged { .. } => {
                    state.resize(state.window.inner_size());
                }
                WindowEvent::KeyboardInput { event, .. } => {
                    if !response.consumed {
                        state
                            .camera_controller
                            .process_keyboard(event.physical_key, event.state);
                    }
                }
                WindowEvent::MouseInput { button, state: btn_state, .. } => {
                    // Right mouse is reserved for viewport rotation
                    if *button == MouseButton::Right {
                        state.right_mouse_down = *btn_state == ElementState::Pressed;
                        if !state.right_mouse_down {
                            state.last_cursor_pos = None;
                        }
                    }
                }
                WindowEvent::CursorMoved { position, .. } => {
                    if state.right_mouse_down {
                        if let Some((last_x, last_y)) = state.last_cursor_pos {
                            let dx = position.x - last_x;
                            let dy = position.y - last_y;
                            state.camera_controller.process_mouse(dx, dy);
                        }
                        state.last_cursor_pos = Some((position.x, position.y));
                    }
                }
                WindowEvent::RedrawRequested => {
                    state.update();
                    match state.render() {
                        Ok(_) => {}
                        Err(wgpu::SurfaceError::Lost) => state.resize(state.size),
                        Err(wgpu::SurfaceError::OutOfMemory) => target.exit(),
                        Err(e) => eprintln!("Render error: {:?}", e),
                    }
                }
                _ => {}
            }
        }
        Event::AboutToWait => {
            state.window.request_redraw();
        }
        _ => {}
    });
}
