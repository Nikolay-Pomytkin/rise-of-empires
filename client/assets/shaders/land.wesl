// A land layer (sand or grass) with the biome's weight in vertex alpha.
// The coast field fades sand into water and grass into sand. The field
// (one texel per tile, linearly filtered) is the land/water layout blurred
// over a few tiles, so the cut-off it draws is a smooth curve, not the
// tiles' staircase. The grass's edge wanders with smooth noise, so the strip
// of sand along a shore swells and narrows like a real beach.
//
// With the scenery setting on, two more things:
// - The texture is sampled a second time, turned and scaled, and the two
//   samples trade places in patches a few tiles across, so its repeat every
//   dozen tiles (and its ripples all running one way) stops showing.
// - Sand is darker in a band just above the waterline, which swells and
//   ebbs as the waves wash in.
import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import bevy_sprite_render::mesh2d::view_bindings::view;
@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

// (texture repeat in tiles, the map's half side in tiles, where the layer
// starts to show, where it is fully shown) in coast-field units.
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var ground: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var ground_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var coast: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var coast_sampler: sampler;
// (how far the cut-off wanders either way, in coast-field units; the size
// of its broad wander, in tiles; its fine raggedness; wave seconds for sand)
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var<uniform> wander: vec4<f32>;
// (1 with the scenery setting on, else 0; how much the waves wet this layer:
// 1 for sand, 0 for grass; lighting enabled; biome or -1 for a stand-in)
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var<uniform> look: vec4<f32>;
// Riverbank influence, shared with the water pass.
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var currents: texture_2d<f32>;

// The second sample's scale, and how big the patches are in which it shows,
// in tiles. It is also turned by about 37 degrees ([`turn`]).
const SECOND_SCALE: f32 = 0.77;
const PATCH_TILES: f32 = 7.0;
// How much darker wet sand is, and where the wet band ends inland (in
// coast-field units; the waterline is near 0.5).
const WET_DARKEN: f32 = 0.34;
const WET_REACH: f32 = 0.6;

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

// `p` turned by about 37 degrees.
fn turn(p: vec2<f32>) -> vec2<f32> {
    return vec2(0.799 * p.x - 0.602 * p.y, 0.602 * p.x + 0.799 * p.y);
}

