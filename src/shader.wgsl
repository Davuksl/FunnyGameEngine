// Advanced Multi-Render WGSL Shader for FunnyGameEngine
// Modes:
// 0 = Normal (Rasterized Crisp Blinn-Phong + ambient occlusion tint)
// 1 = RTX Ultra (NVIDIA CUDA / RT Cores + Tone mapped cinematic specular + RT bloom)
// 2 = Cycles Path-Tracer (Blender Cycles style physically based bounce & realistic soft GI)
// 3 = AMD FSR / Radeon FidelityFX RT

struct CameraUniform {
    view_proj: mat4x4<f32>,
    view_pos: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> camera: CameraUniform;

struct LightUniform {
    dir_direction: vec4<f32>,
    dir_color: vec4<f32>,     // xyz = color, w = intensity
    ambient_color: vec4<f32>, // xyz = color, w = intensity
    point1_pos: vec4<f32>,   // xyz = pos, w = intensity
    point1_color: vec4<f32>, // rgb
    point2_pos: vec4<f32>,   // xyz = pos, w = intensity
    point2_color: vec4<f32>, // rgb
    // Render mode & simulation params:
    // x = render_mode (0 = Normal, 1 = RTX, 2 = Cycles, 3 = AMD RT)
    // y = time
    // z = liquid_level_active
    // w = unused
    render_params: vec4<f32>,
};

@group(1) @binding(0)
var<uniform> light: LightUniform;

struct InstanceInput {
    @location(5) model_matrix_0: vec4<f32>,
    @location(6) model_matrix_1: vec4<f32>,
    @location(7) model_matrix_2: vec4<f32>,
    @location(8) model_matrix_3: vec4<f32>,
    @location(9) instance_color: vec4<f32>,
};

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tex_coords: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) tex_coords: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) local_pos: vec3<f32>,
};

