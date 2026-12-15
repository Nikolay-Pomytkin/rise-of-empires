// A land layer (sand or grass): its texture times the vertex colour (the
// ground tint, and the biome's weight in alpha), faded out where the coast
// field says it gives way: sand to the water, grass to the sand. The field
// (one texel per tile, linearly filtered) is the land/water layout blurred
// over a few tiles, so the cut-off it draws is a smooth curve, not the
// tiles' staircase. The grass's edge wanders with smooth noise, so the strip
// of sand along a shore swells and narrows like a real beach.
//
// With the scenery setting on, two more things:
// - The texture is sampled a second time, turned and scaled, and the two
//   samples trade places in patches a few tiles across, so its repeat every
//   dozen tiles (and its ripples all running one way) stops showing.
// - Sand is darker in a band just above the waterline, which swells and
//   ebbs as the waves wash in.
import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import bevy_sprite_render::mesh2d::view_bindings::view;
@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

// (texture repeat in tiles, the map's half side in tiles, where the layer
// starts to show, where it is fully shown) in coast-field units.
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var ground: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var ground_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var coast: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var coast_sampler: sampler;
// (how far the cut-off wanders either way, in coast-field units; the size
// of its broad wander, in tiles; its fine raggedness; wave seconds for sand)
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var<uniform> wander: vec4<f32>;
// (1 with the scenery setting on, else 0; how much the waves wet this layer:
// 1 for sand, 0 for grass; lighting enabled; biome)
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var<uniform> look: vec4<f32>;

// The second sample's scale, and how big the patches are in which it shows,
// in tiles. It is also turned by about 37 degrees ([`turn`]).
const SECOND_SCALE: f32 = 0.77;
const PATCH_TILES: f32 = 7.0;
// How much darker wet sand is, and where the wet band ends inland (in
// coast-field units; the waterline is near 0.5).
const WET_DARKEN: f32 = 0.34;
const WET_REACH: f32 = 0.6;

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

// `p` turned by about 37 degrees.
fn turn(p: vec2<f32>) -> vec2<f32> {
    return vec2(0.799 * p.x - 0.602 * p.y, 0.602 * p.x + 0.799 * p.y);
}

// Match water.wesl. The crest reaches the sand on a whole cycle.
fn arrival(grid: vec2<f32>, banks: f32, t: f32) -> f32 {
    return t * (71.0/256.0) + 1.18*banks + dot(grid, vec2(0.046, -0.023));
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    // The terrain's uv is grid position over the texture's repeat.
    let grid = mesh.uv * params.x;
    // Both samples are taken whatever the setting, so they stay in uniform
    // control flow; with it off the second is simply not used.
    let first = textureSample(ground, ground_sampler, mesh.uv);
    let second = textureSample(ground, ground_sampler, turn(mesh.uv) * SECOND_SCALE + vec2(0.31, 0.17));
    let patches = value_noise(grid / PATCH_TILES + vec2(29.0, 7.0));
    // Mostly one sample or the other: an even mix of the two would look
    // washed out.
    let pick = smoothstep(0.4, 0.6, patches) * look.x;
    var color = mix(first, second, pick);
@if(VERTEX_COLORS)
    color = color * mesh.color;
    let side = 2.0 * params.y + 1.0;
    let field = textureSample(coast, coast_sampler, (grid + vec2(params.y + 0.5)) / side);
    let land = field.r;
    var wet = 0.0;
    var wash = 0.0;
    if look.x*look.y > 0.5 && land < 0.73 {
        let phase = arrival(grid,field.a,wander.w);
        wash = 0.023*sin(6.2831853*phase);
        // A thin skin of water darkens the beach. The higher wet mark
        // trails the crest while the water below it is drawing back.
        let lag = 0.016*sin(6.2831853*(phase-0.18));
        wet = 1.0-smoothstep(0.512,WET_REACH+lag,land);
        color = vec4(color.rgb * (1.0-WET_DARKEN*wet),color.a);
    }
    let broad = 0.7 * value_noise(grid / wander.y) + 0.3 * value_noise(grid / (wander.y * 0.37) + vec2(17.0, 5.0));
    let fine = value_noise(grid / 0.55 + vec2(3.0, 41.0));
    // Keep the colour anchored to the terrain in world space. Preserve
    // the texture's detail within a continuous range of wet and dry hues.
    if look.z > 0.5 && look.w < 0.5 {
        let shade = dot(color.rgb,vec3(0.24,0.66,0.10));
        let dry = smoothstep(0.26,0.74,0.58*broad+0.31*patches+0.11*fine);
        let blade = 1.0+0.155*(fine-0.5);
        let meadow = mix(vec3(0.46,1.015,0.48),vec3(1.08,1.28,0.38),dry);
        let bank = mix(vec3(0.78,0.86,0.94),vec3(1.025,1.0,0.93),fine);
        let natural = mix(shade*meadow*1.44*blade, color.rgb*bank, look.y);
        color = vec4(mix(color.rgb,natural,0.82),color.a);
    } else if look.z > 0.5 && look.w > 1.5 {
        // Windblown limestone over ochre. Keep the dune ridges, with paler
        // deposits near the high-water mark and warm darker hollows inland.
        let deposit = smoothstep(0.17,0.83,0.50*patches+0.37*broad+0.13*fine);
        let limestone = mix(vec3(0.88,0.95,1.08),vec3(1.0,1.28,1.53),deposit);
        let chalk = vec3(0.115,0.102,0.079)*(0.34+0.66*deposit);
        let dune = color.rgb*limestone+chalk;
        let strand = color.rgb*vec3(1.04,1.1,1.18)+0.06*(1.0-wet);
        color = vec4(mix(dune,strand,look.y),color.a);
    } else if look.z > 0.5 {
        // Blue hollows and a warmer crust in the open snow. The shoreline
        // keeps its darker wet edge where the snow thins to gravel.
        let drift = smoothstep(0.2,0.82,0.56*broad+0.31*patches+0.13*fine);
        let frost = mix(vec3(0.68,0.81,0.98),vec3(1.07,1.03,0.98),drift);
        let shore = mix(vec3(0.81,0.9,0.99),vec3(0.61,0.77,0.93),wet);
        color = vec4(color.rgb*mix(frost,shore,look.y),color.a);
    }
    let wash_edge = (fine-0.5)*0.037 + (broad-0.5)*0.032 + wash;
    let shift = (broad - 0.5) * 2.0 * wander.x + (fine - 0.5) * 2.0 * wander.z
              + look.x*look.y*wash_edge;
    color.a = color.a * smoothstep(params.z + shift, params.w + shift, land);
@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
