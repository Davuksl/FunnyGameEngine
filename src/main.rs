use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use cgmath::{InnerSpace, Point3, Rad, Vector3};
use wgpu::util::DeviceExt;
use winit::{
    dpi::PhysicalSize,
    event::*,
    event_loop::{ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window, WindowBuilder},
};

use funny_game_engine::camera::{Camera, CameraController, CameraUniform, Projection};
use funny_game_engine::editor::EditorState;
use funny_game_engine::game::crate_rush::{spawn_yaw, CrateRush, NetHud, PlayerView, GRAB_RANGE, PUNT_RANGE};
use funny_game_engine::game::player::{Player, PlayerInput};
use funny_game_engine::light::{self, LightSettings, LightUniform};
use funny_game_engine::map::rebuild_physics_from_entities;
use funny_game_engine::model::{Entity, InstanceRaw, Mesh, Vertex};
use funny_game_engine::network::protocol::{ActionKind, PlayerId};
use funny_game_engine::network::session::{NetSession, Role, SessionOutput};
use funny_game_engine::network::transport::{NullTransport, Transport};
use funny_game_engine::physics::FunnyPhysicsWorld;
#[cfg(feature = "steam")]
use funny_game_engine::network::steam::{parse_connect_lobby, SteamEvent, SteamNet};

/// Simulation runs at a fixed rate so movement and physics feel identical at any FPS.
const TICK: f32 = 1.0 / 120.0;
const MAX_TICKS_PER_FRAME: u32 = 12;
const MOUSE_RADIANS_PER_COUNT: f32 = 0.0022;
const SAFE_PITCH: f32 = std::f32::consts::FRAC_PI_2 - 0.01;
const HOLD_DISTANCE_HINT: f32 = 1.9;

/// Colours for other players' avatars, by player slot.
const PLAYER_COLORS: [[f32; 4]; 8] = [
    [0.95, 0.35, 0.30, 1.0],
    [0.30, 0.55, 0.95, 1.0],
    [0.35, 0.85, 0.40, 1.0],
    [0.95, 0.80, 0.25, 1.0],
    [0.75, 0.40, 0.90, 1.0],
    [0.25, 0.85, 0.85, 1.0],
    [0.95, 0.55, 0.20, 1.0],
    [0.90, 0.90, 0.90, 1.0],
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Play,
    Editor,
}

#[derive(Default)]
struct InputState {
    held: HashSet<KeyCode>,
}

impl InputState {
    fn down(&self, k: KeyCode) -> bool {
        self.held.contains(&k)
    }

    fn player_input(&self) -> PlayerInput {
        PlayerInput {
            forward: self.down(KeyCode::KeyW) || self.down(KeyCode::ArrowUp),
            back: self.down(KeyCode::KeyS) || self.down(KeyCode::ArrowDown),
            left: self.down(KeyCode::KeyA) || self.down(KeyCode::ArrowLeft),
            right: self.down(KeyCode::KeyD) || self.down(KeyCode::ArrowRight),
            jump_held: self.down(KeyCode::Space),
            crouch: self.down(KeyCode::ControlLeft) || self.down(KeyCode::KeyC),
            walk: self.down(KeyCode::ShiftLeft),
        }
    }
}

struct EngineState {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    size: PhysicalSize<u32>,
    window: Arc<Window>,
    // Rendering
    opaque_pipeline: wgpu::RenderPipeline,
    transparent_pipeline: wgpu::RenderPipeline,
    depth_texture: wgpu::TextureView,
    cube_mesh: Mesh,
    opaque_count: u32,
    total_instances: u32,
    // Camera
    camera: Camera,
    projection: Projection,
    camera_controller: CameraController,
    camera_uniform: CameraUniform,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    // Lighting
    lights: LightSettings,
    light_buffer: wgpu::Buffer,
    light_bind_group: wgpu::BindGroup,
    // World
    entities: Vec<Entity>,
    instance_buffer: wgpu::Buffer,
    instance_buffer_capacity: usize,
    physics: FunnyPhysicsWorld,
    need_rebuild_physics: bool,
    // Game
    mode: Mode,
    paused: bool,
    player: Player,
    game: CrateRush,
    input: InputState,
    accumulator: f32,
    // Multiplayer
    session: NetSession<Box<dyn Transport>>,
    #[cfg(feature = "steam")]
    steam: Option<SteamNet>,
    // Editor UI
    editor: EditorState,
    egui_ctx: egui::Context,
    egui_state: egui_winit::State,
    egui_renderer: egui_wgpu::Renderer,
    right_mouse_down: bool,
    last_cursor_pos: Option<(f64, f64)>,
    // Timing
    start_time: Instant,
    last_frame_time: Instant,
    frame_count: u32,
    fps_timer: Instant,
}

