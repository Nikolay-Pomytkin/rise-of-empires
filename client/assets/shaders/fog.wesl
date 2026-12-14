// The fog of war over the map (`client/src/fog.rs`).
//
// The fog texture has one texel per tile, filtered linearly; its alpha is
// how deep the fog is there: 1 never seen, 0.5 explored but out of sight,
// 0 in sight, with soft values between.
//
// - Land never seen is dark, aged parchment, like the blank edge of an old
//   map: mottled, stained, with a fine grain. Its edge is ragged and singed
//   a little darker, as torn paper is, and it is drawn where explored
//   reaches one half (`fog.rs` shows a resource or a site from there on), so
//   what is shown on the map is never under the paper.
// - Land explored but out of sight is dimmed with a warm dark, as before
//   with black.
import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import bevy_sprite_render::mesh2d::view_bindings::view;
@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

// (tiles along a side of the fog texture, unused, unused, unused)
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var fog: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var fog_sampler: sampler;

// How dark explored land out of sight is, as before.
const DIM: f32 = 0.5;
// How far the parchment's edge wanders back into the unexplored (in units
// of the fog's depth between explored and never seen).
const RAGGED: f32 = 0.38;

// A hash of a lattice point, in [0, 1].
fn hash(p: vec2<i32>) -> f32 {
    var h = (u32(p.x) * 0x8da6b343u) ^ (u32(p.y) * 0xd8163841u);
    h = h ^ (h >> 13u);
    h = h * 0x5bd1e995u;
    h = h ^ (h >> 15u);
    return f32(h & 0xffffu) / 65535.0;
}

// Smooth value noise in [0, 1], one lattice cell per unit.
fn value_noise(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let f = p - cell;
    let t = f * f * (3.0 - 2.0 * f);
    let c = vec2<i32>(cell);
    let top = mix(hash(c), hash(c + vec2(1, 0)), t.x);
    let bottom = mix(hash(c + vec2(0, 1)), hash(c + vec2(1, 1)), t.x);
    return mix(top, bottom, t.y);
}

// sRGB colour to linear, as the shader's output is.
fn linear(c: vec3<f32>) -> vec3<f32> {
    return pow(c, vec3(2.2));
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let depth = textureSample(fog, fog_sampler, mesh.uv).a;
    // Grid position in tiles, for the paper's texture.
    let grid = mesh.uv * params.x;

    // The paper: broad stains, a mottle, and a fine grain.
    let stain = value_noise(grid / 9.0 + vec2(3.0, 17.0));
    let mottle = value_noise(grid / 2.2 + vec2(41.0, 5.0));
    let grain = value_noise(grid * 2.7);
    let tone = 0.55 * stain + 0.3 * mottle + 0.15 * grain;
    var paper = mix(linear(vec3(0.14, 0.11, 0.08)), linear(vec3(0.27, 0.22, 0.155)), tone);

    // How far into the unexplored the fog is: 0 at explored, 1 never seen.
    let unseen = clamp((depth - 0.5) * 2.0, 0.0, 1.0);
    // Its edge, ragged: noise holds it back into the unexplored by up to
    // RAGGED, never forward over explored land, and it is cut short so it
    // reads as the edge of a sheet rather than a haze.
    let tear = 0.67 * value_noise(grid / 1.6 + vec2(7.0, 29.0)) + 0.33 * value_noise(grid / 0.5);
    let sheet = smoothstep(0.5, 0.58, unseen - tear * RAGGED);
    // Singed darker along the edge.
    let singe = smoothstep(0.0, 0.35, sheet) * (1.0 - smoothstep(0.35, 1.0, sheet));
    paper = mix(paper, linear(vec3(0.07, 0.05, 0.035)), singe * 0.8);

    // Out of sight but explored: a warm dark, as deep as the old black.
    let dim = min(depth, DIM);
    let dark = linear(vec3(0.05, 0.04, 0.035));
    var color = vec4(mix(dark, paper, sheet), mix(dim, 1.0, sheet));
@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
