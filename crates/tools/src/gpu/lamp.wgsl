// 絵の 1 枚の間だけ点く明かり。撃った火や爆発が、まわりを照らす。varm の flare と同じ計算

@group(0) @binding(5) var dark: texture_2d<f32>; // 爆発の真ん中から見た、まわりの物までの距離（flare::Dark）

// 爆発の光が、向きが normal の面の上の点 p に届く割合
fn open(p: vec3f, normal: vec3f) -> f32 {
    let out = p - view.dark.xyz;
    let gap = out + normal * (0.04 + 0.08 * length(out));
    let own = length(gap);
    // 全部の向きを、八面体にして正方形に開いてある
    let flat = gap.xz / max(abs(gap.x) + abs(gap.y) + abs(gap.z), 1e-6);
    let under = (1.0 - abs(flat.yx)) * select(vec2f(-1.0), vec2f(1.0), flat >= vec2f(0.0));
    let at = clamp((select(flat, under, gap.y < 0.0) + 1.0) * ROUND * 0.5 - 0.5, vec2f(0.0), vec2f(ROUND - 1.01));
    let first = vec2i(at);
    let part = at - floor(at);
    let far = vec4f(
        textureLoad(dark, first, 0).r,
        textureLoad(dark, first + vec2i(1, 0), 0).r,
        textureLoad(dark, first + vec2i(0, 1), 0).r,
        textureLoad(dark, first + vec2i(1, 1), 0).r,
    );
    let near = clamp((far - own) / (0.1 + own * 0.03) + 1.0, vec4f(0.0), vec4f(1.0));
    return mix(mix(near.x, near.y, part.x), mix(near.z, near.w, part.x), part.y);
}

// 明かり i が、距離の 2 乗 far の所へ届く強さ
fn reaching(i: u32, far: f32) -> vec3f {
    let lamp = view.lamps[i * 2u];
    let power = view.lamps[i * 2u + 1u];
    let fade = max(1.0 - far * power.w, 0.0);
    return power.rgb * (fade * fade / (far + lamp.w * lamp.w));
}

// マップの面の点 place に届く光。plane は、面の法線と、法線 · 点
fn kindled(place: vec3f, plane: vec4f) -> vec3f {
    var sum = vec3f(0.0);
    for (var i = 0u; i < u32(view.noise.z); i++) {
        let lamp = view.lamps[i * 2u].xyz;
        let gap = lamp - place;
        let far = dot(gap, gap);
        let light = reaching(i, far);
        if (light.r + light.g + light.b == 0.0) {
            continue;
        }
        let high = max(dot(plane.xyz, lamp) - plane.w, 0.0);
        var direct = high * (1.0 - REST) / sqrt(max(far, 1e-4));
        if (f32(i) == view.dark.w) {
            direct *= open(place, plane.xyz);
        }
        sum += light * (REST + direct);
    }
    return sum;
}

// 人物などの、向きが normal の点 place に届く光
fn wrapped(place: vec3f, normal: vec3f) -> vec3f {
    var sum = vec3f(0.0);
    for (var i = 0u; i < u32(view.noise.z); i++) {
        let gap = view.lamps[i * 2u].xyz - place;
        let far = dot(gap, gap);
        let toward = gap / sqrt(max(far, 1e-4));
        var direct = max(dot(toward, normal), 0.0) * (1.0 - WRAP);
        if (f32(i) == view.dark.w) {
            direct *= open(place, toward);
        }
        sum += reaching(i, far) * (WRAP + direct);
    }
    return sum;
}
