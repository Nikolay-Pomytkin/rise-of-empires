// The picture of the map, stretched over the window (`render::resolution`),
// and with the scenery setting on, graded (`render::scenery`): a little more
// saturation and contrast, highlights a touch warmer and shadows a touch
// cooler, and the corners of the view darkened a little (a vignette). With
// the setting off the picture is drawn as it is.
import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import bevy_sprite_render::mesh2d::view_bindings::view;
@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

// (scenery, hour, lighting enabled, unused)
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var picture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var picture_sampler: sampler;

const SATURATION: f32 = 1.075;
// Contrast about middle grey, in display (gamma) terms.
const CONTRAST: f32 = 1.06;
// Multiplied into the darkest and the brightest colours, blended between.
const SHADOW_TINT: vec3<f32> = vec3(0.985, 1.0, 1.025);
const HIGHLIGHT_TINT: vec3<f32> = vec3(1.03, 1.005, 0.965);
// How dark the view's corners get, and from how far out (1 is a corner).
const VIGNETTE: f32 = 0.28;
const VIGNETTE_FROM: f32 = 0.55;

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let sampled = textureSample(picture, picture_sampler, mesh.uv);
    var rgb = max(sampled.rgb, vec3(0.0));

    let luma = dot(rgb, vec3(0.2126, 0.7152, 0.0722));
    var graded = luma + (rgb - luma) * SATURATION;
    graded = max(graded, vec3(0.0));
    // Contrast is judged by eye, so in gamma terms rather than linear ones.
    var display = pow(graded, vec3(1.0 / 2.2));
    display = clamp(0.5 + (display - 0.5) * CONTRAST, vec3(0.0), vec3(1.0));
    graded = pow(display, vec3(2.2));
    graded = graded * mix(SHADOW_TINT, HIGHLIGHT_TINT, smoothstep(0.02, 0.5, luma));

    // The vignette keeps the window's shape: round on a square window,
    // wider on a wide one.
    let size = vec2<f32>(textureDimensions(picture));
    let aspect = size.x / max(size.y, 1.0);
    let from_centre = (mesh.uv - 0.5) * vec2(aspect, 1.0);
    let r = length(from_centre) / length(vec2(aspect, 1.0) * 0.5);
    graded = graded * (1.0 - VIGNETTE * smoothstep(VIGNETTE_FROM, 1.05, r));

    var color = vec4(mix(rgb, graded, params.x), sampled.a);
    if params.z > 0.5 {
        // World lighting only. The command panel is composed later by egui.
        let altitude = 12.0-abs(params.y-12.0);
        let daylight = smoothstep(4.50,8.5,altitude);
        let twilight = smoothstep(4.0,6.3,altitude)*(1.0-smoothstep(6.3,11.8,altitude));
        let night = 1.0-daylight;
        let warmth = twilight * mix(0.68,1.0,smoothstep(6.0,17.0,params.y));
        let key = mix(vec3(0.135,0.222,0.403),vec3(1.07,1.015,0.936),daylight)
                  + vec3(0.49,0.018,-0.235)*warmth;
        // Cool indirect light in the darks, softer contrast on a noon field.
        let skylight = vec3(0.005,0.009,0.015)*(1.0+0.5*night);
        let lift = skylight*(1.0-smoothstep(0.015,0.26,luma))*night;
        // Apply daylight to the scenery grade. It already includes the vignette.
        var lit = color.rgb*key + lift;
        // Coverage comes from the actual player markings and lit surfaces.
        // A red tile and a red tunic can now receive different night light.
        let visible = clamp(1.0-sampled.a,0.0,1.0);
        let reserve = visible*(1.0-0.47*night);
        lit = mix(lit, color.rgb, reserve*max(night,0.64*warmth));
        let lens = 1.0 - (1.0-params.x)*0.115*smoothstep(0.58,1.06,r);
        color = vec4(max(lit,vec3(0.0))*lens,1.0);
    }
@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
