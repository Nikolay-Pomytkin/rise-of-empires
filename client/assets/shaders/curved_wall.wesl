// Smooth curved wall ribbon (`render/curved_walls.rs`): brick side strip,
// pale stone coping top strip, and soft ground shadow.
//
// Each textured strip overhangs its true long edges (`uv.y` in [0, 1]) by a
// small margin; the fragment shader computes exact 1-pixel edge coverage from
// `fwidth(uv.y)` so edges stay crisp under `Msaa::Off` at every zoom level.
// Texture sampling uses `textureSampleGrad` with unclamped derivatives so
// mip selection never pops inside the overhang fringe.
import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import bevy_sprite_render::mesh2d::view_bindings::view;
@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

// params.x: 0.0 = textured wall strip, 1.0 = soft ground shadow strip
// params.y: shadow peak alpha, params.z: upright masonry
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var strip: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var strip_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> tint: vec4<f32>;

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
@if(VERTEX_COLORS)
    let vcol = mesh.color * tint;
@else
    let vcol = tint;

    let px = max(length(vec2(dpdx(mesh.uv.y), dpdy(mesh.uv.y))), 0.0005);

    if params.x >= 0.5 {
        // Soft ground shadow strip: crisp along the wall base (uv.y = 0),
        // softening across the outer penumbra toward uv.y = 1.
        let base_cover = clamp(mesh.uv.y / px + 0.5, 0.0, 1.0);
        let tip_fade = 1.0 - smoothstep(0.32, 1.0, mesh.uv.y);
        let alpha = params.y * base_cover * tip_fade * vcol.a;
        var color = vec4(vec3(0.04, 0.06, 0.10), alpha);
@if(TONEMAP_IN_SHADER)
        color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
        color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
        color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
        return color;
    }

    let duv_dx = dpdx(mesh.uv);
    let duv_dy = dpdy(mesh.uv);
    let sample_uv = vec2(mesh.uv.x, clamp(mesh.uv.y, 0.0, 1.0));
    let texel = textureSampleGrad(strip, strip_sampler, sample_uv, duv_dx, duv_dy);

    let low = clamp(mesh.uv.y / px + 0.5, 0.0, 1.0);
    let high = clamp((1.0 - mesh.uv.y) / px + 0.5, 0.0, 1.0);
    let cover = max(low + high - 1.0, 0.0);

    // World-aligned courses continue through every bend. A projecting
    // coping and two heavier footing courses ground the wall at play zoom.
    let row = sample_uv.y * 8.0;
    let joint = fract(vec2(sample_uv.x * 7.0 + floor(row)*0.5, row));
    let seam = min(min(joint.x, 1.0-joint.x), min(joint.y, 1.0-joint.y));
    let resolve = 1.0-smoothstep(0.018,0.085,px);
    let mortar = 0.68+0.32*smoothstep(0.01,0.115,seam);
    let lip = 0.24*(1.0-smoothstep(0.0,0.19,joint.y));
    let face = mix(1.0, mortar+lip, resolve)
        * (0.52+0.48*smoothstep(0.02,0.17,sample_uv.y))
        * (1.0-0.42*smoothstep(0.71,1.0,sample_uv.y));
    let cap = 0.74 + 0.26*smoothstep(0.0,0.13,min(sample_uv.y,1.0-sample_uv.y));
    var color = vec4(texel.rgb * vcol.rgb * mix(cap,face,params.z), texel.a * vcol.a * cover);
@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
