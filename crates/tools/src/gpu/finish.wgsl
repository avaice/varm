struct View {
    eye: vec4f, right: vec4f, up: vec4f, forward: vec4f,
    horizon: vec4f, zenith: vec4f, sun: vec4f, glow: vec4f,
    grade: vec4f, options: vec4f,
}
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var scene: texture_2d<f32>;
@group(0) @binding(2) var hud: texture_2d<f32>;
@group(0) @binding(3) var linear: sampler;
@group(0) @binding(4) var<storage,read> exposure: f32;
@vertex fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    return vec4f(f32(index & 1u)*4.-1., f32(index >> 1u)*4.-1., 0., 1.);
}
@fragment fn fragment(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let uv = pos.xy / vec2f(textureDimensions(hud));
    let ui = textureLoad(hud, vec2i(pos.xy), 0);
    if view.options.w == 0. || ui.a == 0. { return vec4f(ui.rgb,1.); }
    var c = textureSampleLevel(scene,linear,uv,0.).rgb;
    if view.options.x > 0. {
        let p = 3./vec2f(textureDimensions(scene));
        let q = vec2f(p.x,-p.y);
        let blur = textureSampleLevel(scene,linear,uv+p,0.).rgb + textureSampleLevel(scene,linear,uv-p,0.).rgb
                 + textureSampleLevel(scene,linear,uv+q,0.).rgb + textureSampleLevel(scene,linear,uv-q,0.).rgb;
        c += max(blur-vec3f(1.6),vec3f(0.))*0.0225;
    }
    c *= vec3f(1.04,1.,0.93)*exposure;
    let film = saturate(c*(2.51*c+0.03)/(c*(2.43*c+0.59)+0.14));
    var rgb = pow(film,vec3f(1./2.2));
    rgb = mix(rgb*(1.+view.options.y*0.22),view.grade.rgb,view.grade.a);
    if view.options.z > 0. {
        let d = abs(pos.xy-vec2f(textureDimensions(hud))*0.5);
        if length(d)>f32(textureDimensions(hud).y)*view.options.z*0.47 ||
            (view.options.z<=1. && min(d.x,d.y)<1.) { rgb = vec3f(0.); }
    }
    // HUD は合成済みの RGB と、背景が残る割合。
    return vec4f(ui.rgb + rgb*ui.a,1.);
}
