// A land layer (sand or grass): its texture times the vertex colour (the
// ground tint, and the biome's weight in alpha), faded out where the coast
// field says it gives way: sand to the water, grass to the sand. The field
// (one texel per tile, linearly filtered) is the land/water layout blurred
// over a few tiles, so the cut-off it draws is a smooth curve, not the
// tiles' staircase.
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
    color.a = color.a * smoothstep(params.z, params.w, land);
#ifdef TONEMAP_IN_SHADER
    color = tonemapping::tone_mapping(color, view.color_grading);
#endif
    return color;
}
