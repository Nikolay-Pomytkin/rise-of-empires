// One RGBA texel per tile. R is exploration, G is current sight, B is
// proximity on the unexplored side of the frontier, A is minimap darkness.
// Only the first two decide how much land to show. The weather texture
// tiles in projected world space so it follows the ground through pans.
import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import bevy_sprite_render::mesh2d::view_bindings::view;
@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

// Map side, style (0 clouds, 1 atlas, 2 shroud), match seconds, unused.
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var fog: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var fog_sampler: sampler;

@group(constants::MATERIAL_BIND_GROUP) @binding(3) var weather: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var weather_sampler: sampler;

fn wash(p: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(weather, weather_sampler, p, 0.0);
}

// A slow low bank and a faster layer of sunlit crests. Sample the same
// pattern towards the light to give the ridges relief without a ray march.
fn clouds(q: vec2<f32>, proximity: f32, t: f32) -> vec3<f32> {
    let wind = vec2(0.135,-0.022)*t;
    let weathering = wash((q-wind*1.65)*vec2(0.028,0.043));
    let air = (q-wind)*vec2(0.008,0.013)+0.037*(weathering.rg-0.5);
    let bank = wash(air);
    let folded = (q-1.23*wind)*vec2(0.012,0.019) + 0.145*(bank.rg-0.5) + 0.059*(weathering.gr-0.5);
    let cloud = wash(folded);
    let curl = (q-1.54*wind)*vec2(0.040,0.063) + 0.12*(cloud.rg-0.5);
    let wisp = wash(curl);
    let fuzz = wash(curl*2.86+0.23*(wisp.rg-0.5));
    let light = vec2(0.027,0.038);
    let lit = 0.28*(cloud.b-wash(folded-light).b)
            + 0.26*(cloud.r-wash(folded-light).r)
            + 0.20*(wisp.r-wash(curl-0.75*light).r)
            + 0.27*(bank.r-wash(air-light).r);
    let height = 0.404*bank.r + 0.162*cloud.b + 0.164*cloud.r
               + 0.054*wisp.b + 0.122*wisp.g + 0.094*fuzz.r;
    let front = smoothstep(0.32,1.0,proximity + 0.91*(0.51-height));
    let density = height + 0.28*lit - 0.143*front;
    let rim = smoothstep(0.18,0.63,density);
    let white = smoothstep(0.49,0.79,density+0.21*lit);
    let blue = mix(vec3(0.176,0.249,0.348),vec3(0.620,0.695,0.747),rim);
    return mix(blue,vec3(0.859,0.868,0.848),white);
}

// Distances in projected tiles. All lines are fictional engravings on the
// blank page. The only geographic input is where the player has explored.
fn stroke(d: f32, w: f32, px: f32) -> f32 {
    return 1.0 - smoothstep(w - 0.64*px, w + 0.64*px, abs(d));
}

