// One local rectangle for each surface, one under its lot. The upper two
// rows store surface response. The next row holds eight ground masks.
// Only the dockyard has a fourth row, traced from the water plane.
import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import bevy_sprite_render::mesh2d::view_bindings::view;
import bevy_sprite_render::mesh2d::view_bindings::globals;
import bevy_sprite_render::mesh2d::functions::get_tag;
@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

struct Illumination {
    light: vec4<f32>,
    water_phase: f32,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> lighting: Illumination;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var maps: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var maps_sampler: sampler;

fn weight(p: f32) -> f32 {
    return max(0.0, 1.0 - abs(p));
}

// The atlas supplies the fitted waterline and fine spray. The two arms
// below it spread out from the displaced water and bend into the old course.
// All distances are in the hull's plane before its isometric projection.
fn waterline(mesh: VertexOutput, uv: vec2<f32>, day: f32, ship: bool) -> vec4<f32> {
    let p = 3.0*(uv-0.5);
    let aa = max(0.012, 0.39*length(fwidth(p)));
    let tag = get_tag(mesh.instance_index);
    if tag == 0u { return vec4(0.0); }
    let axis = (vec2<f32>(f32(tag & 255u),f32((tag >> 8u) & 255u))-127.0)/127.0;
    let speed = f32((tag >> 16u) & 255u)/255.0;
    let bend = (f32(tag >> 24u)-127.0)/127.0;
    let across = vec2(-axis.y,axis.x);
    let aft = -dot(p,axis);
    let side = dot(p,across);
    let t = lighting.water_phase;
    let world = mesh.world_position.xy;
    let chop = sin(dot(world,vec2(0.119,0.63))-93.0*t)
             + 0.57*sin(dot(world,vec2(-0.261,1.13))+149.0*t);
    let beam = select(0.225,0.159,ship);
    let reach = select(0.55,0.61,ship);
    // Dark, elongated contact directly under the timber. The displaced
    // reflection just beyond it is broken across the surface, even at rest.
    let reflected = p-vec2(0.018*chop,select(0.125,0.10,ship)+0.027*chop);
    let r = vec2(-dot(reflected,axis)/reach,dot(reflected,across)/beam);
    let edge = dot(r,r)+0.16*chop;
    let shade = 0.54*(1.0-smoothstep(0.54,1.84,edge));
    let lace = smoothstep(0.82,1.12,edge)*(1.0-smoothstep(1.12,1.72,edge));
    var froth = lace*smoothstep(0.35,1.4,chop)*0.25;
    var wash = 0.0;
    if speed > 0.0 {
        let trail = smoothstep(0.0,1.4,aft);
        let crosswise = abs(side+0.43*bend*trail*trail);
        let gap = crosswise - (beam+0.35*aft+0.023*chop);
        let breakup = sin(29.0*aft-225.0*t+1.7*chop+3.5*side);
        let bounds = 1.0-smoothstep(1.30,1.49,max(abs(p.x),abs(p.y)));
        let feather = bounds*(1.0-smoothstep(0.61,1.02+0.48*speed,aft+0.053*chop));
        let spray = smoothstep(-0.36,0.24,aft)*feather;
        // A narrow crest at the bow and a second line of foam that breaks
        // into fragments, with aerated water between the arms astern.
        let curl = aft+reach-4.8*side*side+0.022*chop;
        let bow = (1.0-smoothstep(0.013,0.086+aa,abs(curl)))
                * (1.0-smoothstep(-0.49,-0.08,aft));
        let crest = 1.0-smoothstep(0.008,0.068+aa+0.032*trail,abs(gap));
        let echo = 1.0-smoothstep(0.0,0.055+aa,abs(gap+0.095+0.068*trail));
        let foam = crest*(0.58+0.32*breakup)+echo*smoothstep(0.08,0.98,breakup)*0.57;
        froth += speed*(bow*(0.75+0.17*chop)+spray*foam*select(1.23,1.05,ship));
        let churn = smoothstep(0.34,0.65,aft)*(1.0-smoothstep(0.0,0.22+0.22*trail,crosswise));
        wash = speed * feather * (churn*(0.42+0.17*breakup)
                + 0.25*spray*(1.0-smoothstep(0.0,0.18,abs(gap+0.045))));
    }
    let white = min(0.87,froth)*(0.53+0.47*day);
    let blue = wash*(1.0-white);
    let dark = shade*(1.0-white)*(1.0-wash);
    let a = dark + blue + white;
    let rgb = vec3(0.005,0.042,0.062)*dark + vec3(0.09,0.55,0.56)*blue
            + vec3(0.81,0.95,0.92)*white;
    return vec4(rgb/max(0.001,a),a);
}

// The dock map's fourth strip contains the virtual camera under the pier.
// Ripple facets alternate between the dark piles, sky and the lamps.
// A weaker return stretches their silhouettes into broken horizontal strokes.
fn quay(p: vec2<f32>, uv: vec2<f32>, day: f32, lamps: f32, electric: bool) -> vec4<f32> {
    let t = lighting.water_phase;
    let swell = sin(dot(p,vec2(0.082,0.42))+81.0*t);
    let slope = sin(dot(p,vec2(-0.043,1.09))-129.0*t+0.84*swell);
    let glimmer = sin(dot(p,vec2(0.207,1.92))+168.0*t+1.12*slope);
    let texel = vec2(1.0,4.0)/vec2<f32>(textureDimensions(maps));
    let jitter = vec2(2.3*swell+1.45*glimmer,1.65*slope+0.78*glimmer);
    let drift = vec2(3.6*slope,-6.2-4.4*swell-1.8*glimmer);
    let primary = clamp(uv+jitter*texel,texel,vec2(1.0)-texel);
    let stretched = clamp(uv+drift*texel,texel,vec2(1.0)-texel);
    let strip = vec2(1.0,0.25);
    let origin = vec2(0.0,0.75);
    let a = textureSample(maps,maps_sampler,primary*strip+origin);
    let b = textureSample(maps,maps_sampler,stretched*strip+origin);
    let broken = smoothstep(-0.64,0.98,slope+0.41*glimmer);
    let surface = mix(a,b,0.13+0.44*broken);
    let timber = vec3(surface.r,0.5*(surface.r+surface.g),surface.g);
    let glance = smoothstep(1.06,1.55,glimmer+0.54*swell);
    let mirror = vec3(0.004,0.024,0.040)+0.60*timber
               + vec3(0.27,0.42,0.52)*glance*(0.26+0.74*day);
    // Let the last strokes disperse before the atlas ends, especially
    // the isolated rays reflected from high masts far from their feet.
    let margin = (1.0-uv.y)/texel.y;
    let ink = min(0.84,a.b*(0.81-0.19*broken)+b.b*(0.31+0.26*broken))*smoothstep(3.0,19.0,margin);
    let gold = min(0.88,lamps*(1.32*a.a+0.94*b.a)*smoothstep(-0.31,1.25,glimmer+0.74*slope));
    let glint = select(vec3(1.0,0.46,0.079),vec3(0.62,0.84,1.0),electric);
    let opacity = ink*(1.0-gold)+gold;
    return vec4(mix(mirror,glint,gold/max(0.001,opacity)),opacity*smoothstep(0.0,5.0,margin));
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let light = lighting.light;
    let hour = light.x;
    let afternoon = clamp((hour-6.0)/12.0, 0.0, 1.0);
    let day = smoothstep(5.40, 8.25, 12.0-abs(hour-12.0));
    let electric = light.z > 1.5;
    let lamps = min(light.z,1.0) * (1.0 - smoothstep(4.45, 7.8, 12.0-abs(hour-12.0)));
    let uv = clamp(mesh.uv,vec2(0.002),vec2(0.998));
    var color = vec4(0.0);
    if light.w < -3.5 {
        // Incense from the small tripod by the temple gate. Advect the
        // curling wisps upwards, spreading and losing opacity in the wind.
        let h = 1.0-uv.y;
        let x = uv.x*64.0-20.0;
        let phase = globals.time + 0.013*(mesh.world_position.x-x);
        let gust = 0.45*sin(phase*0.75-4.1*h)+0.23*sin(phase*1.29-8.0*h);
        let wind = h*h*(19.0+14.0*gust)+h*5.6*sin(phase*1.6-11.0*h);
        let width = 0.82+4.7*h;
        let bend = (1.0+4.8*h)*sin(phase*2.1-h*14.0);
        let a = (x-wind-bend)/width;
        let b = (x-wind+2.0+0.8*bend)/(1.4*width);
        let vapor = 0.26*exp(-a*a)+0.16*exp(-b*b);
        let veil = smoothstep(0.0,0.09,h)*(1.0-smoothstep(0.16,0.96,h));
        let billow = 0.72+0.24*sin(h*16.0-phase*2.24);
        color = vec4(0.75,0.72,0.65,vapor*veil*billow);
    } else if light.w < -2.5 {
        color = waterline(mesh, uv, day, light.w < -3.1);
    } else if light.w < -1.5 {
        let pos = (uv-0.5)*vec2(84.0,68.0);
        let travel = vec2((0.5-afternoon)*62.0,-7.2);
        let projection = clamp(dot(pos,travel)/dot(travel,travel),0.0,1.0);
        let d = length(pos-travel*projection);
        let touch = (1.0-smoothstep(0.0,8.0,length(pos)))*0.48;
        let body = (1.0-smoothstep(1.45,5.35,d))*day*0.37*(1.0-projection*0.61);
        color=vec4(0.01,0.014,0.027,touch+body);
    } else if light.w > 3.5 {
        color = quay(mesh.world_position.xy, uv, day, lamps, electric);
    } else if light.w<0.5 || light.w==2.0 {
        var q = uv * vec2(0.5, 1.0/3.0) + vec2(0.0, 2.0/3.0);
        if light.w < -0.5 {
            q = uv*vec2(0.5,1.0);
        } else if light.w==2.0 {
            q = uv*vec2(0.5,0.25)+vec2(0.0,0.5);
        }
        let a = textureSample(maps,maps_sampler,q);
        let b = textureSample(maps,maps_sampler,q+vec2(0.5,0.0));
        let t = 6.0*afternoon;
        let shade = dot(a,vec4(weight(t),weight(t-1.0),weight(t-2.0),weight(t-3.0)))
                 + dot(b.rgb,vec3(weight(t-4.0),weight(t-5.0),weight(t-6.0)));
        let contact = b.a;
        // Only contact shadows remain after dark. A directional shadow would
        // jump from west to east when the hour wraps through midnight.
        let darkness = 0.38*contact + (1.0-0.38*contact)*shade*day*0.58;
        color = vec4(0.012,0.019,0.035,darkness);
    } else {
        let height = select(2.0/3.0,0.5,light.w==3.0);
        let tex = textureSample(maps,maps_sampler,uv*vec2(1.0,height));
        let solid = clamp(tex.a*2.0,0.0,1.0);
        let emission = max(0.0,tex.a*2.0-1.0);
        let normal = mix(tex.r,tex.g,afternoon);
        let raking = pow(abs(afternoon*2.0-1.0),1.4) * smoothstep(0.3,1.0,day);
        let cool = vec3(0.018,0.03,0.057);
        let honey = vec3(1.0,0.51,0.174);
        let turn = (normal - 0.43)*solid*raking*day;
        let occlusion = max(0.0,-turn)*0.6;
        let rim = max(0.0,turn)*0.50;
        // Lanterns share their local falloff. Subtle variation at two
        // rates is restricted to the indirect light, never the team mask.
        let flutter = 0.99+0.026*sin(3.1*globals.time+uv.x*41.0)+0.014*sin(7.2*globals.time+uv.y*27.0);
        let halo = min(0.76,tex.b*lamps*select(1.44*flutter,1.15,electric));
        let fire = lamps*smoothstep(0.0,0.75,emission);
        let flame = mix(vec3(0.94,0.25,0.041),vec3(1.0,0.83,0.43),pow(emission,2.0));
        let lamp = select(flame,mix(vec3(0.48,0.74,1.0),vec3(1.0,0.93,0.72),emission),electric);
        let spill = select(vec3(1.0,0.276,0.039),vec3(0.56,0.76,1.0),electric);
        let alpha = occlusion+rim+halo+fire;
        let composite = (cool*occlusion + honey*rim + spill*halo + lamp*fire) / max(0.0001,alpha);
        color = vec4(composite, min(1.0,alpha));
    }
    // The worksite's wood and its projected shadow fade in step.
    // Hulls use the tag for direction, so keep their path separate.
    if light.w >= 0.0 {
        color.a *= 1.0 - f32(get_tag(mesh.instance_index)) / 255.0;
    }
    color.a *= light.y;
    if color.a<0.002 {discard;}
@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
