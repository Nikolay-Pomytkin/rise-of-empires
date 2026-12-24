// A unit drawn from its 8-bit sheet (render::sheets). Everyone on the sheet
// in the same tint shares this material: the instance's tag says which cell
// to draw (the low 16 bits) and how solid (the high 16).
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

struct Sheet {
    // Linear RGB, and the cells in a row.
    tint: vec4<f32>,
    // The first cell in texels: left, top, width, height.
    cell: vec4<f32>,
    // The sprite's size in world px, and its middle from the ground point.
    quad: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> sheet: Sheet;
// Each texel is a place in the palette.
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var cells: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var palette: texture_2d<f32>;

struct Cell {
    @builtin(position) position: vec4<f32>,
    // In texels of the sheet.
    @location(0) at: vec2<f32>,
    @location(1) @interpolate(flat) solid: f32,
}

@vertex
fn vertex(input: Vertex) -> Cell {
    let i = input.instance_index;
    let v = decompress_vertex(input, i);
    let tag = mesh_functions::get_tag(i);
    let index = tag & 0xffffu;
    let columns = u32(sheet.tint.w);
    let place = vec2<f32>(f32(index % columns), f32(index / columns));
    let world = mesh_functions::mesh2d_position_local_to_world(
        mesh_functions::get_world_from_local(i),
        vec4<f32>(v.position.xy * sheet.quad.xy + sheet.quad.zw, v.position.z, 1.0)
    );
    var out: Cell;
    out.position = mesh_functions::mesh2d_position_world_to_clip(world);
    out.at = sheet.cell.xy + (place + v.uv) * sheet.cell.zw;
    out.solid = f32(tag >> 16u) / 65535.0;
    return out;
}

fn index_at(texel: vec2<i32>) -> i32 {
    let within = clamp(texel, vec2<i32>(0), vec2<i32>(textureDimensions(cells)) - 1);
    return i32(textureLoad(cells, within, 0).r * 255.0 + 0.5);
}

fn colour_of(index: i32) -> vec4<f32> {
    return textureLoad(palette, vec2<i32>(index, 0), 0);
}

// As much of a colour as covers.
fn covering(index: i32) -> vec4<f32> {
    let colour = colour_of(index);
    return vec4<f32>(colour.rgb * colour.a, colour.a);
}

// What a sampler does for a picture in full colour. It can't be asked to
// here: halfway between two places in the palette lies some other colour.
// A texel's colour counts for as much as it covers. The empty ones around a
// unit are all dark in a packed sheet, and would draw a rim around it.
fn smooth_at(at: vec2<f32>) -> vec4<f32> {
    let corner = at - 0.5;
    let texel = vec2<i32>(floor(corner));
    let part = fract(corner);
    let a = index_at(texel);
    let b = index_at(texel + vec2<i32>(1, 0));
    let c = index_at(texel + vec2<i32>(0, 1));
    let d = index_at(texel + vec2<i32>(1, 1));
    // Most of a cell is empty.
    if a == b && a == c && a == d {
        return colour_of(a);
    }
    let mixed = mix(
        mix(covering(a), covering(b), part.x),
        mix(covering(c), covering(d), part.x),
        part.y
    );
    return vec4<f32>(mixed.rgb / max(mixed.a, 1e-4), mixed.a);
}

@fragment
fn fragment(in: Cell) -> @location(0) vec4<f32> {
    var color = smooth_at(in.at) * vec4<f32>(sheet.tint.rgb, in.solid);
@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
