import bevy_sprite_render::mesh2d::{
    functions::get_tag,
    vertex_output::VertexOutput,
    view_bindings::view
};
import bevy_sprite_render::sprite_mesh::functions::{sample_sprite_texture, get_final_color};
@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var cut: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var cut_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<uniform> field: vec4<f32>;

// A rough edge fixed to the stalks, so a paused field stays perfectly still.
fn tuft(at: vec2<f32>) -> f32 {
    let seed = fract(floor(at * 51.0) * vec2(0.1031, 0.11369));
    let n = seed + dot(seed, seed.yx + 19.19);
    return fract(n.x * n.y) - 0.5;
}

fn swaths(uv: vec2<f32>, progress: f32) -> f32 {
    // Back-project the diamond around the farm's ground anchor. Two sets
    // of rows run from the near fence to the shed, alternating direction.
    let p = (uv - field.xy) * field.zw;
    let plot = vec2(p.x - 2.0*p.y, -p.x - 2.0*p.y) + 0.46;
    let noise = tuft(plot);
    // A handful of stems at a time. Keep the wider arcs and the ragged
    // tips in field space, independent of the camera scale.
    let edge_offset = 0.038*noise + 0.012*sin(26.0*plot.x + 5.0*plot.y);
    let rows = clamp(plot.y + edge_offset, 0.0, 0.9999) * 8.0;
    let lane = floor(rows);
    let rank = lane % 4.0;
    let along = clamp(plot.x, 0.0, 1.0);
    let travel = select(along, 1.0-along, rank % 2.0 > 0.5);
    let stagger = 0.13 * floor(lane / 4.0);
    let edge = (rank + 0.81*travel + stagger + 0.1*noise + 0.035*sin(rows * 4.0)) * 0.24 + 0.024;
    return smoothstep(edge - 0.012, edge + 0.012, progress);
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let progress = f32(get_tag(mesh.instance_index)) / 65535.0;
    var grain = sample_sprite_texture(mesh.uv, mesh.instance_index);
    if progress > 0.0 {
        let stubble = textureSampleLevel(cut, cut_sampler, mesh.uv, 0.0);
        grain = mix(grain, stubble, swaths(mesh.uv, progress));
    }
    var color = get_final_color(grain, mesh.instance_index);
@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
