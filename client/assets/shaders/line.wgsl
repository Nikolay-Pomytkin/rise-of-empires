// A line drawn as a ribbon of quads (`render/lines.rs`). A vertex's UV says
// where it is across the line (x) and along its quad (y): -1 and 1 are the
// line's true edges, and the mesh reaches a little past them. The edge is
// cut here, per pixel and a pixel wide, so a line is smooth at any zoom
// though the camera takes one sample a pixel.
#import bevy_sprite::{
    mesh2d_vertex_output::VertexOutput,
    mesh2d_view_bindings::view,
}

#ifdef TONEMAP_IN_SHADER
#import bevy_core_pipeline::tonemapping
#endif

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> tint: vec4<f32>;

// How much of this pixel lies between -1 and 1 of `t`.
fn covered(t: f32) -> f32 {
    let pixel = max(length(vec2(dpdx(t), dpdy(t))), 0.00001);
    let low = clamp((t + 1.0) / pixel + 0.5, 0.0, 1.0);
    let high = clamp((1.0 - t) / pixel + 0.5, 0.0, 1.0);
    return max(low + high - 1.0, 0.0);
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
#ifdef VERTEX_COLORS
    var color = mesh.color * tint;
#else
    var color = tint;
#endif
    color.a *= covered(mesh.uv.x) * covered(mesh.uv.y);
#ifdef TONEMAP_IN_SHADER
    color = tonemapping::tone_mapping(color, view.color_grading);
#endif
    return color;
}