fn atlas(q: vec2<f32>, proximity: f32, px: f32) -> vec3<f32> {
    let fibre = wash(q*vec2(0.126,0.258));
    let paper = wash(q*0.008);
    let grain = 0.085*(fibre.r-0.5) + 0.054*(fibre.a-0.5);
    let page = vec3(0.761,0.666,0.488) + vec3(grain + 0.108*(paper.r-0.5));
    let ink = vec3(0.324,0.225,0.132);
    let shadow = smoothstep(0.01,0.97,proximity);

    // A faint graticule curves across the page. The compass card repeats
    // less often than the visible width at typical play zoom.
    let grid = abs(fract((q+vec2(0.72*sin(q.y*0.086),1.2*sin(q.x*0.043)))/11.0+0.5)-0.5)*11.0;
    let ruling = stroke(min(grid.x,grid.y),0.031,px);
    let cell = vec2(151.0,106.0);
    let pos = (fract((q+vec2(77.,62.))/cell+0.5)-0.5)*cell;
    let r = length(pos);
    let a = atan2(pos.y,pos.x+0.00001);
    let lines = stroke(sin(a*8.0)*r*0.125,0.026,px)*(1.0-smoothstep(14.,26.,r));
    let bezel = stroke(r-5.75,0.047,px) + stroke(r-5.5,0.028,px)
              + stroke(r-4.94,0.026,px) + stroke(r-7.4,0.019,px)*0.42;
    let ticks = stroke(sin(a*48.)*0.11,0.025,px)*stroke(r-5.2,0.17,px);
    let spoke = vec2(cos(a),sin(a));
    let major = max(abs(spoke.x),abs(spoke.y))*r;
    let minor = min(abs(spoke.x),abs(spoke.y))*r;
    let needle = minor+0.18*major-1.24;
    let diagonal = (major-minor)*0.7071+0.16*(major+minor)-1.04;
    let card = min(needle,diagonal);
    let fill = 1.0-smoothstep(-px,px,card);
    let flute = select(0.09,0.84,sin(a*8.0)>0.0);
    let pin = 1.0-smoothstep(0.54-px,0.54+px,r);
    let rose = (bezel + ticks)*0.69 + fill*flute + stroke(card,0.038,px)
             + pin + stroke(r-0.81,0.042,px);
    let marks = clamp(0.16*ruling + 0.23*lines + 0.55*rose,0.,1.);
    var sheet = mix(page,ink,marks*(1.-shadow));

    // Stippled wash and tapering hatch marks outside the inked coast.
    let d = 12.*(1.-proximity) + 0.09*(fibre.g-0.5);
    let etched = 0.55*stroke(d-1.32,0.065,px*2.)
               + 0.42*stroke(d-1.79,0.038,px*2.)
               + 0.24*stroke(d-2.48,0.041,px*2.);
    let hatch = stroke(fract(1.76*q.x+0.83*q.y+fibre.r*0.12)-0.5,0.075,px*2.);
    sheet = mix(sheet,ink,0.30*shadow + min(0.45,0.18*hatch*shadow + etched));
    return sheet;
}

// The quiet option uses only one sample and no animation.
fn shroud(q: vec2<f32>, proximity: f32) -> vec3<f32> {
    let mottling = wash(q*0.022);
    let contact = proximity*proximity;
    return vec3(0.066,0.063,0.069) + vec3(0.173,0.137,0.086)*contact
        + vec3((mottling.r-0.5)*0.064 + (mottling.a-0.5)*0.021);
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let mask = textureSample(fog,fog_sampler,mesh.uv);
    let tile = (mesh.uv - vec2(0.5))*params.x;
    let q = vec2((tile.x-tile.y)*0.707107, -(tile.x+tile.y)*0.353553);
    let pixel = max(fwidth(q.x),0.001);
    let depth = 1.0 - smoothstep(0.0, 0.97, mask.g);
    // Keep the interior of a border readable. Neither the motion nor
    // the pattern can lift the opaque cover off never-seen terrain.
    let cover = 1.0 - smoothstep(0.045,0.774,mask.r);
    let dim = 0.615 * depth * (1.0 - cover);
    let opacity = cover + dim;
    // Most of the view is in sight, and there is nothing to draw there.
    if opacity <= 0.0 {
        return vec4(0.0);
    }
    var memory = vec3(0.105,0.147,0.210);
    if params.y > 0.5 {
        memory = vec3(0.109,0.086,0.055);
    }
    var light = pow(memory,vec3(2.2))*dim;
    if cover > 0.0 {
        var surface = vec3(0.0);
        if params.y < 0.5 {
            surface = clouds(q,mask.b,params.z);
        } else if params.y < 1.5 {
            // Four bilinear samples soften stair steps in the engraved lines.
            let p = vec2(0.66)/params.x;
            let other = vec2(p.x,-p.y);
            let coast = 0.25*(
                textureSampleLevel(fog,fog_sampler,mesh.uv+p,0.).b +
                textureSampleLevel(fog,fog_sampler,mesh.uv-p,0.).b +
                textureSampleLevel(fog,fog_sampler,mesh.uv+other,0.).b +
                textureSampleLevel(fog,fog_sampler,mesh.uv-other,0.).b);
            surface = atlas(q,coast,pixel);
        } else {
            surface = shroud(q,mask.b);
        }
        light += pow(max(surface,vec3(0.0)),vec3(2.2))*cover;
    }
    // Alpha is zero under reveal-all, even with an empty exploration map.
    var color = vec4(light/max(opacity,0.0001),select(0.0,opacity,mask.a > 0.0));
@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
