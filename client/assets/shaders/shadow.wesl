// A tapered ground shadow (`render::lighting`). UV.x is -1..1 across the
// quad and UV.y is 0 at the base, 1 at the tip. The mesh is shared; this
// only softens it. `params.x` is how dark it is.
import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import bevy_sprite_render::mesh2d::view_bindings::view;
@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: vec4<f32>;

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let across = 1.0 - smoothstep(0.42, 1.05, abs(mesh.uv.x));
    let along = 1.0 - smoothstep(0.18, 1.0, mesh.uv.y);
    let alpha = across * along * clamp(params.x, 0.0, 1.0);
    // Blue-violet, not a black decal: the ground stays readable through it.
    var color = vec4(vec3(0.07, 0.06, 0.11), alpha);
@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
