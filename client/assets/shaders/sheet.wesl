// The units in view, each drawn from its cell in the album, and the shadows
// where they touch the ground (render::sheets). The instance's tag says how
// it is drawn: its place in `looks` (the low 16 bits), and how solid it is
// (the high 16).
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

// Parts of the sheets. Each texel is a place in the sheet's palette.
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var cells: texture_2d_array<f32>;
// A row of 256 colours for each sheet.
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var palettes: texture_2d<f32>;
// Four texels a place, 64 places in a row (render::sheets::album).
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var looks: texture_2d<u32>;

struct Cell {
    @builtin(position) position: vec4<f32>,
    // In texels of its sheet.
    @location(0) at: vec2<f32>,
    // Linear RGB, and how solid. For a shadow: the hour, and whether the sun
    // is on.
    @location(1) @interpolate(flat) tint: vec4<f32>,
    // The texels of the sheet that the album has, first and last. Beyond them
    // the cell is empty.
    @location(2) @interpolate(flat) kept: vec4<i32>,
    // From there to their place in the album, its layer, and the palette's
    // row. That is -1 for a shadow.
    @location(3) @interpolate(flat) place: vec4<i32>,
}

fn look(number: u32, part: u32) -> vec4<u32> {
    return textureLoad(looks, vec2<u32>((number % 64u) * 4u + part, number / 64u), 0);
}

fn pair(numbers: u32) -> vec2<i32> {
    return vec2<i32>(i32(numbers & 0xffffu), i32(numbers >> 16u));
}

@vertex
fn vertex(input: Vertex) -> Cell {
    let i = input.instance_index;
    let v = decompress_vertex(input, i);
    let tag = mesh_functions::get_tag(i);
    let number = tag & 0xffffu;
    // The sprite's size in world px, and its middle from the ground point.
    let quad = bitcast<vec4<f32>>(look(number, 1u));
    // The cell in texels of its sheet: left, top, width, height.
    let cell = bitcast<vec4<f32>>(look(number, 2u));
    let album = look(number, 3u);
    let world = mesh_functions::mesh2d_position_local_to_world(
        mesh_functions::get_world_from_local(i),
        vec4<f32>(v.position.xy * quad.xy + quad.zw, v.position.z, 1.0)
    );
    var out: Cell;
    out.position = mesh_functions::mesh2d_position_world_to_clip(world);
    out.at = cell.xy + v.uv * cell.zw;
    out.tint = bitcast<vec4<f32>>(look(number, 0u));
    out.kept = vec4<i32>(pair(album.x), pair(album.y));
    if album.w == 0xffffffffu {
        out.place = vec4<i32>(0, 0, 0, -1);
    } else {
        out.tint.a = f32(tag >> 16u) / 65535.0;
        out.place = vec4<i32>(
            pair(album.z) - pair(album.x),
            i32(album.w & 0xffu),
            i32(album.w >> 8u)
        );
    }
    return out;
}

fn index_at(in: Cell, texel: vec2<i32>) -> i32 {
    let within = clamp(texel, in.kept.xy, in.kept.zw) + in.place.xy;
    return i32(textureLoad(cells, within, in.place.z, 0).r * 255.0 + 0.5);
}

fn colour_of(in: Cell, index: i32) -> vec4<f32> {
    return textureLoad(palettes, vec2<i32>(index, in.place.w), 0);
}

// As much of a colour as covers.
fn covering(in: Cell, index: i32) -> vec4<f32> {
    let colour = colour_of(in, index);
    return vec4<f32>(colour.rgb * colour.a, colour.a);
}

// What a sampler does for a picture in full colour. It can't be asked to
// here: halfway between two places in the palette lies some other colour.
// A texel's colour counts for as much as it covers. The empty ones around a
// unit are all dark in a packed sheet, and would draw a rim around it.
fn smooth_at(in: Cell) -> vec4<f32> {
    let corner = in.at - 0.5;
    let texel = vec2<i32>(floor(corner));
    if any(texel + 1 < in.kept.xy) || any(texel > in.kept.zw) {
        return vec4<f32>(0.0);
    }
    let part = fract(corner);
    let a = index_at(in, texel);
    let b = index_at(in, texel + vec2<i32>(1, 0));
    let c = index_at(in, texel + vec2<i32>(0, 1));
    let d = index_at(in, texel + vec2<i32>(1, 1));
    // Most of what is left is of one colour, or empty.
    if a == b && a == c && a == d {
        return colour_of(in, a);
    }
    let mixed = mix(
        mix(covering(in, a), covering(in, b), part.x),
        mix(covering(in, c), covering(in, d), part.x),
        part.y
    );
    return vec4<f32>(mixed.rgb / max(mixed.a, 1e-4), mixed.a);
}

// Where a unit on foot touches the ground, and the shadow of its body, which
// turns with the sun.
fn shadow_at(at: vec2<f32>, hour: f32) -> vec4<f32> {
    let afternoon = clamp((hour - 6.0) / 12.0, 0.0, 1.0);
    let day = smoothstep(5.40, 8.25, 12.0 - abs(hour - 12.0));
    let uv = clamp(at, vec2(0.002), vec2(0.998));
    let pos = (uv - 0.5) * vec2(84.0, 68.0);
    let travel = vec2((0.5 - afternoon) * 62.0, -7.2);
    let projection = clamp(dot(pos, travel) / dot(travel, travel), 0.0, 1.0);
    let d = length(pos - travel * projection);
    let touch = (1.0 - smoothstep(0.0, 8.0, length(pos))) * 0.48;
    let body = (1.0 - smoothstep(1.45, 5.35, d)) * day * 0.37 * (1.0 - projection * 0.61);
    return vec4(0.01, 0.014, 0.027, touch + body);
}

@fragment
fn fragment(in: Cell) -> @location(0) vec4<f32> {
    var color: vec4<f32>;
    if in.place.w < 0 {
        color = shadow_at(in.at, in.tint.x);
        color.a *= in.tint.y;
        if color.a < 0.002 {
            discard;
        }
    } else {
        color = smooth_at(in) * in.tint;
    }
@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
