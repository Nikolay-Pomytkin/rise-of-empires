// The picture of the map, stretched over the window (`render::resolution`),
// and with the scenery setting on, graded (`render::scenery`): a little more
// saturation and contrast, highlights a touch warmer and shadows a touch
// cooler, and the corners of the view darkened a little (a vignette). With
// the setting off the picture is drawn as it is.
//
// Prototype lighting (`render::lighting`) reuses this pass. `light.x` is 0
// for off, and then the colour below is the whole result: no lamps, no
// twilight. 1 is a steady dusk and 2 is the day cycle. Lamps are world
// pixels `(x, y, height, intensity)`, at most `GRADE_LAMPS` of them; the pool sits
// `height` below the lamp, which is straight down the screen.
import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import bevy_sprite_render::mesh2d::view_bindings::view;
@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

// (1 to grade, else 0; unused; unused; unused)
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var picture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var picture_sampler: sampler;
// (mode, sun elevation sine, lamp gain, lamp count)
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> light: vec4<f32>;
// Keep the length in step with `scenery::GRADE_LAMPS`.
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<uniform> lamps: array<vec4<f32>, 64>;

const SATURATION: f32 = 1.07;
// Contrast about middle grey, in display (gamma) terms.
const CONTRAST: f32 = 1.06;
// Multiplied into the darkest and the brightest colours, blended between.
const SHADOW_TINT: vec3<f32> = vec3(0.985, 1.0, 1.025);
const HIGHLIGHT_TINT: vec3<f32> = vec3(1.03, 1.005, 0.965);
// How dark the view's corners get, and from how far out (1 is a corner).
const VIGNETTE: f32 = 0.28;
const VIGNETTE_FROM: f32 = 0.55;

fn luma_of(rgb: vec3<f32>) -> f32 {
    return dot(rgb, vec3(0.2126, 0.7152, 0.0722));
}

// Linear scene light. Retain deep indigo in the shadows and let the
// brightest roof ridges take the last of the warm sky.
fn dusk_tone(rgb: vec3<f32>) -> vec3<f32> {
    let value = luma_of(rgb);
    let sky = vec3(0.235, 0.324, 0.535);
    let rim = vec3(0.12, 0.056, 0.008) * smoothstep(0.16, 0.68, value);
    return rgb * (sky + rim) + vec3(0.003, 0.006, 0.014) + value * vec3(0.018, 0.035, 0.07);
}

fn cycle_tone(rgb: vec3<f32>, elev: f32) -> vec3<f32> {
    let night = rgb * vec3(0.082, 0.151, 0.316) + vec3(0.0016, 0.003, 0.009)
        + luma_of(rgb) * vec3(0.015, 0.034, 0.081);
    let dusk = mix(night, dusk_tone(rgb), smoothstep(-0.39, 0.0, elev));
    let noon = rgb * vec3(1.03, 1.005, 0.97);
    let golden = rgb * vec3(1.23, 0.755, 0.464) + vec3(0.009, 0.004, 0.005);
    let early = mix(dusk, golden, smoothstep(-0.05, 0.32, elev));
    return mix(early, noon, smoothstep(0.23, 0.8, elev));
}

// In world pixels, the point of emission is a few pixels across. The
// ground footprint of a round pool projects to a 2:1 ellipse.
fn add_lamps(world: vec2<f32>, gain: f32, count: u32, surface: vec3<f32>) -> vec3<f32> {
    if (gain <= 0.001 || count == 0u) {
        return vec3(0.0);
    }
    var add = vec3(0.0);
    for (var i = 0u; i < 64u; i = i + 1u) {
        if (i >= count) {
            break;
        }
        let lamp = lamps[i];
        let delta = world - lamp.xy;
        if (abs(delta.x) > 35.0 || delta.y > 35.0 || delta.y < -45.0) {
            continue;
        }
        let r2 = dot(delta, delta);
        let projected = (delta + vec2(0.0, lamp.z)) * vec2(1.0, 1.86);
        let pool = max(0.0, 1.0 - dot(projected, projected) / 1120.0);
        let glass = exp2(-r2 * 0.17);
        let glow = exp2(-r2 * 0.014);
        let shade = smoothstep(-13.0, -1.5, -delta.y);
        let scatter = exp2(-r2 * 0.004) * shade * (1.0 - smoothstep(625.0, 1156.0, r2));
        let bounced = surface * vec3(0.89, 0.42, 0.12) + vec3(0.068, 0.015, 0.002);
        add += lamp.w * (bounced * (0.69 * pool * pool + 1.19 * scatter)
            + vec3(0.25, 0.063, 0.009) * glow + vec3(1.12, 0.724, 0.255) * glass);
    }
    return add * gain;
}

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
    // Off: `light.x` is 0 and this is skipped, so the mix above is unchanged.
    if (light.x > 0.5) {
        var lit = color.rgb;
        if (light.x > 1.5) {
            lit = cycle_tone(lit, light.y);
        } else {
            lit = dusk_tone(lit);
        }
        let add = add_lamps(mesh.world_position.xy, light.z, u32(light.w + 0.5), color.rgb);
        lit = lit + add;
        color = vec4(min(max(lit, vec3(0.0)), vec3(1.35)), color.a);
    }
@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
