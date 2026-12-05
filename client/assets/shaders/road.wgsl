// A road: its texture times the vertex tint, cut to the road's shape. Each
// vertex carries in its alpha how far inside the road's edge it is (signed,
// see `render/roads.rs`); interpolated across the mesh and cut per pixel,
// that draws the edge, a shoulder just inside it and a line just outside,
// where the grass meets the road. An era's edge may be soft (fading over a
// width) and ragged (moved in and out by the noise in the texture's alpha),
// as a track worn into the ground is; or sharp, as a paved one is.
#import bevy_sprite::{
    mesh2d_vertex_output::VertexOutput,
    mesh2d_view_bindings::view,
}

#ifdef TONEMAP_IN_SHADER
#import bevy_core_pipeline::tonemapping
#endif

// (how far the signed distance reaches either way, in tiles; the shoulder's
// width, in tiles; how much darker it is; how strong the line outside is)
@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> look: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var ground: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var ground_sampler: sampler;
// (how far either side of the edge it fades, in tiles, 0 for a sharp edge;
// how far the texture's alpha moves the edge in or out, in tiles; unused;
// unused)
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var<uniform> edge: vec4<f32>;

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(ground, ground_sampler, mesh.uv);
    // The edge moves in and out with the texture's alpha (0.5: not at all).
    let ragged = (texel.a - 0.5) * 2.0 * edge.y;
#ifdef VERTEX_COLORS
    let tint = mesh.color.rgb;
    let inside = (mesh.color.a - 0.5) * 2.0 * look.x + ragged;
#else
    let tint = vec3(1.0);
    let inside = 1.0;
#endif
    // A pixel's worth of distance, so a sharp edge is sharp at any zoom,
    // and a soft one never sharper.
    let aa = max(fwidth(inside), 0.0005);
    let soft = max(edge.x, aa);
    let on_road = smoothstep(-soft, soft, inside);
    let shoulder = 1.0 - smoothstep(look.y * 0.25, look.y, inside);
    let road = texel.rgb * tint * (1.0 - look.z * shoulder);
    let line = (1.0 - smoothstep(0.0, 0.05 + soft, -inside)) * look.w;
    let edge_colour = vec3(0.12, 0.095, 0.065);
    let alpha = on_road + (1.0 - on_road) * line;
    var color = vec4(mix(edge_colour, road, on_road / max(alpha, 0.0001)), alpha);
#ifdef TONEMAP_IN_SHADER
    color = tonemapping::tone_mapping(color, view.color_grading);
#endif
    return color;
}
