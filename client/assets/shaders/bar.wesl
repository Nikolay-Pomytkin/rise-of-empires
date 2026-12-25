// Health bars (render::health_bar). All tracks share a material, and all
// fills another: an instance's scale is its size in world px, and its tag
// says which of the tints it has.
import bevy_sprite_render::mesh2d::{
    functions as mesh_functions,
    vertex_input::{Vertex, decompress_vertex},
    view_bindings::view
};
@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

struct Bars {
    // Linear.
    tints: array<vec4<f32>, 3>,
    // How much of the pill its ends take, across and down.
    edge: f32,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> bars: Bars;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var pill: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var pill_sampler: sampler;

struct Part {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    // How many times longer than tall.
    @location(1) @interpolate(flat) stretch: f32,
    @location(2) @interpolate(flat) tint: vec4<f32>,
}

@vertex
fn vertex(input: Vertex) -> Part {
    let i = input.instance_index;
    let v = decompress_vertex(input, i);
    let world_from_local = mesh_functions::get_world_from_local(i);
    let world = mesh_functions::mesh2d_position_local_to_world(
        world_from_local,
        vec4<f32>(v.position, 1.0)
    );
    var out: Part;
    out.position = mesh_functions::mesh2d_position_world_to_clip(world);
    out.uv = v.uv;
    out.stretch = world_from_local[0].x / world_from_local[1].y;
    out.tint = bars.tints[mesh_functions::get_tag(i)];
    return out;
}

// Where in the pill a point `at` along a side lies, from 0 to 1. The side is
// drawn `stretch` times as long as the pill: its ends keep their shape, and
// the middle gives.
fn sliced(at: f32, stretch: f32) -> f32 {
    let end = bars.edge / stretch;
    if at < end {
        return at * stretch;
    }
    if at > 1.0 - end {
        return 1.0 - (1.0 - at) * stretch;
    }
    return (at - end) / (1.0 - end - end) * (1.0 - bars.edge - bars.edge) + bars.edge;
}

@fragment
fn fragment(in: Part) -> @location(0) vec4<f32> {
    let at = vec2<f32>(sliced(in.uv.x, in.stretch), sliced(in.uv.y, 1.0));
    var color = textureSample(pill, pill_sampler, at) * in.tint;
@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
