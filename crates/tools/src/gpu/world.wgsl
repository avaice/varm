struct View {
    eye: vec4f, right: vec4f, up: vec4f, forward: vec4f,
    horizon: vec4f, zenith: vec4f, sun: vec4f, glow: vec4f,
    grade: vec4f, options: vec4f,
}
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var lighting: texture_2d<f32>;
@group(0) @binding(2) var linear: sampler;
@group(0) @binding(3) var repeat_filter: sampler;
@group(1) @binding(0) var image: texture_2d<f32>;

@group(2) @binding(0) var depth: texture_depth_2d;

struct Varying {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
    @location(1) light: vec2f,
    @location(2) color: vec4f,
    @location(3) @interpolate(flat) kind: u32,
    @location(4) @interpolate(flat) center: vec3f,
}
@vertex fn vertex(@location(0) at: vec3f, @location(1) uv: vec2f, @location(2) light: vec2f,
                  @location(3) color: vec4f, @location(4) kind: u32) -> Varying {
    let d = at - view.eye.xyz;
    // 逆 Z。遠くを 0、手前 5 cm を 1 にする。
    var p = vec4f(dot(d,view.right.xyz)*view.right.w, dot(d,view.up.xyz)*view.up.w, 0.05, dot(d,view.forward.xyz));
    if kind >= 6u { p = vec4f(at, 1.); }
    if kind == 4u { p = vec4f(uv,1.,1.); }
    return Varying(p,uv,light,color,kind,d);
}
fn shade(v: Varying) -> vec4f {
    switch v.kind {
        case 0u: { // マップ。模様は平方根、光は平方根の 1/4 で保持。
            let a = textureSample(image, repeat_filter, v.uv).rgb;
            let l = textureSampleLevel(lighting, linear, v.light, 0.).rgb * 4.;
            return vec4f(a*a*l*l,1.);
        }
        case 1u: { // 人物
            let c = textureSample(image, linear, v.uv).rgb;
            return vec4f(v.color.rgb*c*c*c,1.);
        }
        case 2u, 7u: { // 影、手持ちの武器
            let c = textureSampleLevel(image, linear, v.uv, 0.);
            let a = c.rgb * v.color.rgb;
            return vec4f(a*a*a*4.,c.a);
        }
        case 3u, 8u: {
            let d = 2.*v.uv-1.;
            let f = max(0.,1.-dot(d,d));
            return vec4f(v.color.rgb,v.color.a*f*f);
        }
        case 6u: {
            let d = normalize(view.forward.xyz + view.right.xyz*v.uv.x/view.right.w + view.up.xyz*v.uv.y/view.up.w);
            let sky = mix(view.horizon.rgb,view.zenith.rgb,saturate(d.y));
            return vec4f(sky+view.glow.rgb*pow(max(dot(d,view.sun.xyz),0.),8.),1.);
        }
        default: { return v.color; }
    }
}

@fragment fn fragment(v: Varying) -> @location(0) vec4f {
    return shade(v);
}

// 透明物は描く順序を保つ。煙の手前にある人物や壁には煙を重ねない。
@fragment fn with_smoke(v: Varying) -> @location(0) vec4f {
    if v.kind != 4u { return shade(v); }
    let ray = view.forward.xyz + view.right.xyz*v.uv.x/view.right.w + view.up.xyz*v.uv.y/view.up.w;
    let dir = normalize(ray);
    let radius = v.light.x;
    let mid = dot(v.center,dir);
    let offset = v.center - dir*mid;
    let half_path = sqrt(max(0.,radius*radius-dot(offset,offset)));
    let z = textureLoad(depth,vec2i(v.pos.xy),0);
    let limit = 0.05*length(ray)/max(z,1e-6);
    let start = max(0.,mid-half_path);
    let path = max(0.,min(limit,mid+half_path)-start)/radius;
    let local = dir*start-v.center;
    let grain = sin(dot(local,vec3f(7.,3.,5.))+v.light.y)*sin(dot(local,vec3f(2.,9.,-4.))-v.light.y);
    let density = path*path*(7.+2.*grain);
    let cover = min(1.,1.08*density/(1.+density))*v.color.a;
    return vec4f(v.color.rgb*(1.+0.06*grain),cover);
}
