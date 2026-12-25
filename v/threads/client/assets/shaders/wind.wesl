import bevy_sprite_render::mesh2d::{
    functions as mesh_functions,
    vertex_input::{Vertex, decompress_vertex},
    vertex_output::VertexOutput,
    view_bindings::view
};
import bevy_sprite_render::sprite_mesh::functions::sample_final_color;
@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

// XY is displacement, Z is the change in light across a moving fold.
// Both are zero on rigid vertices, including the outline of each flag.
fn bend(at: vec2<f32>, p: vec2<f32>, flex: vec4<f32>, t: f32) -> vec3<f32> {
    if (flex.x <= 0.0) { return vec3(0.0); }
    let travel = dot(at, vec2(0.007, -0.0012));
    let gust = 0.5 + 0.29*sin(4.0*t - travel) + 0.17*sin(7.0*t - 1.75*travel);
    let local = dot(at, vec2(0.031, 0.071));
    if (flex.w < 0.0) {
        let bow = 2.9*gust + 0.56*sin(11.0*t - travel + local) - 0.65;
        let leaves = sin(21.0*t + local + 6.0*flex.y - 4.0*flex.z);
        return flex.x * vec3(bow + 0.35*leaves, 0.36*leaves - 0.08*bow*bow, 0.0);
    }
    // The wave travels from the pole to the fly, lagging near the hem.
    let wave = 33.0*t - 6.4*flex.y - 1.3*flex.z + local + 0.035*p.x;
    let ripple = 51.0*t - 10.0*flex.y + 2.5*flex.z - travel;
    let roll = vec2(0.30*sin(wave) + 0.09*sin(ripple), 0.84*cos(wave) + 0.22*cos(ripple));
    let light = 0.26*sin(wave) + 0.10*sin(ripple);
    return (0.54 + 0.46*gust) * vec3(flex.x * roll, flex.w * light);
}

@vertex
fn vertex(input: Vertex) -> VertexOutput {
    let i = input.instance_index;
    let v = decompress_vertex(input, i);
    let world = mesh_functions::get_world_from_local(i);
    let t = f32(mesh_functions::get_tag(i)) * (6.2831853 / 32000.0);
    let delta = bend(world[3].xy, v.position.xy, v.color, t);
    var out: VertexOutput;
    out.world_position = mesh_functions::mesh2d_position_local_to_world(
        world, vec4(v.position.xy + delta.xy, v.position.z, 1.0)
    );
    out.position = mesh_functions::mesh2d_position_world_to_clip(out.world_position);
    out.uv = v.uv;
    out.instance_index = i;
    out.color = vec4(1.0 + delta.z);
    return out;
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    var color = sample_final_color(mesh.uv, mesh.instance_index);
    color = vec4(color.rgb * mesh.color.x, color.a);
@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