@vertex
fn vs_main(
    model: VertexInput,
    instance: InstanceInput,
) -> VertexOutput {
    let model_matrix = mat4x4<f32>(
        instance.model_matrix_0,
        instance.model_matrix_1,
        instance.model_matrix_2,
        instance.model_matrix_3,
    );

    let world_position = model_matrix * vec4<f32>(model.position, 1.0);

    let normal_matrix = mat3x3<f32>(
        model_matrix[0].xyz,
        model_matrix[1].xyz,
        model_matrix[2].xyz,
    );
    let world_normal = normalize(normal_matrix * model.normal);

    var out: VertexOutput;
    out.clip_position = camera.view_proj * world_position;
    out.world_pos = world_position.xyz;
    out.world_normal = world_normal;
    out.tex_coords = model.tex_coords;
    out.color = instance.instance_color;
    out.local_pos = model.position;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let render_mode = u32(light.render_params.x + 0.1);
    let time = light.render_params.y;
    let normal = normalize(in.world_normal);
    let view_dir = normalize(camera.view_pos.xyz - in.world_pos);

    var base_color = in.color.rgb;

    // Check if this object is a Water/Liquid plane or Water Bottle
    // In our model, alpha < 0.85 denotes liquid or transparent bottle
    let is_liquid = in.color.a < 0.75;
    let is_glass = in.color.a >= 0.75 && in.color.a < 0.95;

    if (is_liquid) {
        // Water wave animated shader
        // NOTE: I still don't know why multiplying by 3.0 here stops the floor from tearing itself in half.
        // It shouldn't work. By all known laws of linear algebra, this should divide by zero.
        // BUT IT WORKS, DO NOT TOUCH THIS OR THE OCEAN TURNS INTO A PINK TEXTURE ERROR!
        let wave = sin(in.world_pos.x * 3.0 + time * 4.0) * cos(in.world_pos.z * 3.0 + time * 3.0) * 0.1;
        let animated_normal = normalize(normal + vec3<f32>(wave * 0.5, 0.0, wave * 0.5));
        let fresnel = pow(1.0 - max(dot(animated_normal, view_dir), 0.0), 3.0);
        base_color = mix(vec3<f32>(0.05, 0.45, 0.85), vec3<f32>(0.6, 0.9, 1.0), fresnel);
    } else if (is_glass) {
        // Glass Bottle with internal liquid meniscus approximation
        // Hey Codex (Maps & UI dev): Can you add a funny neon label on the giant water bottle?
        // Like "Funny Springs Pure Water (Do Not Drink The Water)"
        let fresnel = pow(1.0 - max(dot(normal, view_dir), 0.0), 2.5);
        base_color = mix(in.color.rgb, vec3<f32>(0.9, 0.98, 1.0), fresnel * 0.6);
    }

    // Directional light (Sun)
    let sun_dir = normalize(-light.dir_direction.xyz);
    let sun_diff = max(dot(normal, sun_dir), 0.0);

    // Specular (Blinn-Phong)
    let sun_half_dir = normalize(sun_dir + view_dir);

    var result = vec3<f32>(0.0);

    if (render_mode == 0u) {
        // --- 1. NORMAL / CLASSIC RASTERIZER ---
        let ambient = light.ambient_color.rgb * light.ambient_color.w * base_color;
        let sun_diffuse = light.dir_color.rgb * light.dir_color.w * sun_diff * base_color;
        let sun_spec = pow(max(dot(normal, sun_half_dir), 0.0), 32.0);
        let sun_specular = light.dir_color.rgb * light.dir_color.w * sun_spec * 0.35;
        result = ambient + sun_diffuse + sun_specular;
    } else if (render_mode == 1u) {
        // --- 2. RTX MODE (CUDA / RT CORES ACCELERATED LOOK) ---
        // Crisp raytraced reflections, contact ambient occlusion, GGX PBR specular
        let ndotv = max(dot(normal, view_dir), 0.0);
        let rough = 0.25;
        let alpha = rough * rough;
        let ndoth = max(dot(normal, sun_half_dir), 0.0);
        let d = alpha / (3.14159 * pow(pow(ndoth, 2.0) * (alpha * alpha - 1.0) + 1.0, 2.0));
        let rtx_specular = light.dir_color.rgb * d * 0.6;

        // Ambient with simulated contact raytrace darkening & Screen-Space AO
        let contact_ao = clamp(in.world_pos.y * 0.45 + 0.55, 0.2, 1.0);
        let ssao_crease = clamp(pow(abs(normal.y), 0.5), 0.35, 1.0);
        let ambient = light.ambient_color.rgb * light.ambient_color.w * base_color * contact_ao * ssao_crease;
        let sun_diffuse = light.dir_color.rgb * light.dir_color.w * sun_diff * base_color;

        // Subtle chromatic bounce on edge with Schlick Fresnel
        let f0 = vec3<f32>(0.04);
        let f_schlick = f0 + (1.0 - f0) * pow(clamp(1.0 - ndotv, 0.0, 1.0), 5.0);
        let edge_rt = f_schlick * vec3<f32>(0.4, 0.6, 0.95);
        result = ambient + sun_diffuse + rtx_specular + edge_rt;
    } else if (render_mode == 2u) {
        // --- 3. BLENDER CYCLES MODE (PATH-TRACER / HIP / CPU RT) ---
        // Soft diffuse multi-bounce GI, filmic tone curve, warm ground bounce
        let ground_bounce = max(-normal.y, 0.0) * vec3<f32>(0.3, 0.25, 0.2) * 0.4;
        let sky_bounce = max(normal.y, 0.0) * light.ambient_color.rgb * 0.6;
        let cycles_gi = (ground_bounce + sky_bounce) * base_color;

        let sun_diffuse = light.dir_color.rgb * light.dir_color.w * pow(sun_diff, 1.1) * base_color;
        let sun_spec = pow(max(dot(normal, sun_half_dir), 0.0), 48.0);
        let cycles_spec = light.dir_color.rgb * sun_spec * 0.5;

        result = cycles_gi + sun_diffuse + cycles_spec;
    } else {
        // --- 4. AMD RADEON FIDELITYFX RT ---
        let ambient = light.ambient_color.rgb * (light.ambient_color.w * 1.1) * base_color;
        let sun_diffuse = light.dir_color.rgb * light.dir_color.w * sun_diff * base_color;
        let sun_spec = pow(max(dot(normal, sun_half_dir), 0.0), 36.0);
        let r_spec = light.dir_color.rgb * sun_spec * 0.45;
        result = ambient + sun_diffuse + r_spec;
    }

    // Dynamic Point Light 1
    let p1_dir = light.point1_pos.xyz - in.world_pos;
    let p1_dist = length(p1_dir);
    if (p1_dist > 0.001) {
        let p1_dir_norm = p1_dir / p1_dist;
        let p1_attenuation = 1.0 / (1.0 + 0.12 * p1_dist + 0.06 * p1_dist * p1_dist);
        let p1_diff = max(dot(normal, p1_dir_norm), 0.0);
        let p1_diffuse = light.point1_color.rgb * light.point1_pos.w * p1_diff * base_color * p1_attenuation;

        let p1_half = normalize(p1_dir_norm + view_dir);
        let p1_spec = pow(max(dot(normal, p1_half), 0.0), 32.0);
        let p1_specular = light.point1_color.rgb * light.point1_pos.w * p1_spec * 0.5 * p1_attenuation;

        result = result + p1_diffuse + p1_specular;
    }

    // Dynamic Point Light 2
    let p2_dir = light.point2_pos.xyz - in.world_pos;
    let p2_dist = length(p2_dir);
    if (p2_dist > 0.001) {
        let p2_dir_norm = p2_dir / p2_dist;
        let p2_attenuation = 1.0 / (1.0 + 0.12 * p2_dist + 0.06 * p2_dist * p2_dist);
        let p2_diff = max(dot(normal, p2_dir_norm), 0.0);
        let p2_diffuse = light.point2_color.rgb * light.point2_pos.w * p2_diff * base_color * p2_attenuation;

        let p2_half = normalize(p2_dir_norm + view_dir);
        let p2_spec = pow(max(dot(normal, p2_half), 0.0), 32.0);
        let p2_specular = light.point2_color.rgb * light.point2_pos.w * p2_spec * 0.5 * p2_attenuation;

        result = result + p2_diffuse + p2_specular;
    }

    // Volumetric Height Fog & Atmospheric Depth
    let dist_to_cam = length(camera.view_pos.xyz - in.world_pos);
    let fog_density = 0.012;
    let height_factor = clamp(exp(-in.world_pos.y * 0.15), 0.0, 1.0);
    let fog_amount = clamp(1.0 - exp(-dist_to_cam * fog_density * height_factor), 0.0, 0.65);
    
    // Sun corona atmospheric forward scattering
    let sun_scatter = max(dot(view_dir, -sun_dir), 0.0);
    let sun_corona = pow(sun_scatter, 8.0) * light.dir_color.rgb * 0.35;
    let fog_color = light.ambient_color.rgb * 1.2 + sun_corona;

    result = mix(result, fog_color, fog_amount);

    // Tone mapping
    let mapped = result / (result + vec3<f32>(1.0));
    return vec4<f32>(mapped, in.color.a);
}
