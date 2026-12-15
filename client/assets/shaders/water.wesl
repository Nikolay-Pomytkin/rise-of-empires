// Moving water: the ripple texture drawn twice, drifting different ways at
// different scales, so the ripples seem to roll and change; glints where
// both copies crest together; then the terrain's per-vertex colour (the
// biome's depth tint, and its fade at the coast).
//
// With the scenery setting on, surf: lines of foam roll in toward the shore
// through the last stretch of water before it (read from the coast field,
// the land/water layout blurred over a few tiles), broken up by the ripples
// and by noise so they come and go along the coast, and a thin froth stays
// where the water meets the sand.
import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import bevy_sprite_render::mesh2d::view_bindings::globals;
import bevy_sprite_render::mesh2d::view_bindings::view;
@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var ripples: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var ripples_sampler: sampler;
// (texture repeat in tiles, the map's half side in tiles, 1 with the scenery
// setting on else 0, lighting enabled)
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<uniform> params: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var coast: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var coast_sampler: sampler;

// The coast field's value where the surf begins out at sea, and at the
// waterline (sand starts to show at 0.44 and covers the water by 0.56).
const SURF_FROM: f32 = 0.22;
const SHORE: f32 = 0.5;
// Lines of surf across the band, and how fast they come in.
const SURF_LINES: f32 = 3.0;
const SURF_SPEED: f32 = 0.35;
const FOAM: vec3<f32> = vec3(0.94, 0.97, 0.96);

// A hash of a lattice point, in [0, 1].
fn hash(p: vec2<i32>) -> f32 {
    var h = (u32(p.x) * 0x8da6b343u) ^ (u32(p.y) * 0xd8163841u);
    h = h ^ (h >> 13u);
    h = h * 0x5bd1e995u;
    h = h ^ (h >> 15u);
    return f32(h & 0xffffu) / 65535.0;
}

// Smooth value noise in [0, 1], one lattice cell per unit.
fn value_noise(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let f = p - cell;
    let t = f * f * (3.0 - 2.0 * f);
    let c = vec2<i32>(cell);
    let top = mix(hash(c), hash(c + vec2(1, 0)), t.x);
    let bottom = mix(hash(c + vec2(0, 1)), hash(c + vec2(1, 1)), t.x);
    return mix(top, bottom, t.y);
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let t = globals.time;
    let a = textureSample(ripples, ripples_sampler, mesh.uv + vec2(t * 0.0045, t * 0.003));
    let b = textureSample(ripples, ripples_sampler, mesh.uv * 1.37 + vec2(-t * 0.0035, t * 0.005));
    var color = vec4((a.rgb + b.rgb) * 0.5, 1.0);
    // Sun glints: only where both crests meet, so they come and go.
    let crest = min(a.r, b.r);
    color = vec4(color.rgb + vec3(0.35) * smoothstep(0.94, 0.995, crest), 1.0);
@if(VERTEX_COLORS)
    color = color * mesh.color;

    // The terrain's uv is grid position over the texture's repeat.
    let grid = mesh.uv * params.x;
    let side = 2.0 * params.y + 1.0;
    let land = textureSample(coast, coast_sampler, (grid + vec2(params.y + 0.5)) / side).r;
    // 0 out at sea where the surf begins, 1 at the waterline.
    let near = clamp((land - SURF_FROM) / (SHORE - SURF_FROM), 0.0, 1.0);
    // Lines of surf: crests that move toward the shore. Noise shifts them
    // along the coast so they don't run as rings round an island.
    let wobble = value_noise(grid / 4.0 + vec2(11.0, 3.0));
    let phase = fract(near * SURF_LINES - t * SURF_SPEED + wobble * 1.7);
    let line = smoothstep(0.82, 0.93, phase) * (1.0 - smoothstep(0.93, 1.0, phase));
    // Strongest close in, and broken into lengths that come and go.
    let lengths = smoothstep(0.35, 0.7, value_noise(grid / 2.5 + vec2(t * 0.05, 5.0)));
    let rolling = line * near * near * lengths * smoothstep(0.35, 0.75, (a.r + b.r) * 0.5);
    // Froth at the waterline itself, which never quite goes.
    let froth = smoothstep(0.38, 0.46, land) * (0.55 + 0.45 * b.r);
    var foam = clamp(max(rolling * 0.8, froth * 0.75), 0.0, 1.0) * params.z;
    if params.w > 0.5 {
        // The shoals and dark channels stay fixed to the seabed. Moving
        // ripples and intermittent sun glints remain independent above them.
        let contour = smoothstep(0.08,0.84,mesh.color.g+0.3*(wobble-0.5));
        let shoal = max(contour,smoothstep(0.0,0.36,land+0.18*(wobble-0.5)));
        let bed = mix(vec3(0.80,0.96,0.91),vec3(1.08,1.12,0.92),wobble);
        let palette = color.rgb*mix(vec3(0.52,1.01,0.86),vec3(0.64,0.49,0.58),shoal);
        let sea = palette*bed + vec3(0.009,0.021,0.033);
        let sparkle = smoothstep(0.77,0.96,crest)*smoothstep(0.34,0.69,wobble);
        // A broken edge to the foam. Calm stretches expose the wet sand.
        let broken = smoothstep(0.36,0.85,0.35*a.r+0.3*b.r+0.35*lengths);
        foam = froth*(0.18+0.68*broken)*params.z;
        // Short swashes, broken up at a smaller scale than the dune or
        // seabed noise. Keep the extra work inside the surf band.
        var lip = 0.0;
        if near > 0.0 && params.z > 0.5 {
            let chop = value_noise(grid*2.35 + vec2(0.23*t,-0.16*t));
            let run = fract(phase + 0.38*chop + (a.r-b.r)*0.17);
            let curl = smoothstep(0.46,0.84,run)*(1.0-smoothstep(0.84,1.0,run));
            lip = curl*near*broken*smoothstep(0.34,0.77,chop);
            foam = min(1.0,foam*(0.50+0.73*chop));
        }
        let ripple = (a.r+b.r-1.0)*0.086;
        color = vec4(sea*(1.0+ripple)+vec3(0.38,0.37,0.29)*sparkle+lip*vec3(0.22),color.a);
    }
    color = vec4(mix(color.rgb, FOAM, foam), color.a);
@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
