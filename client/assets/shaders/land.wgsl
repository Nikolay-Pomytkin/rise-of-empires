// A land layer (sand or grass): its texture times the vertex colour (the
// ground tint, and the biome's weight in alpha), faded out where the coast
// field says it gives way: sand to the water, grass to the sand. The field
// (one texel per tile, linearly filtered) is the land/water layout blurred
// over a few tiles, so the cut-off it draws is a smooth curve, not the
// tiles' staircase. The grass's edge wanders with smooth noise, so the strip
// of sand along a shore swells and narrows like a real beach.
#import bevy_sprite::{
    mesh2d_vertex_output::VertexOutput,
    mesh2d_view_bindings::view,
}

#ifdef TONEMAP_IN_SHADER
#import bevy_core_pipeline::tonemapping
#endif

// (texture repeat in tiles, the map's half side in tiles, where the layer
// starts to show, where it is fully shown) in coast-field units.
@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> params: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var ground: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var ground_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var coast: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var coast_sampler: sampler;
// (how far the cut-off wanders either way, in coast-field units; the size
// of its broad wander, in tiles; how far its fine raggedness reaches; unused)
@group(#{MATERIAL_BIND_GROUP}) @binding(5) var<uniform> wander: vec4<f32>;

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

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    var color = textureSample(ground, ground_sampler, mesh.uv);
#ifdef VERTEX_COLORS
    color = color * mesh.color;
#endif
    // The terrain's uv is grid position over the texture's repeat.
    let grid = mesh.uv * params.x;
    let side = 2.0 * params.y + 1.0;
    let land = textureSample(coast, coast_sampler, (grid + vec2(params.y + 0.5)) / side).r;
    let broad = 0.7 * value_noise(grid / wander.y) + 0.3 * value_noise(grid / (wander.y * 0.37) + vec2(17.0, 5.0));
    let fine = value_noise(grid / 0.55 + vec2(3.0, 41.0));
    let shift = (broad - 0.5) * 2.0 * wander.x + (fine - 0.5) * 2.0 * wander.z;
    color.a = color.a * smoothstep(params.z + shift, params.w + shift, land);
#ifdef TONEMAP_IN_SHADER
    color = tonemapping::tone_mapping(color, view.color_grading);
#endif
    return color;
}
