// Moving water: the ripple texture drawn twice, drifting different ways at
// different scales, so the ripples seem to roll and change; glints where
// both copies crest together; then the terrain's per-vertex colour (the
// biome's depth tint, and its fade at the coast).
#import bevy_sprite::{
    mesh2d_vertex_output::VertexOutput,
    mesh2d_view_bindings::{globals, view},
}

#ifdef TONEMAP_IN_SHADER
#import bevy_core_pipeline::tonemapping
#endif

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var ripples: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var ripples_sampler: sampler;

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let t = globals.time;
    let a = textureSample(ripples, ripples_sampler, mesh.uv + vec2(t * 0.0045, t * 0.003));
    let b = textureSample(ripples, ripples_sampler, mesh.uv * 1.37 + vec2(-t * 0.0035, t * 0.005));
    var color = vec4((a.rgb + b.rgb) * 0.5, 1.0);
    // Sun glints: only where both crests meet, so they come and go.
    let crest = min(a.r, b.r);
    color = vec4(color.rgb + vec3(0.35) * smoothstep(0.94, 0.995, crest), 1.0);
#ifdef VERTEX_COLORS
    color = color * mesh.color;
#endif
#ifdef TONEMAP_IN_SHADER
    color = tonemapping::tone_mapping(color, view.color_grading);
#endif
    return color;
}
