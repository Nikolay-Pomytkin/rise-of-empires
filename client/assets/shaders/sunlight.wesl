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

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> light: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var maps: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var maps_sampler: sampler;

fn weight(p: f32) -> f32 {
    return max(0.0, 1.0 - abs(p));
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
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
        // A dark reflection settles the hull. Discontinuous wavelets spread
        // from the waterline, catching the sky as the boat rides over them.
        let p = 3.0*(uv-0.5);
        let t = globals.time;
        let sea = mesh.world_position.xy;
        let chop = sin(0.33*sea.y+0.16*sea.x-2.3*t)+0.53*cos(0.37*sea.x+1.7*t);
        let radius = length(p) + 0.03*chop;
        let reflection = 0.49*(1.0-smoothstep(0.14,0.73,length(p-vec2(0.04,0.09))+0.045*chop));
        let wave = 0.5+0.5*cos(39.0*radius-4.8*t);
        let lip = smoothstep(0.4,0.58,radius)*(1.0-smoothstep(0.6,0.94,radius));
        let tag = get_tag(mesh.instance_index);
        var foam = lip*smoothstep(0.61,0.99,wave)*smoothstep(-0.65,1.3,chop)*0.49;
        if tag != 0u {
            // Follow the actual course, including diagonal crossings and
            // passengers. The ellipse has already compressed the Y axis.
            let motion = (vec2<f32>(f32(tag & 255u),f32(tag >> 8u))-127.0)/127.0;
            let speed = min(1.0,length(motion));
            let dir = normalize(motion);
            let stern = -dot(p,dir);
            let side = abs(dot(p,vec2(-dir.y,dir.x)));
            let wake = side - (0.17+0.31*stern+0.027*chop);
            let wash = 1.0-smoothstep(0.0,0.115,abs(wake));
            let bow = 1.0-smoothstep(0.0,0.1,abs(side*side*3.3-stern-0.51-0.04*chop));
            let fade = 1.0-smoothstep(0.46,1.35,radius);
            let breakup = 0.63+0.32*sin(stern*27.0-7.0*t+chop);
            let comb = wash*smoothstep(-0.28,0.22,stern)+bow*(1.0-smoothstep(-0.40,0.1,stern));
            foam = mix(foam, comb*breakup*fade, speed);
        }
        color = vec4(mix(vec3(0.004,0.046,0.081),vec3(0.84,0.95,0.91),foam/max(0.001,reflection+foam)),reflection+foam);
    } else if light.w < -1.5 {
        let pos = (uv-0.5)*vec2(84.0,68.0);
        let travel = vec2((0.5-afternoon)*62.0,-7.2);
        let projection = clamp(dot(pos,travel)/dot(travel,travel),0.0,1.0);
        let d = length(pos-travel*projection);
        let touch = (1.0-smoothstep(0.0,8.0,length(pos)))*0.48;
        let body = (1.0-smoothstep(1.45,5.35,d))*day*0.37*(1.0-projection*0.61);
        color=vec4(0.01,0.014,0.027,touch+body);
    } else if light.w > 3.5 {
        // The virtual camera sees the underside of the pier. A pair of
        // crossing ripples breaks the reflection into short horizontal strokes.
        let p = mesh.world_position.xy;
        let t = globals.time;
        let slope = sin(dot(p,vec2(0.082,0.76))+2.3*t)
                  + 0.54*sin(dot(p,vec2(-0.19,1.17))-3.1*t);
        let wave = sin(dot(p,vec2(0.126,-0.46))+t*1.87);
        let delta = vec2(2.9*wave,3.8*slope)/vec2<f32>(textureDimensions(maps))*vec2(1.0,4.0);
        let sample_uv = clamp(uv+delta,vec2(0.005),vec2(0.995));
        let water = textureSample(maps,maps_sampler,sample_uv*vec2(1.0,0.25)+vec2(0.0,0.75));
        let blue = vec3(0.005,0.032,0.052);
        let reflection = blue+vec3(water.r,0.5*(water.r+water.g),water.g)*0.72;
        let ink = water.b*(0.52+0.10*wave);
        let gold = min(0.92,water.a*lamps*2.2*smoothstep(-0.6,1.1,slope));
        let a = ink*(1.0-gold)+gold;
        let glint = select(vec3(1.0,0.47,0.082),vec3(0.61,0.84,1.0),electric);
        color = vec4(mix(reflection,glint,gold/max(0.001,a)),a);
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