fn create_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    transparent: bool,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(if transparent { "Transparent Pipeline" } else { "Opaque Pipeline" }),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: "vs_main",
            buffers: &[Vertex::desc(), InstanceRaw::desc()],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: "fs_main",
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(if transparent {
                    wgpu::BlendState::ALPHA_BLENDING
                } else {
                    wgpu::BlendState::REPLACE
                }),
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
            // Transparent surfaces test against depth but don't write it, so things
            // behind glass / water still show through.
            depth_write_enabled: !transparent,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    })
}

fn uniform_layout(device: &wgpu::Device, label: &str, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
        label: Some(label),
    })
}

impl EngineState {
    async fn new(window: Arc<Window>) -> Self {
        let size = window.inner_size();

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

        // World + game
        let mut entities = Vec::new();
        let mut physics = FunnyPhysicsWorld::new();
        let mut player = Player::new(Vector3::new(0.0, 0.0, 0.0));
        let mut game = CrateRush::new();
        game.start_round(&mut entities, &mut physics, &mut player);

        // Camera
        let camera = Camera::new(Point3::new(0.0, 1.7, 16.0), spawn_yaw(), cgmath::Deg(-8.0));
        let projection = Projection::new(config.width, config.height, cgmath::Deg(75.0), 0.05, 250.0);
        let camera_controller = CameraController::new(9.0, 0.4);
        let mut camera_uniform = CameraUniform::new();
        camera_uniform.update_view_proj(&camera, &projection);
        let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Camera Buffer"),
            contents: bytemuck::cast_slice(&[camera_uniform]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let camera_layout = uniform_layout(
            &device,
            "camera_bind_group_layout",
            wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
        );
        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout: &camera_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: camera_buffer.as_entire_binding() }],
            label: Some("camera_bind_group"),
        });

        // Lighting
        let lights = LightSettings::default();
        let light_uniform: LightUniform = lights.to_uniform();
        let light_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Light Buffer"),
            contents: bytemuck::cast_slice(&[light_uniform]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let light_layout = uniform_layout(&device, "light_bind_group_layout", wgpu::ShaderStages::FRAGMENT);
        let light_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout: &light_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: light_buffer.as_entire_binding() }],
            label: Some("light_bind_group"),
        });

        // Geometry
        let cube_mesh = Mesh::new_cube(&device);
        let initial_capacity = 512;
        let instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Instance Buffer"),
            size: (initial_capacity * std::mem::size_of::<InstanceRaw>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let depth_texture = Self::create_depth_texture(&device, &config);

        // Pipelines
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Render Pipeline Layout"),
            bind_group_layouts: &[&camera_layout, &light_layout],
            push_constant_ranges: &[],
        });
        let opaque_pipeline = create_pipeline(&device, &pipeline_layout, &shader, config.format, false);
        let transparent_pipeline = create_pipeline(&device, &pipeline_layout, &shader, config.format, true);

        // Egui
        let egui_ctx = egui::Context::default();
        let egui_state = egui_winit::State::new(
            egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
        );
        let egui_renderer = egui_wgpu::Renderer::new(&device, config.format, None, 1);

        // Steam (optional): if the client isn't running we just play solo.
        #[cfg(feature = "steam")]
        let steam = match SteamNet::init() {
            Ok(s) => Some(s),
            Err(e) => {
                log::warn!("{e} - multiplayer disabled");
                game.show_message("Steam not running - multiplayer off", false);
                None
            }
        };
        #[cfg(feature = "steam")]
        let (transport, name): (Box<dyn Transport>, String) = match &steam {
            Some(s) => (Box::new(s.transport()), s.my_name()),
            None => (Box::new(NullTransport), "Player".into()),
        };
        #[cfg(not(feature = "steam"))]
        let (transport, name): (Box<dyn Transport>, String) = (Box::new(NullTransport), "Player".into());
        let session = NetSession::new(transport, name);
        // Launched by Steam to join a friend: "+connect_lobby <id>"
        #[cfg(feature = "steam")]
        if let Some(s) = &steam {
            let args = std::env::args().collect::<Vec<_>>().join(" ");
            if let Some(lobby) = parse_connect_lobby(&args) {
                s.join_lobby(lobby);
            }
        }

        Self {
            surface,
            device,
            queue,
            config,
            size,
            window,
            opaque_pipeline,
            transparent_pipeline,
            depth_texture,
            cube_mesh,
            opaque_count: 0,
            total_instances: 0,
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
            mode: Mode::Play,
            paused: true, // "click to play" until the mouse is captured
            player,
            game,
            input: InputState::default(),
            accumulator: 0.0,
            session,
            #[cfg(feature = "steam")]
            steam,
            editor: EditorState::new(),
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

    fn create_depth_texture(device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) -> wgpu::TextureView {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Depth Texture"),
            size: wgpu::Extent3d {
                width: config.width.max(1),
                height: config.height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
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

    // ------------------------------------------------------------------
    // Mode / cursor handling
    // ------------------------------------------------------------------

    fn capture_mouse(&mut self, capture: bool) {
        if capture {
            let grabbed = self
                .window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Confined));
            if grabbed.is_err() {
                log::warn!("Could not capture the mouse cursor");
            }
        } else {
            let _ = self.window.set_cursor_grab(CursorGrabMode::None);
        }
        self.window.set_cursor_visible(!capture);
    }

    fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        self.capture_mouse(!paused && self.mode == Mode::Play);
        if paused {
            self.input.held.clear();
        }
    }

    fn toggle_mode(&mut self) {
        if self.session.is_client() && self.mode == Mode::Play {
            self.game.show_message("The editor is host-only", false);
            return;
        }
        self.mode = match self.mode {
            Mode::Play => Mode::Editor,
            Mode::Editor => Mode::Play,
        };
        self.input.held.clear();
        self.accumulator = 0.0;
        match self.mode {
            Mode::Play => self.set_paused(false),
            Mode::Editor => self.capture_mouse(false),
        }
    }

    fn look_dir(&self) -> Vector3<f32> {
        let (sp, cp) = self.camera.pitch.0.sin_cos();
        let (sy, cy) = self.camera.yaw.0.sin_cos();
        Vector3::new(cp * cy, sp, cp * sy).normalize()
    }

    fn local_id(&self) -> PlayerId {
        self.session.local_id().unwrap_or(0)
    }

    fn restart_round(&mut self) {
        if self.session.is_client() {
            self.session.request_restart();
            return;
        }
        self.game.start_round(&mut self.entities, &mut self.physics, &mut self.player);
        self.session.on_round_started(&self.entities);
        self.camera.yaw = spawn_yaw();
        self.camera.pitch = Rad(-0.14);
        self.accumulator = 0.0;
        self.editor.selected_entity_index = None;
    }

    // ------------------------------------------------------------------
    // Input events
    // ------------------------------------------------------------------

    fn on_key(&mut self, key: KeyCode, state: ElementState, repeat: bool, egui_consumed: bool) {
        let pressed = state == ElementState::Pressed;
        if key == KeyCode::F1 && pressed && !repeat {
            self.toggle_mode();
            return;
        }

        match self.mode {
            Mode::Editor => {
                if !egui_consumed {
                    self.camera_controller.process_keyboard(PhysicalKey::Code(key), state);
                }
            }
            Mode::Play => {
                if pressed {
                    self.input.held.insert(key);
                } else {
                    self.input.held.remove(&key);
                }
                if !pressed || repeat {
                    return;
                }
                match key {
                    KeyCode::Escape => self.set_paused(!self.paused),
                    KeyCode::KeyR => self.restart_round(),
                    _ if self.paused => {}
                    KeyCode::Space => self.player.queue_jump(),
                    KeyCode::KeyE => {
                        let (eye, dir) = (self.player.eye(), self.look_dir());
                        if self.session.is_client() {
                            self.session.send_action(ActionKind::Grab, eye, dir, self.player.velocity);
                        } else {
                            let me = self.local_id();
                            self.game.toggle_grab(me, eye, dir, &self.entities, &mut self.physics);
                        }
                    }
                    KeyCode::KeyH => self.host_lobby(),
                    KeyCode::KeyI => self.invite_friends(),
                    KeyCode::KeyL => self.leave_multiplayer("Left the lobby"),
                    _ => {}
                }
            }
        }
    }

    fn on_mouse_button(&mut self, button: MouseButton, state: ElementState) {
        match self.mode {
            Mode::Editor => {
                // Right mouse is reserved for viewport rotation
                if button == MouseButton::Right {
                    self.right_mouse_down = state == ElementState::Pressed;
                    if !self.right_mouse_down {
                        self.last_cursor_pos = None;
                    }
                }
            }
            Mode::Play => {
                if state != ElementState::Pressed || button != MouseButton::Left {
                    return;
                }
                if self.paused {
                    self.set_paused(false);
                    return;
                }
                let (eye, dir, vel) = (self.player.eye(), self.look_dir(), self.player.velocity);
                if self.session.is_client() {
                    self.session.send_action(ActionKind::Fire, eye, dir, vel);
                } else {
                    let me = self.local_id();
                    self.game.primary_fire(me, eye, dir, vel, &self.entities, &mut self.physics);
                }
            }
        }
    }

    fn on_raw_mouse(&mut self, dx: f64, dy: f64) {
        if self.mode != Mode::Play || self.paused {
            return;
        }
        self.camera.yaw += Rad(dx as f32 * MOUSE_RADIANS_PER_COUNT);
        self.camera.pitch = Rad((self.camera.pitch.0 - dy as f32 * MOUSE_RADIANS_PER_COUNT).clamp(-SAFE_PITCH, SAFE_PITCH));
    }

    // ------------------------------------------------------------------
    // Simulation
    // ------------------------------------------------------------------

    fn update(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_frame_time).as_secs_f32().min(0.25);
        self.last_frame_time = now;

        self.frame_count += 1;
        let fps_elapsed = self.fps_timer.elapsed().as_secs_f32();
        if fps_elapsed >= 0.5 {
            self.editor.fps = self.frame_count as f32 / fps_elapsed;
            self.editor.frame_time_ms = (fps_elapsed / self.frame_count as f32) * 1000.0;
            self.frame_count = 0;
            self.fps_timer = Instant::now();
        }

        if self.need_rebuild_physics {
            rebuild_physics_from_entities(&mut self.entities, &mut self.physics);
            self.need_rebuild_physics = false;
        }

        let simulate = !(self.mode == Mode::Play && self.paused);
        if simulate {
            self.accumulator += dt;
            let mut ticks = 0;
            while self.accumulator >= TICK && ticks < MAX_TICKS_PER_FRAME {
                self.fixed_tick();
                self.accumulator -= TICK;
                ticks += 1;
            }
            if ticks == MAX_TICKS_PER_FRAME {
                self.accumulator = 0.0; // too slow to keep up: drop time rather than spiral
            }
        }

        // Sync physics transforms back to entities
        for body in &self.physics.bodies {
            if let Some(e_idx) = body.entity_index {
                if let Some(entity) = self.entities.get_mut(e_idx) {
                    entity.position = body.position;
                    entity.rotation = body.rotation;
                    if body.is_water_bottle && body.is_leaking {
                        entity.color[3] = 0.3 + 0.5 * body.liquid_level;
                    }
                }
            }
        }

        // Camera
        match self.mode {
            Mode::Play => {
                let eye = self.player.eye();
                self.camera.position = Point3::new(eye.x, eye.y, eye.z);
            }
            Mode::Editor => self.camera_controller.update_camera(&mut self.camera, dt),
        }
        self.camera_uniform.update_view_proj(&self.camera, &self.projection);
        self.queue.write_buffer(&self.camera_buffer, 0, bytemuck::cast_slice(&[self.camera_uniform]));

        // Lights
        self.lights.update(self.start_time.elapsed().as_secs_f32());
        let light_uniform = self.lights.to_uniform();
        self.queue.write_buffer(&self.light_buffer, 0, bytemuck::cast_slice(&[light_uniform]));

        self.pump_network(dt);
        self.upload_instances();
    }

    fn fixed_tick(&mut self) {
        match self.mode {
            Mode::Play => {
                let input = self.input.player_input();
                self.player.update(TICK, &input, self.camera.yaw.0, &mut self.physics);
                if self.session.is_client() {
                    // Props are driven by the host's snapshots; only run local effects.
                    self.physics.step_effects(TICK);
                    self.player.ignore_body = self.client_held_body();
                } else {
                    self.session.push_props(&mut self.physics, &self.game, &self.entities);
                    self.physics.step(TICK);
                    let mut views = vec![PlayerView { id: self.local_id(), eye: self.player.eye(), dir: self.look_dir() }];
                    views.extend(self.session.remote_views());
                    self.game.tick(TICK, &views, &mut self.entities, &mut self.physics);
                    self.player.ignore_body = self.game.held_body(self.local_id(), &self.entities);
                }
            }
            Mode::Editor => self.physics.step(TICK),
        }
    }

    /// Opaque instances first, then transparent ones sorted back-to-front.
    fn upload_instances(&mut self) {
        let cam = Vector3::new(self.camera.position.x, self.camera.position.y, self.camera.position.z);
        let mut opaque = Vec::with_capacity(self.entities.len());
        let mut transparent = Vec::new();
        let all = self.entities.iter().map(|e| e.to_raw()).chain(
            self.physics.particles.droplets.iter().map(|d| {
                let fade = (d.life / d.max_life).clamp(0.1, 1.0);
                let mut color = d.color;
                color[3] *= fade;
                InstanceRaw::from_position_scale(d.position, Vector3::new(d.radius, d.radius, d.radius), color)
            }),
        );
        let avatars = self.session.players.iter().flat_map(|p| {
            let color = PLAYER_COLORS[p.id as usize % PLAYER_COLORS.len()];
            let half_h = if p.state.crouched { 0.55 } else { 0.9 };
            let body_c = p.display_pos - Vector3::new(0.0, 0.15, 0.0);
            let head_c = p.display_pos + Vector3::new(0.0, half_h - 0.2, 0.0);
            let mut torso = Entity::new("avatar", body_c, Vector3::new(0.34, half_h - 0.15, 0.34), color);
            torso.rotation.y = -p.display_yaw.to_degrees();
            let mut head = Entity::new("avatar_head", head_c, Vector3::new(0.2, 0.2, 0.2), [color[0] * 0.6, color[1] * 0.6, color[2] * 0.6, 1.0]);
            head.rotation.y = -p.display_yaw.to_degrees();
            [torso.to_raw(), head.to_raw()]
        });
        let avatars: Vec<InstanceRaw> = avatars.collect();
        for raw in all.chain(avatars) {
            if raw.is_transparent() {
                transparent.push(raw);
            } else {
                opaque.push(raw);
            }
        }
        transparent.sort_by(|a, b| {
            let da = (a.translation() - cam).magnitude2();
            let db = (b.translation() - cam).magnitude2();
            db.partial_cmp(&da).unwrap_or(std::cmp::Ordering::Equal)
        });
        self.opaque_count = opaque.len() as u32;
        opaque.extend(transparent);
        let raw = opaque;
        self.total_instances = raw.len() as u32;
        if raw.is_empty() {
            return;
        }

        if raw.len() > self.instance_buffer_capacity {
            let new_capacity = raw.len().next_power_of_two();
            self.instance_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Instance Buffer"),
                size: (new_capacity * std::mem::size_of::<InstanceRaw>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.instance_buffer_capacity = new_capacity;
        }
        self.queue.write_buffer(&self.instance_buffer, 0, bytemuck::cast_slice(&raw));
    }

    fn aim_hint(&self) -> Option<&'static str> {
        let holding = if self.session.is_client() {
            self.client_held_body().is_some()
        } else {
            self.game.held_entity(self.local_id()).is_some()
        };
        if holding {
            return Some("LMB throw   E drop");
        }
        let (eye, dir) = (self.player.eye(), self.look_dir());
        let hit = self.physics.raycast(eye, dir, PUNT_RANGE, self.player.ignore_body)?;
        hit.body?;
        if hit.distance <= GRAB_RANGE {
            Some("E grab   LMB punt")
        } else {
            Some("LMB punt")
        }
    }

    // ------------------------------------------------------------------
    // Multiplayer
    // ------------------------------------------------------------------

    /// Client: the prop we're carrying (as far as we can tell from snapshots), so our
    /// own collision ignores it.
    fn client_held_body(&self) -> Option<usize> {
        let hold_point = self.player.eye() + self.look_dir() * HOLD_DISTANCE_HINT;
        self.physics
            .bodies
            .iter()
            .enumerate()
            .filter(|(_, b)| b.held && (b.position - hold_point).magnitude() < 1.5)
            .min_by(|a, b| {
                let da = (a.1.position - hold_point).magnitude2();
                let db = (b.1.position - hold_point).magnitude2();
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(i, _)| i)
    }

    fn host_lobby(&mut self) {
        #[cfg(feature = "steam")]
        if let Some(s) = &self.steam {
            if self.session.is_host() {
                s.open_invite_dialog();
            } else {
                self.game.show_message("Opening a lobby...", false);
                s.host_lobby();
            }
            return;
        }
        self.game.show_message("Multiplayer needs Steam running", false);
    }

    fn invite_friends(&mut self) {
        #[cfg(feature = "steam")]
        if let Some(s) = &self.steam {
            if s.in_lobby() {
                s.open_invite_dialog();
            } else {
                self.game.show_message("Press H to host a lobby first", false);
            }
            return;
        }
        self.game.show_message("Multiplayer needs Steam running", false);
    }

    /// Back to solo play (we left, got kicked, or the host vanished).
    fn leave_multiplayer(&mut self, why: &str) {
        let was_online = self.session.role != Role::Offline;
        #[cfg(feature = "steam")]
        if let Some(s) = &self.steam {
            s.leave_lobby();
        }
        if !was_online {
            return;
        }
        let was_client = self.session.is_client();
        self.session.go_offline(&mut self.game);
        if was_client {
            // Our world was the host's copy; start a fresh solo round.
            self.restart_round();
        }
        self.game.show_message(why.to_string(), true);
    }

    fn handle_session_output(&mut self, out: SessionOutput) {
        if let Some((feet, yaw)) = out.teleport {
            self.player.teleport(feet);
            self.camera.yaw = Rad(yaw);
            self.camera.pitch = Rad(-0.14);
        }
        if out.restart_requested && self.session.is_host() {
            self.restart_round();
        }
        if let Some(reason) = out.dropped {
            self.leave_multiplayer(&reason);
        }
    }

    fn pump_network(&mut self, dt: f32) {
        #[cfg(feature = "steam")]
        {
            let events = self.steam.as_ref().map(|s| s.run_callbacks()).unwrap_or_default();
            for ev in events {
                match ev {
                    SteamEvent::Hosting { .. } => {
                        self.session.start_host(&mut self.game, &self.entities);
                        self.game.show_message("Lobby open! Press I to invite friends", true);
                        if let Some(s) = &self.steam {
                            s.open_invite_dialog();
                        }
                    }
                    SteamEvent::Joined { host, .. } => {
                        let name = self.steam.as_ref().map(|s| s.friend_name(host)).unwrap_or_default();
                        self.session.connect(host);
                        if let Some(held) = self.game.held_body(self.local_id(), &self.entities) {
                            self.physics.bodies[held].held = false;
                        }
                        self.game.show_message(format!("Joining {name}..."), true);
                    }
                    SteamEvent::MemberLeft { peer } => {
                        let out = self.session.peer_left(peer, &mut self.game, &self.entities, &mut self.physics);
                        if let Some(out) = out {
                            self.handle_session_output(out);
                        }
                    }
                    SteamEvent::MemberJoined { .. } => {} // they introduce themselves with Hello
                    SteamEvent::Error(e) => self.game.show_message(e, false),
                }
            }
        }
        let (yaw, pitch) = (self.camera.yaw.0, self.camera.pitch.0);
        let out = self.session.update(dt, &mut self.game, &mut self.entities, &mut self.physics, &self.player, yaw, pitch);
        self.handle_session_output(out);
    }

    fn net_hud(&self) -> NetHud {
        let status = match self.session.role {
            Role::Offline => None,
            Role::Host => Some(format!("HOSTING  {} player(s)  -  I to invite", self.session.players.len() + 1)),
            Role::Client { .. } if !self.session.connected() => Some("Connecting...".to_string()),
            Role::Client { .. } => Some(format!("ONLINE  {} player(s)  -  L to leave", self.session.players.len() + 1)),
        };
        // Project name tags to the screen.
        let vp = cgmath::Matrix4::from(self.camera_uniform.view_proj);
        let screen = self.egui_ctx.screen_rect();
        let name_tags = self
            .session
            .players
            .iter()
            .filter_map(|p| {
                let top = p.display_pos + Vector3::new(0.0, 1.15, 0.0);
                let clip = vp * cgmath::Vector4::new(top.x, top.y, top.z, 1.0);
                if clip.w <= 0.05 {
                    return None;
                }
                let (nx, ny) = (clip.x / clip.w, clip.y / clip.w);
                if nx.abs() > 1.1 || ny.abs() > 1.1 {
                    return None;
                }
                let name = self.game.player_names.get(&p.id).cloned().unwrap_or_else(|| p.name.clone());
                Some((
                    egui::pos2(screen.left() + (nx * 0.5 + 0.5) * screen.width(), screen.top() + (0.5 - ny * 0.5) * screen.height()),
                    name,
                ))
            })
            .collect();
        NetHud { name_tags, status }
    }

    // ------------------------------------------------------------------
    // Rendering
    // ------------------------------------------------------------------

    fn render(&mut self) -> Result<(), wgpu::SurfaceError> {
        let output = self.surface.get_current_texture()?;
        let view = output.texture.create_view(&wgpu::TextureViewDescriptor::default());

        let raw_input = self.egui_state.take_egui_input(&self.window);
        self.egui_ctx.begin_frame(raw_input);
        match self.mode {
            Mode::Editor => {
                self.editor.ui(
                    &self.egui_ctx,
                    &mut self.entities,
                    &mut self.lights,
                    &mut self.camera,
                    &mut self.camera_controller,
                    &mut self.physics,
                    &mut self.need_rebuild_physics,
                );
                egui::Area::new(egui::Id::new("editor_mode_hint"))
                    .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -12.0))
                    .show(&self.egui_ctx, |ui| {
                        ui.label(egui::RichText::new("EDITOR - F1 to go back to the game").strong());
                    });
            }
            Mode::Play => {
                let hint = if self.paused { None } else { self.aim_hint() };
                let net = self.net_hud();
                self.game.draw_hud(&self.egui_ctx, &self.player, hint, self.paused, &net);
            }
        }
        let full_output = self.egui_ctx.end_frame();
        self.egui_state.handle_platform_output(&self.window, full_output.platform_output);
        let tris = self.egui_ctx.tessellate(full_output.shapes, full_output.pixels_per_point);
        for (id, image_delta) in &full_output.textures_delta.set {
            self.egui_renderer.update_texture(&self.device, &self.queue, *id, image_delta);
        }
        let screen_descriptor = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [self.config.width, self.config.height],
            pixels_per_point: self.window.scale_factor() as f32,
        };

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Render Encoder"),
        });
        self.egui_renderer
            .update_buffers(&self.device, &self.queue, &mut encoder, &tris, &screen_descriptor);

        let clear_color = match self.lights.render_mode {
            light::RenderMode::Normal => wgpu::Color { r: 0.52, g: 0.72, b: 0.92, a: 1.0 },
            light::RenderMode::RtxCuda => wgpu::Color { r: 0.45, g: 0.65, b: 0.88, a: 1.0 },
            light::RenderMode::CyclesBlender => wgpu::Color { r: 0.55, g: 0.75, b: 0.95, a: 1.0 },
            light::RenderMode::AmdFidelityFx => wgpu::Color { r: 0.50, g: 0.70, b: 0.90, a: 1.0 },
        };

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("3D Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear_color), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_texture,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            pass.set_bind_group(1, &self.light_bind_group, &[]);
            pass.set_vertex_buffer(0, self.cube_mesh.vertex_buffer.slice(..));
            pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
            pass.set_index_buffer(self.cube_mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint16);

            if self.opaque_count > 0 {
                pass.set_pipeline(&self.opaque_pipeline);
                pass.draw_indexed(0..self.cube_mesh.num_elements, 0, 0..self.opaque_count);
            }
            if self.total_instances > self.opaque_count {
                pass.set_pipeline(&self.transparent_pipeline);
                pass.draw_indexed(0..self.cube_mesh.num_elements, 0, self.opaque_count..self.total_instances);
            }
        }

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Egui Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            self.egui_renderer.render(&mut pass, &tris, &screen_descriptor);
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
            .with_title("FunnyGameEngine - CRATE RUSH")
            .with_inner_size(winit::dpi::LogicalSize::new(1366.0, 768.0))
            .build(&event_loop)
            .unwrap(),
    );

    let mut state = pollster::block_on(EngineState::new(window.clone()));
    event_loop.set_control_flow(ControlFlow::Poll);

    let _ = event_loop.run(move |event, target| match event {
        Event::DeviceEvent { event: DeviceEvent::MouseMotion { delta }, .. } => {
            state.on_raw_mouse(delta.0, delta.1);
        }
        Event::WindowEvent { ref event, window_id } if window_id == state.window.id() => {
            let response = state.egui_state.on_window_event(&state.window, event);
            match event {
                WindowEvent::CloseRequested => target.exit(),
                WindowEvent::Resized(physical_size) => state.resize(*physical_size),
                WindowEvent::ScaleFactorChanged { .. } => state.resize(state.window.inner_size()),
                WindowEvent::Focused(false) if state.mode == Mode::Play => state.set_paused(true),
                WindowEvent::KeyboardInput { event, .. } => {
                    if let PhysicalKey::Code(code) = event.physical_key {
                        state.on_key(code, event.state, event.repeat, response.consumed);
                    }
                }
                WindowEvent::MouseInput { button, state: btn_state, .. } => {
                    if !(state.mode == Mode::Editor && response.consumed) {
                        state.on_mouse_button(*button, *btn_state);
                    }
                }
                WindowEvent::CursorMoved { position, .. } => {
                    if state.mode == Mode::Editor && state.right_mouse_down {
                        if let Some((last_x, last_y)) = state.last_cursor_pos {
                            state
                                .camera_controller
                                .process_mouse(position.x - last_x, position.y - last_y);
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
        Event::AboutToWait => state.window.request_redraw(),
        _ => {}
    });
}
