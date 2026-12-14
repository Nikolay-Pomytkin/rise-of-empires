// One local rectangle for each surface, one under its lot. The upper two
// thirds store surface response. The lower two tiles hold eight ground masks.
import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import bevy_sprite_render::mesh2d::view_bindings::view;
import bevy_sprite_render::mesh2d::view_bindings::globals;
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
    let lamps = light.z * (1.0 - smoothstep(4.45, 7.8, 12.0-abs(hour-12.0)));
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
        let p = 2.0*uv-1.0;
        let t = globals.time;
        let sea = mesh.world_position.xy;
        let chop = sin(0.33*sea.y+0.16*sea.x-2.3*t)+0.53*cos(0.37*sea.x+1.7*t);
        let radius = length(p) + 0.03*chop;
        let reflection = 0.49*(1.0-smoothstep(0.14,0.73,length(p-vec2(0.04,0.09))+0.045*chop));
        let wave = 0.5+0.5*cos(39.0*radius-4.8*t);
        let lip = smoothstep(0.4,0.58,radius)*(1.0-smoothstep(0.6,0.94,radius));
        let foam = lip*smoothstep(0.61,0.99,wave)*smoothstep(-0.65,1.3,chop)*0.68;
        color = vec4(mix(vec3(0.004,0.046,0.081),vec3(0.84,0.95,0.91),foam/max(0.001,reflection+foam)),reflection+foam);
    } else if light.w < -1.5 {
        let pos = (uv-0.5)*vec2(84.0,68.0);
        let travel = vec2((0.5-afternoon)*62.0,-7.2);
        let projection = clamp(dot(pos,travel)/dot(travel,travel),0.0,1.0);
        let d = length(pos-travel*projection);
        let touch = (1.0-smoothstep(0.0,8.0,length(pos)))*0.48;
        let body = (1.0-smoothstep(1.45,5.35,d))*day*0.37*(1.0-projection*0.61);
        color=vec4(0.01,0.014,0.027,touch+body);
    } else if light.w<0.5 {
        var q = uv * vec2(0.5, 1.0/3.0) + vec2(0.0, 2.0/3.0);
        if light.w < -0.5 {
            q = uv*vec2(0.5,1.0);
        }
        let a = textureSample(maps,maps_sampler,q);
        let b = textureSample(maps,maps_sampler,q+vec2(0.5,0.0));
        let t = 6.0*afternoon;
        let shade = dot(a,vec4(weight(t),weight(t-1.0),weight(t-2.0),weight(t-3.0)))
                 + dot(b.rgb,vec3(weight(t-4.0),weight(t-5.0),weight(t-6.0)));
        let contact = b.a;
        let darkness = 0.38*contact + (1.0-0.38*contact)*shade*(0.10+day*0.48);
        color = vec4(0.012,0.019,0.035,darkness);
    } else {
        let tex = textureSample(maps,maps_sampler,uv*vec2(1.0,2.0/3.0));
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
        let halo = min(0.76,tex.b*lamps*1.23*flutter);
        let fire = lamps*smoothstep(0.0,0.75,emission);
        let lamp = mix(vec3(0.94,0.25,0.041),vec3(1.0,0.83,0.43),pow(emission,2.0));
        let alpha = occlusion+rim+halo+fire;
        let composite = (cool*occlusion + honey*rim + vec3(1.0,0.276,0.039)*halo + lamp*fire) / max(0.0001,alpha);
        color = vec4(composite, min(1.0,alpha));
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
