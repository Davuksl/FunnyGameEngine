use cgmath::InnerSpace;
use crate::light::{LightSettings, RenderMode};
use crate::model::{Entity, EntityType};
use crate::camera::{Camera, CameraController};
use crate::physics::FunnyPhysicsWorld;

pub struct EditorState {
    pub selected_entity_index: Option<usize>,
    pub show_stats: bool,
    pub show_lighting: bool,
    pub show_hierarchy: bool,
    pub show_inspector: bool,
    pub show_controls_help: bool,
    pub show_physics_panel: bool,
    pub fps: f32,
    pub frame_time_ms: f32,
}

impl EditorState {
    pub fn new() -> Self {
        Self {
            selected_entity_index: Some(0),
            show_stats: true,
            show_lighting: true,
            show_hierarchy: true,
            show_inspector: true,
            show_controls_help: true,
            show_physics_panel: true,
            fps: 60.0,
            frame_time_ms: 16.6,
        }
    }

    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        entities: &mut Vec<Entity>,
        lights: &mut LightSettings,
        camera: &mut Camera,
        controller: &mut CameraController,
        physics: &mut FunnyPhysicsWorld,
        need_rebuild_physics: &mut bool,
    ) {
        // Top menu / header
        egui::TopBottomPanel::top("menu_bar").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.heading("🚀 FunnyGameEngine - NextGen Playground");
                ui.separator();
                ui.checkbox(&mut self.show_stats, "Stats");
                ui.checkbox(&mut self.show_hierarchy, "Hierarchy");
                ui.checkbox(&mut self.show_inspector, "Inspector");
                ui.checkbox(&mut self.show_lighting, "Lighting & Render Mode");
                ui.checkbox(&mut self.show_physics_panel, "Physics Engine");
                ui.checkbox(&mut self.show_controls_help, "Controls Guide");

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mode_str = match lights.render_mode {
                        RenderMode::Normal => "Normal (Raster)",
                        RenderMode::RtxCuda => "RTX (CUDA / RT Cores)",
                        RenderMode::CyclesBlender => "Cycles (Blender HIP / CPU RT)",
                        RenderMode::AmdFidelityFx => "AMD FidelityFX RT",
                    };
                    ui.label(format!("Engine: {} | FPS: {:.0} ({:.2} ms)", mode_str, self.fps, self.frame_time_ms));
                });
            });
        });

        // Hierarchy window
        if self.show_hierarchy {
            egui::Window::new("📦 Scene Hierarchy")
                .default_pos([16.0, 48.0])
                .default_size([250.0, 360.0])
                .show(ctx, |ui| {
                    ui.label(format!("Entities in World: {}", entities.len()));
                    egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                        for i in 0..entities.len() {
                            let is_selected = self.selected_entity_index == Some(i);
                            let entity_name = entities[i].name.clone();
                            let icon = match entities[i].entity_type {
                                EntityType::DestructibleCrate => "📦",
                                EntityType::WaterBottle => "🍾",
                                EntityType::WaterPlane => "💧",
                                EntityType::RagdollBone => "🦴",
                                EntityType::Structure => "🏛",
                                EntityType::Standard => "🔹",
                            };
                            if ui.selectable_label(is_selected, format!("{} {}", icon, entity_name)).clicked() {
                                self.selected_entity_index = Some(i);
                            }
                        }
                    });

                    ui.separator();
                    ui.label("✨ Spawn Playground Objects:");
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("➕ Cube").clicked() {
                            let new_id = entities.len() + 1;
                            let new_entity = Entity::new(
                                &format!("Cube_{}", new_id),
                                cgmath::Vector3::new(
                                    camera.position.x + (camera.yaw.0.cos()) * 4.0,
                                    camera.position.y.max(2.0),
                                    camera.position.z + (camera.yaw.0.sin()) * 4.0,
                                ),
                                cgmath::Vector3::new(0.6, 0.6, 0.6),
                                [0.95, 0.65, 0.25, 1.0],
                            );
                            entities.push(new_entity);
                            self.selected_entity_index = Some(entities.len() - 1);
                            *need_rebuild_physics = true;
                        }

                        if ui.button("📦 Destructible Crate").clicked() {
                            let new_id = entities.len() + 1;
                            let new_entity = Entity::new_with_type(
                                &format!("WoodenCrate_{}", new_id),
                                cgmath::Vector3::new(
                                    camera.position.x + (camera.yaw.0.cos()) * 3.5,
                                    camera.position.y.max(2.0),
                                    camera.position.z + (camera.yaw.0.sin()) * 3.5,
                                ),
                                cgmath::Vector3::new(0.7, 0.7, 0.7),
                                [0.72, 0.52, 0.35, 1.0], // Wood
                                EntityType::DestructibleCrate,
                            );
                            entities.push(new_entity);
                            self.selected_entity_index = Some(entities.len() - 1);
                            *need_rebuild_physics = true;
                        }

                        if ui.button("🍾 Liquid Bottle").clicked() {
                            let new_id = entities.len() + 1;
                            let new_entity = Entity::new_with_type(
                                &format!("WaterBottle_{}", new_id),
                                cgmath::Vector3::new(
                                    camera.position.x + (camera.yaw.0.cos()) * 3.0,
                                    camera.position.y.max(2.0),
                                    camera.position.z + (camera.yaw.0.sin()) * 3.0,
                                ),
                                cgmath::Vector3::new(0.4, 0.9, 0.4),
                                [0.3, 0.8, 0.95, 0.82], // Glass + blue tint
                                EntityType::WaterBottle,
                            );
                            entities.push(new_entity);
                            self.selected_entity_index = Some(entities.len() - 1);
                            *need_rebuild_physics = true;
                        }

                        if ui.button("🧍 Spawn Ragdoll").clicked() {
                            // Spawn 5 connected bones (Head, Torso, Left Arm, Right Arm, Legs)
                            let base_pos = cgmath::Vector3::new(
                                camera.position.x + (camera.yaw.0.cos()) * 4.0,
                                camera.position.y.max(3.0),
                                camera.position.z + (camera.yaw.0.sin()) * 4.0,
                            );
                            let ragdoll_id = physics.ragdolls.len() + 1;
                            
                            // Head
                            let head_ent = Entity::new_with_type(
                                &format!("Ragdoll_{}_Head", ragdoll_id),
                                base_pos + cgmath::Vector3::new(0.0, 1.2, 0.0),
                                cgmath::Vector3::new(0.35, 0.35, 0.35),
                                [0.95, 0.8, 0.7, 1.0],
                                EntityType::RagdollBone,
                            );
                            // Torso
                            let torso_ent = Entity::new_with_type(
                                &format!("Ragdoll_{}_Torso", ragdoll_id),
                                base_pos + cgmath::Vector3::new(0.0, 0.5, 0.0),
                                cgmath::Vector3::new(0.5, 0.7, 0.3),
                                [0.2, 0.4, 0.85, 1.0], // Blue shirt
                                EntityType::RagdollBone,
                            );
                            // Left Arm
                            let larm_ent = Entity::new_with_type(
                                &format!("Ragdoll_{}_LeftArm", ragdoll_id),
                                base_pos + cgmath::Vector3::new(-0.8, 0.5, 0.0),
                                cgmath::Vector3::new(0.2, 0.6, 0.2),
                                [0.9, 0.75, 0.65, 1.0],
                                EntityType::RagdollBone,
                            );
                            // Right Arm
                            let rarm_ent = Entity::new_with_type(
                                &format!("Ragdoll_{}_RightArm", ragdoll_id),
                                base_pos + cgmath::Vector3::new(0.8, 0.5, 0.0),
                                cgmath::Vector3::new(0.2, 0.6, 0.2),
                                [0.9, 0.75, 0.65, 1.0],
                                EntityType::RagdollBone,
                            );
                            // Legs
                            let legs_ent = Entity::new_with_type(
                                &format!("Ragdoll_{}_Legs", ragdoll_id),
                                base_pos + cgmath::Vector3::new(0.0, -0.6, 0.0),
                                cgmath::Vector3::new(0.45, 0.8, 0.25),
                                [0.15, 0.15, 0.2, 1.0], // Pants
                                EntityType::RagdollBone,
                            );

                            entities.push(head_ent);
                            entities.push(torso_ent);
                            entities.push(larm_ent);
                            entities.push(rarm_ent);
                            entities.push(legs_ent);

                            self.selected_entity_index = Some(entities.len() - 1);
                            *need_rebuild_physics = true;
                        }
                    });
                });
        }

        // Inspector window
        if self.show_inspector {
            egui::Window::new("🔍 Inspector")
                .default_pos([280.0, 48.0])
                .default_size([280.0, 420.0])
                .show(ctx, |ui| {
                    if let Some(index) = self.selected_entity_index {
                        if index < entities.len() {
                            let entity = &mut entities[index];
                            ui.heading(format!("{} {}", match entity.entity_type {
                                EntityType::DestructibleCrate => "📦",
                                EntityType::WaterBottle => "🍾",
                                EntityType::WaterPlane => "💧",
                                EntityType::RagdollBone => "🦴",
                                EntityType::Structure => "🏛",
                                EntityType::Standard => "🔹",
                            }, entity.name));
                            ui.separator();

                            ui.label("Transform Position:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut entity.position.x).speed(0.1).prefix("X: "));
                                ui.add(egui::DragValue::new(&mut entity.position.y).speed(0.1).prefix("Y: "));
                                ui.add(egui::DragValue::new(&mut entity.position.z).speed(0.1).prefix("Z: "));
                            });

                            ui.label("Rotation (degrees):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut entity.rotation.x).speed(1.0).prefix("X: "));
                                ui.add(egui::DragValue::new(&mut entity.rotation.y).speed(1.0).prefix("Y: "));
                                ui.add(egui::DragValue::new(&mut entity.rotation.z).speed(1.0).prefix("Z: "));
                            });

                            ui.label("Scale:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut entity.scale.x).speed(0.05).prefix("X: "));
                                ui.add(egui::DragValue::new(&mut entity.scale.y).speed(0.05).prefix("Y: "));
                                ui.add(egui::DragValue::new(&mut entity.scale.z).speed(0.05).prefix("Z: "));
                            });

                            ui.separator();
                            ui.label("Material Base Color:");
                            let mut rgb = [entity.color[0], entity.color[1], entity.color[2]];
                            if ui.color_edit_button_rgb(&mut rgb).changed() {
                                entity.color[0] = rgb[0];
                                entity.color[1] = rgb[1];
                                entity.color[2] = rgb[2];
                            }
                            ui.add(egui::Slider::new(&mut entity.color[3], 0.0..=1.0).text("Opacity / Alpha"));

                            if let Some(b_idx) = entity.physics_body_index {
                                if b_idx < physics.bodies.len() {
                                    let body = &mut physics.bodies[b_idx];
                                    ui.separator();
                                    ui.label("⚡ Physics State:");
                                    ui.label(format!("Velocity: [{:.1}, {:.1}, {:.1}]", body.velocity.x, body.velocity.y, body.velocity.z));
                                    if body.is_destructible {
                                        ui.label(format!("Crate Health: {:.0}%", body.health));
                                    }
                                    if body.is_water_bottle {
                                        ui.label(format!("Water Level: {:.0}%", body.liquid_level * 100.0));
                                        if body.is_leaking {
                                            ui.colored_label(egui::Color32::from_rgb(100, 200, 255), "💧 Leaking liquid onto floor!");
                                        }
                                        if ui.button("🎯 Shoot Bottle (Cause Leak)").clicked() {
                                            body.is_leaking = true;
                                            body.apply_impulse(cgmath::Vector3::new(2.0, 5.0, 1.0));
                                        }
                                    }
                                }
                            }

                            ui.separator();
                            if ui.button("🗑 Delete Entity").clicked() {
                                entities.remove(index);
                                self.selected_entity_index = None;
                                *need_rebuild_physics = true;
                            }
                        }
                    } else {
                        ui.label("No entity selected. Click an item in Hierarchy.");
                    }
                });
        }

        // Lighting & Render Mode Studio Window
        if self.show_lighting {
            egui::Window::new("🎨 Render Engine & Lighting Studio")
                .default_pos([16.0, 420.0])
                .default_size([320.0, 360.0])
                .show(ctx, |ui| {
                    ui.label("🎮 Render Engine Mode (Custom Multi-Profile Engine):");
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(&mut lights.render_mode, RenderMode::Normal, "Classic Raster");
                        ui.selectable_value(&mut lights.render_mode, RenderMode::RtxCuda, "RTX (CUDA / RT)");
                        ui.selectable_value(&mut lights.render_mode, RenderMode::CyclesBlender, "Cycles (Blender HIP)");
                        ui.selectable_value(&mut lights.render_mode, RenderMode::AmdFidelityFx, "AMD FidelityFX");
                    });

                    ui.separator();
                    ui.checkbox(&mut lights.animate_lights, "✨ Orbit Dynamic Lights");

                    ui.collapsing("☀️ Sun / Directional Light", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Color:");
                            ui.color_edit_button_rgb(&mut lights.dir_color);
                        });
                        ui.add(egui::Slider::new(&mut lights.dir_intensity, 0.0..=5.0).text("Intensity"));
                    });

                    ui.collapsing("🌌 Ambient Sky Tone", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Color:");
                            ui.color_edit_button_rgb(&mut lights.ambient_color);
                        });
                        ui.add(egui::Slider::new(&mut lights.ambient_intensity, 0.0..=2.0).text("Intensity"));
                    });

                    ui.collapsing("🔵 Dynamic Point Light 1", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Color:");
                            ui.color_edit_button_rgb(&mut lights.point1_color);
                        });
                        ui.add(egui::Slider::new(&mut lights.point1_intensity, 0.0..=10.0).text("Intensity"));
                    });

                    ui.collapsing("🔴 Dynamic Point Light 2", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Color:");
                            ui.color_edit_button_rgb(&mut lights.point2_color);
                        });
                        ui.add(egui::Slider::new(&mut lights.point2_intensity, 0.0..=10.0).text("Intensity"));
                    });
                });
        }

        // Physics Panel
        if self.show_physics_panel {
            egui::Window::new("⚙️ Physics Engine Playground")
                .default_pos([960.0, 48.0])
                .default_size([300.0, 320.0])
                .show(ctx, |ui| {
                    ui.checkbox(&mut physics.enabled, "Enable Physics Simulation");
                    ui.add(egui::Slider::new(&mut physics.gravity.y, -30.0..=0.0).text("Gravity"));

                    ui.separator();
                    ui.label("💥 Interactive Physics Actions:");
                    if ui.button("💣 Explosive Blast (Disperse Objects)").clicked() {
                        controller.add_trauma(0.75); // Cinematic screen shake on explosion
                        let cam_pos = cgmath::Vector3::new(camera.position.x, camera.position.y, camera.position.z);
                        for body in physics.bodies.iter_mut() {
                            if body.mass > 0.0 {
                                let dir = body.position - cam_pos;
                                let dist = dir.magnitude().max(1.0);
                                let impulse = (dir / dist) * (80.0 / dist.sqrt()) + cgmath::Vector3::new(0.0, 12.0, 0.0);
                                body.apply_impulse(impulse);
                                if body.is_water_bottle {
                                    body.is_leaking = true;
                                }
                            }
                        }
                    }

                    if ui.button("🎯 Shoot Physics Impulse at Target").clicked() {
                        let cam_pos = cgmath::Vector3::new(camera.position.x, camera.position.y, camera.position.z);
                        let forward = cgmath::Vector3::new(
                            camera.yaw.0.cos() * camera.pitch.0.cos(),
                            camera.pitch.0.sin(),
                            camera.yaw.0.sin() * camera.pitch.0.cos(),
                        ).normalize();

                        // Find closest body along ray
                        let mut closest_idx = None;
                        let mut min_d = 50.0;
                        for (i, b) in physics.bodies.iter().enumerate() {
                            if b.mass > 0.0 {
                                let to_body = b.position - cam_pos;
                                let proj = to_body.dot(forward);
                                if proj > 0.5 {
                                    let dist_to_ray = (to_body - forward * proj).magnitude();
                                    if dist_to_ray < 1.8 && proj < min_d {
                                        min_d = proj;
                                        closest_idx = Some(i);
                                    }
                                }
                            }
                        }

                        if let Some(idx) = closest_idx {
                            let mut destroyed_entity = None;
                            let b = &mut physics.bodies[idx];
                            b.apply_impulse(forward * 25.0 + cgmath::Vector3::new(0.0, 5.0, 0.0));
                            if b.is_water_bottle {
                                b.is_leaking = true;
                            }
                            if b.is_destructible {
                                b.health -= 50.0;
                                if b.health <= 0.0 {
                                    destroyed_entity = b.entity_index;
                                    let pos = b.position;
                                    physics.particles.spawn_debris_burst(pos, 12);
                                }
                            }
                            // Smashed crates are removed instead of shrinking forever.
                            if let Some(e_idx) = destroyed_entity {
                                if e_idx < entities.len() {
                                    entities.remove(e_idx);
                                    self.selected_entity_index = None;
                                    *need_rebuild_physics = true;
                                }
                            }
                        }
                    }

                    ui.separator();
                    ui.label("Active Ragdolls: ");
                    ui.label(format!("Count: {}", physics.ragdolls.len()));
                    ui.label(format!("Rigid Bodies: {}", physics.bodies.len()));
                });
        }

        // Camera & Controls Guide Window
        if self.show_controls_help {
            egui::Window::new("🎮 Camera & Controls")
                .default_pos([960.0, 390.0])
                .default_size([300.0, 240.0])
                .show(ctx, |ui| {
                    ui.add(egui::Slider::new(&mut controller.speed, 1.0..=30.0).text("Move Speed"));
                    ui.add(egui::Slider::new(&mut controller.sensitivity, 0.1..=3.0).text("Look Sensitivity"));
                    ui.separator();
                    ui.label("🕹 Hotkeys:");
                    ui.label("• [W, A, S, D] Move Camera");
                    ui.label("• [Space] Fly Up / [C] Fly Down");
                    ui.label("• [Shift] Sprint Boost");
                    ui.label("• [Right Click + Drag] Look / Rotate");
                    ui.label("• [Left Click] Select entity in UI");
                });
        }
    }
}
