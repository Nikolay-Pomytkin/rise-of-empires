import bevy_sprite_render::mesh2d::{
    functions as mesh_functions,
    vertex_input::{Vertex, decompress_vertex},
    vertex_output::VertexOutput
};

// The same broad gust crosses the street from left to right. Shorter
// ripples travel along each flag, with a little lag towards the hem.
fn bend(at: vec2<f32>, p: vec2<f32>, flex: vec4<f32>, t: f32) -> vec2<f32> {
    if (flex.x <= 0.0) { return vec2(0.0); }
    let travel = dot(at, vec2(0.007, -0.0012));
    let gust = 0.5 + 0.29*sin(4.0*t - travel) + 0.17*sin(7.0*t - 1.75*travel);
    let local = dot(at, vec2(0.031, 0.071));
    if (flex.w < 0.0) {
        let bow = 2.9*gust + 0.56*sin(11.0*t - travel + local) - 0.65;
        let leaves = sin(21.0*t + local + 6.0*flex.y - 4.0*flex.z);
        return flex.x * vec2(bow + 0.35*leaves, 0.36*leaves - 0.08*bow*bow);
    }
    let wave = 37.0*t - 5.8*flex.y - 1.3*flex.z + local + 0.07*p.x;
    let ripple = 55.0*t - 8.0*flex.y + 2.5*flex.z - travel;
    let roll = vec2(0.69*sin(wave) + 0.28*sin(ripple), 1.5*cos(wave) + 0.44*cos(ripple));
    return flex.x * (vec2(gust, 0.0) + (0.55 + 0.62*gust)*roll);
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
        world, vec4(v.position.xy + delta, v.position.z, 1.0)
    );
    out.position = mesh_functions::mesh2d_position_world_to_clip(out.world_position);
    out.uv = v.uv;
    out.instance_index = i;
    out.color = vec4(1.0);
    return out;
}
