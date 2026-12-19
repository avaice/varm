// 画面全体から 64 × 32 点だけ読み、1 ワークグループで露出を更新する。
@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var<storage,read_write> exposure: f32;
@group(0) @binding(2) var<uniform> timing: vec4f;
var<workgroup> sums: array<f32,128>;

@compute @workgroup_size(128)
fn expose(@builtin(local_invocation_index) i: u32) {
    var sum = 0.;
    for (var j = i; j < 2048u; j += 128u) {
        let uv = (vec2f(f32(j%64u),f32(j/64u))+0.5)/vec2f(64.,32.);
        let rgb = textureLoad(scene,vec2i(uv*vec2f(textureDimensions(scene))),0).rgb;
        sum += min(0.7,dot(rgb,vec3f(0.30,0.60,0.10)));
    }
    sums[i] = sum;
    for (var step = 64u; step > 0u; step >>= 1u) {
        workgroupBarrier();
        if i<step { sums[i] += sums[i+step]; }
    }
    if i==0u {
        let goal = clamp(0.17/max(0.01,sums[0]/2048.),0.4,4.);
        exposure = mix(exposure,goal,select(timing.w,1.,exposure==0.));
    }
}
