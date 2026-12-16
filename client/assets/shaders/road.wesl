// RGBA at each lattice vertex: paving, through traffic, painted axis,
// signed depth. These are continuous across tiles and mesh boundaries.
import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import bevy_sprite_render::mesh2d::view_bindings::view;
@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

// Signed distance range, base half-width, texture repeat in tiles, era.
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> look: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var ground: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var ground_sampler: sampler;
// Inverse projected tile dimensions, lighting enabled, reserved.
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> edge: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var paving: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var paving_sampler: sampler;

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    // Recover world-locked texture coordinates from the ground plane.
    // UV instead carries the distance to the street and the markings at its edge.
    let plane = mesh.world_position.xy * edge.xy;
    let grid = vec2(plane.y + plane.x, plane.y - plane.x);
    let track = textureSample(ground, ground_sampler, grid / look.z);
    let stone = textureSample(paving, paving_sampler, grid / look.z);
    let footprint = clamp(0.5 * max(fwidth(grid.x), fwidth(grid.y)), 0.003, 0.075);
    let era = look.w;
@if(VERTEX_COLORS) {
    let city = smoothstep(0.0, 1.0, mesh.color.r);
    let traffic = smoothstep(0.0, 1.0, mesh.color.g);
    let axis = mesh.color.b * 2.0 - 1.0;
    let depth = (mesh.color.a - 0.5) * 2.0 * look.x;
} @else {
    let city = 0.0;
    let traffic = 0.0;
    let axis = 0.0;
    let depth = look.y;
}
    let aa = clamp(fwidth(depth), 0.005, 0.12);
    let grit = dot(track.rgb, vec3(0.26, 0.61, 0.13));
    let grain = (grit - select(0.225, 0.43, era < 1.5));
    let wear = (track.a - 0.5) * 2.0;
    let yard = 1.0 - max(traffic, city);

    // Faint wheel paths in bare earth. They dissolve in the wider open
    // area where roads meet. Unused sides of the lot feather into grass.
    let across = abs(look.y - depth);
    let rut = 1.0 - smoothstep(0.01, 0.112, abs(across - 0.145 + wear * 0.04));
    let dust = 1.0 + grain * 1.25 + wear * 0.19;
    let soil = vec3(0.36, 0.222, 0.116) * dust;
    var lane = soil * (1.0 + rut * 0.30);
    if era > 1.5 {
        lane = mix(lane, track.rgb, 0.27);
    }
    if era > 2.5 {
        lane = vec3(0.26, 0.242, 0.211) * (1.0 + grain * 2.9 + rut * 0.10 + wear * 0.10);
    }
    let rough = clamp(wear * 0.15 + grain * 0.21, -0.14, 0.14);
    let verge = depth + rough * select(1.0, 0.54, era > 3.5)
                        - select(0.045, -0.028, era > 3.5) - yard * 0.105;
    let feather = max(aa, 0.088 + 0.025 * edge.z + yard * 0.096);
    var lane_alpha = smoothstep(-feather, feather, verge);
    let asphalt = stone.rgb;
    if era > 3.5 {
        // Narrow chip seal in the country, with exposed gravel edges.
        lane = mix(lane, asphalt * 1.28 + grain * 0.073, smoothstep(0.012, 0.091, verge));
    }
    let shoulder = smoothstep(-0.04, 0.16, verge);
    lane = mix(lane, soil * 0.84, yard) * (0.78 + shoulder * 0.22);
    lane_alpha *= 1.0 - yard * 0.43;

    let joint = abs(fract(grid * 2.0 + 0.5) - 0.5);
    let slab = 0.84 + 0.16 * smoothstep(0.0, 0.065 + aa, min(joint.x, joint.y));
    let modern = era > 3.5;
    let walk_tint = select(vec3(0.47, 0.404, 0.31), vec3(0.435, 0.40, 0.335), modern);
    let walk = walk_tint * slab * (1.0 + grain * 0.42);
    let paved_depth = depth + 0.065 + rough * 0.085 + (stone.a - 0.5) * 0.045;
    var street = walk;
    var stone_alpha = smoothstep(-aa, aa, paved_depth);
    if era > 1.5 && era < 2.5 {
        let seam = 1.0 - smoothstep(0.0, 0.022 + aa, abs(paved_depth - 0.083));
        street = mix(walk, stone.rgb, smoothstep(0.083 - aa, 0.083 + aa, paved_depth));
        street *= (1.0 - seam * 0.24) * (0.77 + 0.23 * smoothstep(0.0, 0.056, paved_depth));
    }
    if era < 1.5 {
        // A narrow spine of sandstone set into earth. The chips stay put
        // as the camera moves, including where two stretches meet.
        let exposed = smoothstep(-aa, 0.069 + aa, depth - 0.064 + rough * 0.57);
        street = mix(soil * (0.94 + 0.11 * rut), stone.rgb, exposed);
        stone_alpha = smoothstep(-feather, feather, depth + 0.056 + rough * 0.82);
    }
    if era > 2.5 {
        stone_alpha *= smoothstep(0.58, 1.0, city);
    }
    var alpha = mix(lane_alpha, stone_alpha, city);
    var rgb = mix(lane * lane_alpha, street * stone_alpha, city);
    if era > 2.5 {
        // The continuous street takes priority over all landings. Only
        // its OUTSIDE edge has a kerb, even through a market or alley.
        let dist = mesh.uv.x;
        let inside = select(0.61, 0.69, modern) - dist;
        let lip = select(0.095, 0.17, modern);
        let gutter = inside - lip;
        let rim = 1.0 - smoothstep(0.0, footprint + 0.022, abs(gutter));
        let bevel = 1.0 - smoothstep(0.0, footprint + 0.041, abs(gutter + 0.03));
        let kerb = walk * (0.96 + 0.34 * bevel - 0.12 * rim);
        var surface = stone.rgb * (1.0 + wear * 0.12 + grain * 0.50);
        if modern {
            // One grid-locked ivory dash per straight tile. Brighter bars
            // join the sidewalks on selected straight junction approaches.
            let off = abs(fract(grid + 0.5) - 0.5);
            let along = select(off.y, off.x, axis > 0.0);
            let lateral = select(off.x, off.y, axis > 0.0);
            let dash = 1.0 - smoothstep(0.25 - footprint, 0.25 + footprint, along);
            let line = 1.0 - smoothstep(0.029 - footprint, 0.029 + footprint, lateral);
            let bars = abs(fract(lateral * 6.0) - 0.5) / 6.0;
            let bar = 1.0 - smoothstep(0.052 - footprint, 0.052 + footprint, bars);
            let crossing = 1.0 - smoothstep(0.19 - footprint, 0.19 + footprint, along);
            let zebra = smoothstep(0.15, 0.88, mesh.uv.y);
            let paint = mix(dash * line, crossing * bar, zebra) * smoothstep(0.52, 0.95, abs(axis));
            surface = mix(asphalt, vec3(0.81, 0.68, 0.51), paint * (0.78 + 0.09 * wear));
        }
        let ramp = smoothstep(0.11, 0.85, -mesh.uv.y);
        let drive = mix(kerb, surface * (1.0 - 0.25 * rim * (1.0 - ramp)),
                        max(ramp, smoothstep(-footprint, footprint, gutter)));
        let cover = smoothstep(-footprint, footprint, inside);
        let shade = 0.82 + max(ramp, smoothstep(0.0, 0.055, inside)) * 0.18;
        rgb = mix(rgb, drive * shade, cover);
        alpha = mix(alpha, 1.0, cover);
    }
    var color = vec4(rgb / max(alpha, 0.0001), alpha);
@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
