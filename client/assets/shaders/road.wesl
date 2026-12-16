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
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> edge: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var paving: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var paving_sampler: sampler;

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let track = textureSample(ground, ground_sampler, mesh.uv);
    let stone = textureSample(paving, paving_sampler, mesh.uv);
    let grid = mesh.uv * look.z;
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
    let verge = depth + rough - 0.045 - yard * 0.105;
    let feather = max(aa, 0.088 + 0.025 * edge.z + yard * 0.096);
    var lane_alpha = smoothstep(-feather, feather, verge);
    let asphalt = stone.rgb * 1.45 + vec3(0.018, 0.018, 0.017);
    if era > 3.5 {
        // Narrow chip seal in the country, with exposed gravel edges.
        lane = mix(lane, asphalt * 1.28 + grain * 0.073, smoothstep(0.012, 0.091, verge));
    }
    let shoulder = smoothstep(-0.04, 0.16, verge);
    lane = mix(lane, soil * 0.84, yard) * (0.78 + shoulder * 0.22);
    lane_alpha *= 1.0 - yard * 0.43;

    // A continuous kerb follows the *outside* of the union of the roads.
    // The same stone courses run underneath an entire junction.
    let paved_depth = depth + select(0.065, 0.125, era > 3.5) + rough * 0.085 + (stone.a - 0.5) * 0.045;
    let border = select(0.083, 0.14, era > 3.5);
    let seam = 1.0 - smoothstep(0.0, 0.022 + aa, abs(paved_depth - border));
    let joint = abs(fract(grid * 2.0 + 0.5) - 0.5);
    let slab = 0.84 + 0.16 * smoothstep(0.0, 0.065 + aa, min(joint.x, joint.y));
    let stone_edge = vec3(0.47, 0.404, 0.31) * slab * (1.0 + grain * 0.55);
    var street = stone.rgb;
    var kerb = stone_edge;
    if era > 2.5 && era < 3.5 {
        // Brick belongs to the carriageway. Leave a quieter stone landing
        // in front of a doorway and turn the kerb into the landing.
        street = mix(kerb * 0.86, street, smoothstep(0.14, 0.70, traffic));
    }
    if era > 3.5 {
        kerb = vec3(0.42, 0.389, 0.341) * slab * (1.0 + grain * 0.45);
        // Only straight through streets get a broken centre line. Leave
        // the intersection itself, doorways and every farm lane clear.
        let along = select(grid.y, grid.x, axis > 0.0);
        let dash = smoothstep(0.15, 0.20, abs(fract(along * 1.25) - 0.5));
        let stripe = 1.0 - smoothstep(0.018, 0.048 + aa, across);
        street = mix(kerb, asphalt, smoothstep(0.14, 0.66, traffic));
        street = mix(street, vec3(0.79, 0.71, 0.52), stripe * dash * smoothstep(0.45, 0.96, abs(axis)));
    }
    street = mix(kerb, street, smoothstep(border - aa, border + aa, paved_depth));
    street *= (1.0 - seam * 0.24) * (0.77 + 0.23 * smoothstep(0.0, 0.056, paved_depth));
    var stone_alpha = smoothstep(-aa, aa, paved_depth);
    if era < 1.5 {
        // A narrow spine of sandstone set into earth. The chips stay put
        // as the camera moves, including where two stretches meet.
        let exposed = smoothstep(-aa, 0.069 + aa, depth - 0.064 + rough * 0.57);
        street = mix(soil * (0.94 + 0.11 * rut), stone.rgb, exposed);
        stone_alpha = smoothstep(-feather, feather, depth + 0.056 + rough * 0.82);
    }
    let alpha = mix(lane_alpha, stone_alpha, city);
    var color = vec4(mix(lane * lane_alpha, street * stone_alpha, city) / max(alpha, 0.0001), alpha);
@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
