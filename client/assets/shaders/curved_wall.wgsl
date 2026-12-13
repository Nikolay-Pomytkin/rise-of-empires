// Smooth curved wall ribbon (`render/curved_walls.rs`): brick side strip,
// pale stone coping top strip, and soft ground shadow.
//
// Each textured strip overhangs its true long edges (`uv.y` in [0, 1]) by a
// small margin; the fragment shader computes exact 1-pixel edge coverage from
// `fwidth(uv.y)` so edges stay crisp under `Msaa::Off` at every zoom level.
// Texture sampling uses `textureSampleGrad` with unclamped derivatives so
// mip selection never pops inside the overhang fringe.
#import bevy_sprite::{
    mesh2d_vertex_output::VertexOutput,
    mesh2d_view_bindings::view,
}

#ifdef TONEMAP_IN_SHADER
#import bevy_core_pipeline::tonemapping
#endif

// params.x: 0.0 = textured wall strip, 1.0 = soft ground shadow strip
// params.y: shadow peak alpha (for shadow mode)
@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> params: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var strip: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var strip_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var<uniform> tint: vec4<f32>;

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
#ifdef VERTEX_COLORS
    let vcol = mesh.color * tint;
#else
    let vcol = tint;
#endif

    let px = max(length(vec2(dpdx(mesh.uv.y), dpdy(mesh.uv.y))), 0.0005);

    if params.x >= 0.5 {
        // Soft ground shadow strip: crisp along the wall base (uv.y = 0),
        // softening across the outer penumbra toward uv.y = 1.
        let base_cover = clamp(mesh.uv.y / px + 0.5, 0.0, 1.0);
        let tip_fade = 1.0 - smoothstep(0.75, 1.0, mesh.uv.y);
        let alpha = params.y * base_cover * tip_fade * vcol.a;
        var color = vec4(vec3(0.04, 0.06, 0.10), alpha);
#ifdef TONEMAP_IN_SHADER
        color = tonemapping::tone_mapping(color, view.color_grading);
#endif
        return color;
    }

    let duv_dx = dpdx(mesh.uv);
    let duv_dy = dpdy(mesh.uv);
    let sample_uv = vec2(mesh.uv.x, clamp(mesh.uv.y, 0.0, 1.0));
    let texel = textureSampleGrad(strip, strip_sampler, sample_uv, duv_dx, duv_dy);

    let low = clamp(mesh.uv.y / px + 0.5, 0.0, 1.0);
    let high = clamp((1.0 - mesh.uv.y) / px + 0.5, 0.0, 1.0);
    let cover = max(low + high - 1.0, 0.0);

    var color = vec4(texel.rgb * vcol.rgb, texel.a * vcol.a * cover);
#ifdef TONEMAP_IN_SHADER
    color = tonemapping::tone_mapping(color, view.color_grading);
#endif
    return color;
}