// Match water.wesl. The crest reaches the sand on a whole cycle.
fn arrival(grid: vec2<f32>, banks: f32, t: f32) -> f32 {
    return t * (71.0/256.0) + 1.18*banks + dot(grid, vec2(0.046, -0.023));
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    // The terrain's uv is grid position over the texture's repeat.
    let grid = mesh.uv * params.x;
    // Both samples are taken whatever the setting, so they stay in uniform
    // control flow; with it off the second is simply not used.
    let first = textureSample(ground, ground_sampler, mesh.uv);
    let second = textureSample(ground, ground_sampler, turn(mesh.uv) * SECOND_SCALE + vec2(0.31, 0.17));
    let patches = value_noise(grid / PATCH_TILES + vec2(29.0, 7.0));
    // Mostly one sample or the other: an even mix of the two would look
    // washed out.
    let pick = smoothstep(0.4, 0.6, patches) * look.x;
    let surface = mix(first, second, pick);
    var vertex = vec4(1.0);
@if(VERTEX_COLORS)
    vertex = mesh.color;
    var color = surface * vertex;
    let side = 2.0 * params.y + 1.0;
    let tile_uv = (grid + vec2(params.y + 0.5)) / side;
    let field = textureSample(coast, coast_sampler, tile_uv);
    let land = field.r;
    var river = 0.;
    if textureDimensions(currents).x > 1u && land < 1. {
        river = textureSampleLevel(currents, coast_sampler, tile_uv, 0.).a;
    }
    var wet = 0.0;
    var wash = 0.0;
    if look.x*look.y > 0.5 && land < 0.73 {
        let phase = arrival(grid,field.a,wander.w);
        wash = 0.023*sin(6.2831853*phase)*(1.-river);
        // A thin skin of water darkens the beach. The higher wet mark
        // trails the crest while the water below it is drawing back.
        let lag = 0.016*sin(6.2831853*(phase-0.18))*(1.-river);
        wet = 1.0-smoothstep(0.512,WET_REACH+lag,land);
        color = vec4(color.rgb * (1.0-WET_DARKEN*wet),color.a);
    }
    let broad = 0.7 * value_noise(grid / wander.y) + 0.3 * value_noise(grid / (wander.y * 0.37) + vec2(17.0, 5.0));
    let fine = value_noise(grid / 0.55 + vec2(3.0, 41.0));
    // Temperate and winter grass stores forest proximity, brightness
    // and rock proximity in vertex RGB. Sand, dunes and stand-ins use tint.
    if look.y == 0.0 && look.w == 1.0 {
        // First thaw. Ground RGB encodes drift relief, cover and grain.
        // Set the melt line in world space, away from the texture repeat.
        let bowl = value_noise((grid + vec2(19., -4.)) / 11.);
        let drift = mix(first, second, (0.23 + pick * 0.51) * look.x);
        let grain = mix(first.b, second.b, 0.24 * look.x);
        let rock = smoothstep(0.05, 0.94, vertex.b + (fine-0.5)*0.21 + (drift.g-0.5)*0.44);
        let woods = smoothstep(0.035, 0.98, vertex.r);
        let lee = 0.50 + (broad-0.50)*0.29 + (patches-0.50)*0.21 + (bowl-0.5)*0.20
                + (drift.r-0.5)*0.69 - 0.18*rock - 0.16*woods;
        let ice = mix(vec3(0.42,0.55,0.731), vec3(0.878,0.902,0.931), smoothstep(0.015,0.987,lee));
        let crust = ice * (0.93 + 0.07*vertex.g + 0.089*(grain-0.5));

        // Exposed meadow gives way to scree near peaks, with a narrow
        // band of wet ground where either meets the remaining snow.
        let depth = 0.45*(broad-0.5) + 0.25*(patches-0.5) + 0.58*(bowl-0.5)
                  + 0.255*(drift.g-0.5) + 0.07*(fine-0.5) + 0.038*(grain-0.5)
                  - 0.028*rock - 0.19*woods;
        let thaw = -0.165;
        let cover = smoothstep(thaw-0.022, thaw+0.05, depth);
        let turf = mix(vec3(0.097,0.079,0.043), vec3(0.475,0.36,0.169), grain);
        let shale = mix(vec3(0.071,0.088,0.114), vec3(0.38,0.36,0.34), grain);
        let silt = mix(turf, shale, min(1.,rock*1.5)) * (0.81 + 0.43*fine);
        let seam = smoothstep(thaw-0.064, thaw-0.01, depth);
        let ground = mix(silt, silt*vec3(0.56,0.60,0.69) + vec3(0.015,0.02,0.040), seam);
        let snowfield = mix(ground, crust, cover);
        let shadow = (1.-woods*0.30-rock*0.19) * mix(vec3(1.), vec3(0.82,0.91,1.), woods);
        color = vec4(snowfield * shadow, color.a);
    } else if look.y == 0.0 && look.w == 0.0 {
        var grass = surface.rgb * vertex.g;
        if look.z > 0.5 {
            let shade = dot(grass,vec3(0.24,0.66,0.10));
            let dry = smoothstep(0.26,0.74,0.58*broad+0.31*patches+0.11*fine);
            let blade = 1.0+0.155*(fine-0.5);
            let meadow = mix(vec3(0.46,1.015,0.48),vec3(1.08,1.28,0.38),dry);
            grass = mix(grass, shade*meadow*1.44*blade, 0.82);
        }
        let tone = dot(grass, vec3(0.24,0.66,0.10));
        let turf = grass*vec3(1.12,1.11,0.96) + tone*vec3(0.08,0.044,0.033);
        let sward = smoothstep(0.21,0.8,0.36*broad+0.51*patches+0.13*fine);
        let tint = mix(vec3(0.86,0.96,1.04), vec3(1.31,1.17,0.88), sward);
        let edge = (broad-0.5)*0.31 + (fine-0.5)*0.23;
        let woods = smoothstep(0.04,1.,vertex.r+edge);
        let shadow = mix(vec3(1.),vec3(0.48,0.67,0.56),woods);
        let dry = smoothstep(0.15,0.89,vertex.b+edge);
        var base = mix(turf*tint, turf*vec3(1.44,1.14,0.87), dry);
        if vertex.b > 0.0 {
            let grit = value_noise(grid / 0.084 + vec2(11.,21.));
            let stones = smoothstep(0.55,1.09,vertex.b+1.55*edge+0.36*(grit-0.5)+0.33*(first.g-second.g));
            let shale = (0.49+0.36*fine+0.60*grit)*vec3(0.126,0.121,0.084)*(0.66+3.6*tone);
            base = mix(base, shale, stones*0.86);
        }
        color = vec4(base * shadow, color.a);
    } else if look.z > 0.5 && look.w == 0.0 {
        let bank = mix(vec3(0.78,0.86,0.94),vec3(1.025,1.0,0.93),fine);
        color = vec4(mix(color.rgb, color.rgb*bank, 0.82), color.a);
    } else if look.z > 0.5 && look.w == 2.0 {
        // Windblown limestone over ochre. Keep the dune ridges, with paler
        // deposits near the high-water mark and warm darker hollows inland.
        let deposit = smoothstep(0.17,0.83,0.50*patches+0.37*broad+0.13*fine);
        let limestone = mix(vec3(0.88,0.95,1.08),vec3(1.0,1.28,1.53),deposit);
        let chalk = vec3(0.115,0.102,0.079)*(0.34+0.66*deposit);
        let dune = color.rgb*limestone+chalk;
        let strand = color.rgb*vec3(1.04,1.1,1.18)+0.06*(1.0-wet);
        color = vec4(mix(dune,strand,look.y),color.a);
    } else if look.z > 0.5 && look.w == 1.0 {
        let shore = mix(vec3(0.81,0.9,0.99),vec3(0.61,0.77,0.93),wet);
        color = vec4(color.rgb * shore, color.a);
    }
    if river > 0. {
        // Broken ribbons of gravel between damp soil and the water.
        // The tide dies away upstream. Only the meadow edge wanders.
        let bars = smoothstep(0.29,0.78,field.a*0.48+fine*0.23+patches*0.29);
        let margin = river * (1.-smoothstep(0.66,0.99,land+0.08*(fine-0.5)));
        if look.y > 0.5 {
            let grain = value_noise(grid * 5.6) - 0.5;
            let grit = clamp(surface.r*0.8+0.38*fine+0.47*grain,0.,1.);
            let silt = mix(vec3(0.069,0.049,0.023),vec3(0.29,0.222,0.103),grit);
            let gravel = mix(vec3(0.11,0.104,0.084),vec3(0.44,0.388,0.276),grit);
            let soil = mix(silt,gravel,bars)*(0.49+0.54*smoothstep(0.525,0.61,land+grain*0.073));
            color = vec4(mix(color.rgb,soil,river*0.91),color.a);
        } else {
            let moss = mix(vec3(0.47,0.77,0.48),vec3(0.88,1.09,0.65),fine);
            let bank = select(moss, vec3(0.77,0.84,0.87), look.w == 1.);
            color = vec4(color.rgb*mix(vec3(1.),bank,margin),color.a);
        }
    }
    let wash_edge = (fine-0.5)*0.037 + (broad-0.5)*0.032 + wash;
    let shift = (broad - 0.5) * 2.0 * wander.x + (fine - 0.5) * 2.0 * wander.z
              + look.x*look.y*wash_edge + river*(1.-look.y)*((fine-0.55)*0.085+(field.a-0.5)*0.13);
    color.a = color.a * smoothstep(params.z + shift, params.w + shift, land);
@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
