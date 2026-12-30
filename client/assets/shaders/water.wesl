// Short wind waves crossing a larger moving swell. The seabed stays
// in grid coordinates. Only the water above it moves.
import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import bevy_sprite_render::mesh2d::view_bindings::view;
@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

// Slope in two axes, refracted light, density of foam. Linear data.
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var ripples: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var ripples_sampler: sampler;
// Texture span, map half side, scenery, biome.
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<uniform> params: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var coast: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var coast_sampler: sampler;

// Downstream direction (RG), current strength (B), extended bank mask (A).
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var currents: texture_2d<f32>;
// Shared with land.wesl. Match seconds, daylight, horizontal sun, depth range.
@group(constants::MATERIAL_BIND_GROUP) @binding(8) var<uniform> tide: vec4<f32>;

// Match land.wesl. The incoming crest hits the waterline on a whole
// cycle. Swash reaches furthest up the beach a quarter cycle later.
fn arrival(grid: vec2<f32>, banks: f32, t: f32) -> f32 {
    return t * (71.0/256.0) + 1.18*banks + dot(grid, vec2(0.046, -0.023));
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let grid = mesh.uv * params.x;
    let tile_uv = (grid+vec2(params.y+0.5))/(2.0*params.y+1.0);
    let field = textureSample(coast, coast_sampler, tile_uv);
    var river = vec4(0.);
    if textureDimensions(currents).x > 1u {
        river = textureSampleLevel(currents, coast_sampler, tile_uv, 0.);
    }
    // Foreshorten the waves in the same direction as the isometric ground.
    let uv = vec2(mesh.uv.x-mesh.uv.y, mesh.uv.x+mesh.uv.y)*0.707107;
    // Suppress subpixel flicker at strategic zoom.
    let pixel = max(fwidth(grid.x), fwidth(grid.y));
    let detail = 1.-smoothstep(0.066,0.20,pixel);
    let cycles = tide.x / 256.0;
    let swell = textureSample(ripples, ripples_sampler, uv + cycles*vec2(2.,-5.));
    let chop = textureSample(ripples, ripples_sampler,
        vec2(1.31*uv.x-0.64*uv.y, 0.64*uv.x+1.31*uv.y) + cycles*vec2(-3.,7.));
    let slope = (swell.rg-0.5) + 0.64*detail*(chop.rg-0.5);
    let shoal = 1.0 - smoothstep(0.0, 0.69, field.g);
    let banks = field.a;
    let ledge = banks - 0.5;
    let open_sea = smoothstep(0.29, 0.61, field.b);
    let sun = tide.z;
    let day = tide.y;
    var albedo = vec4(1.0);
@if(VERTEX_COLORS)
    albedo = mesh.color;
    // Warm sand shows through an aquamarine shelf. Straits stay darker
    // and calmer than open coasts. The cold biome has a slate bottom.
    var grit = banks;
    if shoal > 0.0 && params.z > 0.5 {
        // An independent, fixed projection keeps the sandbars from sliding
        // with the waves. This texture has a single level on WebGL2.
        let grain = textureSampleLevel(ripples, ripples_sampler, uv*0.56, 0.);
        grit = smoothstep(0.16,0.86,banks+0.59*(grain.a-0.5));
    }
    let beach = smoothstep(0.019,0.53,field.r+0.072*shoal*(grit-0.5));
    let cool = select(0.0,1.0,params.w == 1.0);
    let sand = mix(vec3(0.52,0.68,0.49), vec3(0.40,0.54,0.54), cool);
    let depth = smoothstep(0.05,0.91,field.g-0.36*ledge);
    let reef = vec3(0.018,0.33,0.32) * (0.8 + 0.2*open_sea);
    let shelf = mix(albedo.rgb,reef,mix(0.48,0.15,cool)*(1.0-depth));
    var sea = mix(shelf,sand,beach*(0.46+0.31*grit));
    sea *= (1.+ledge*(0.46+0.48*shoal)) * (0.9+0.1*open_sea);

    // Reflect a strip of sky, and light only the facets facing the sun.
    let face = 0.78*slope.y + 0.48*sun*slope.x;
    let horizon = smoothstep(-0.07,0.38,face);
    let sky = vec3(0.066,0.141,0.175) * (0.50+day*0.50);
    sea = sea*(0.924+0.30*face) + sky*horizon*(0.57-0.21*shoal)*(0.82+0.36*banks);
    if params.z > 0.5 {
        let line = abs(slope.x - sun*0.16);
        let sparkle = smoothstep(0.29,0.48,face) * (1.-smoothstep(0.018,0.125,line));
        let gleam = mix(vec3(0.36,0.56,0.77),vec3(1.,0.97,0.81),day);
        sea += gleam * detail * sparkle * (0.16+0.41*day) * (0.40+0.60*open_sea);

        if shoal > 0.0 {
            // A parcel of water refracts the crossing patterns. The light
            // fades out before the seabed drops out of sight.
            let focus = swell.b*chop.b + 0.24*(swell.b+chop.b);
            sea += vec3(0.14,0.24,0.21) * focus * shoal * (0.3+grit) * day;
        }
        if field.g < 0.48 {
            let phase = arrival(grid,banks,tide.x);
            let wash = 0.023*sin(6.2831853*phase);
            let push = (0.5-field.r+wash) * 3.65;
            let distance = mix(push,tide.w*field.g-0.5,smoothstep(0.65,1.6,push));
            // Broken, curling fronts. The strongest break is about half
            // a tile offshore. Aerated water trails off behind the lip.
            let lace = 0.6*swell.a + 0.4*chop.a;
            let crest = fract(phase + distance*0.81 + 0.31*(lace-0.5) + 0.06*slope.x + 0.5)-0.5;
            let lip = smoothstep(-0.070,0.002,crest) * (1.-smoothstep(0.002,0.077,crest));
            let froth = smoothstep(-0.028,0.08,crest)*(1.-smoothstep(0.08,0.38,crest));
            let breaks = smoothstep(0.0,0.32,distance)*(1.-smoothstep(0.42,1.58,distance));
            let wind = 0.28 + 0.72*open_sea;
            let foam = (lip*0.86+froth*0.41)*smoothstep(0.29,0.66,lace)*breaks*wind;
            let hem = (1.-smoothstep(0.008,0.16,abs(push + 0.22*(lace-0.5))))
                * (0.29+0.63*smoothstep(0.29,0.72,lace));
            let green = smoothstep(-0.20,-0.084,crest)*(1.-smoothstep(-0.08,0.0,crest));
            sea += vec3(0.012,0.082,0.067) * green * breaks * wind;
            sea = mix(sea,vec3(0.79,1.0,1.0),max(foam,hem)*(1.-river.a));
        }
    }
    if river.a > 0.0 {
        // A dark channel opening into olive shallows over fine gravel.
        // Leave the open bay's turquoise shelf visible through the mouth.
        let edge = smoothstep(0.025,0.5,field.r + (grit-0.5)*0.12);
        let gravel = mix(vec3(0.055,0.082,0.042),vec3(0.225,0.212,0.109),grit);
        let pool = mix(vec3(0.015,0.078,0.089),vec3(0.032,0.168,0.143),shoal);
        var stream = mix(sea*vec3(0.79,0.77,0.60),pool,0.48);
        stream = mix(stream,gravel,edge*0.79);
        if params.z > 0.5 {
            // Two half-staggered passes reset when invisible, so the water
            // follows turns without stretching indefinitely or popping.
            let flow = (river.rg*255.-128.)/127.;
            let drift = vec2(flow.x-flow.y,flow.x+flow.y)*0.707107*(3.0/params.x);
            let phase = fract(cycles*64.);
            let a = textureSampleLevel(ripples,ripples_sampler,uv-drift*phase,0.);
            let b = textureSampleLevel(ripples,ripples_sampler,uv-drift*fract(phase+0.5),0.);
            let current = mix(a,b,abs(2.*phase-1.));
            let white = smoothstep(0.65,0.88,current.a+0.18*(current.g-0.5));
            stream += vec3(0.65,0.85,0.86)*(0.045*(current.b-0.5)+white*0.11)
                *(0.35+0.65*detail)*river.b*(1.-edge*0.79);
        }
        sea = mix(sea,stream,river.a);
    }
    var color = vec4(max(sea,vec3(0.0)),albedo.a);
@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
