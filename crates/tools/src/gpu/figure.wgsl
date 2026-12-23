// 動く物の形。varm の figure（頂点ごとに光を当て、模様に掛ける）と同じ計算

struct Draw {
    base: vec4f, // 関節の位置と、色の表（paints）の始まり
    right: vec4f,
    up: vec4f,
    forward: vec4f,
    soft: vec4f,
    hard: vec4f,
    sun: vec4f, // 強い光の来る向き
}

@group(0) @binding(1) var soft: sampler;
@group(1) @binding(0) var<storage, read> draws: array<Draw>;
@group(1) @binding(1) var<storage, read> paints: array<vec4f>; // 材質ごとの反射率と、つやの強さ
@group(2) @binding(0) var skin: texture_2d<f32>;

struct Corner {
    @location(0) at: vec3f,
    @location(1) normal: vec4f,
    @location(2) uv: vec2u,
    @location(3) look: vec4u, // 材質の番号と、濃さ
}

struct Spot {
    @builtin(position) at: vec4f,
    @location(0) color: vec3f,
    @location(1) uv: vec2f,
    @location(2) @interpolate(perspective, centroid) inner: vec2f, // ふちの画素でも形の内側になる位置。となりの切れ端の色を拾わない
    @location(3) high: f32,
}

struct Paint {
    @location(0) color: vec4f,
    @location(1) near: vec2f,
}

@vertex fn body(in: Corner, @builtin(instance_index) id: u32) -> Spot {
    let own = draws[id];
    let axes = mat3x3f(own.right.xyz, own.up.xyz, own.forward.xyz);
    let place = own.base.xyz + axes * in.at;
    let normal = axes * in.normal.xyz;
    let paint = paints[u32(own.base.w) + in.look.x];
    // ふちは、後ろの光が回り込んで少し明るい
    let rim = 1.0 + min(dot(normal, view.forward.xyz), 0.0);
    let above = 0.56 + 0.44 * normal.y + 0.1 * rim * rim;
    let lit = max(dot(normal, own.sun.xyz), 0.0);
    let gloss = pow(max(dot(normal, normalize(own.sun.xyz - view.forward.xyz)), 0.0), 16.0) * paint.w;
    let light = paint.rgb * (own.soft.rgb * above + own.hard.rgb * lit + wrapped(place, normal)) + own.hard.rgb * gloss;
    let color = min(root(light * (f32(in.look.y) / 255.0 / MAX)), vec3f(1.0)) * CALM;
    let uv = vec2f(in.uv) / 65536.0;
    return Spot(seen(place), color, uv, uv, place.y);
}

fn skinned(in: Spot) -> vec4f {
    return vec4f(textureSampleGrad(skin, soft, in.inner, dpdx(in.uv), dpdy(in.uv)).rgb * in.color, 1.0);
}

@fragment fn painted(in: Spot) -> Paint {
    return Paint(skinned(in), vec2f(in.at.z / NEAR, deep(NEAR / in.at.z)));
}

// 床に映る側
@fragment fn mirrored(in: Spot) -> @location(0) vec4f {
    let color = skinned(in);
    if (in.high < view.forward.w) {
        discard;
    }
    return color;
}
