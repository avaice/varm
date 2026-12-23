// 描いた絵の仕上げ。varm の air（霞）、flare（一瞬の明かり）、post（露出、にじみ、色の調子、角の暗さ、粒子）、mirror（ぼかし）と同じ計算

@group(0) @binding(1) var soft: sampler;
@group(0) @binding(2) var scene: texture_2d<f32>; // 描いた色
@group(0) @binding(3) var near: texture_2d<f32>;  // 1/z と、霞の区切りの上での位置
@group(0) @binding(4) var glow: texture_2d<f32>;  // 足す光と、霞や明かりの掛かる割合
@group(0) @binding(5) var air: texture_3d<f32>;   // 目からそこまでに足される光と、奥の光が残る割合
@group(0) @binding(6) var cells: texture_2d<f32>; // 画面を升に分けた明るさ
@group(0) @binding(7) var wide: texture_2d<f32>;  // その半分の細かさのもの
@group(0) @binding(8) var gain: texture_2d<f32>;  // 一瞬の明かりで、升ごとに何倍明るくなるか
@group(0) @binding(9) var grains: texture_2d<f32>;
@group(0) @binding(10) var hud: texture_2d<f32>;
@group(0) @binding(11) var<storage, read> exposure: f32;
@group(0) @binding(12) var<storage, read_write> adapting: f32;
@group(0) @binding(13) var veil: texture_2d<f32>; // 煙などの分の、霞の区切りの上での位置（透け具合を掛けてある）と、透け具合
@group(0) @binding(14) var floors: texture_2d<f32>; // 映している床が見える所

struct Spot {
    @builtin(position) at: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) level: u32,
}

// 画面全体。何番目の絵として描くかで、段を渡す
@vertex fn whole(@builtin(vertex_index) i: u32, @builtin(instance_index) level: u32) -> Spot {
    let at = cover(i);
    return Spot(vec4f(at, 0.0, 1.0), vec2f(at.x * 0.5 + 0.5, 0.5 - at.y * 0.5), level);
}

// 目から、画面の上の uv に見える所までの霞。手に持った物には掛けない
fn haze(uv: vec2f, light: vec3f, share: f32) -> vec3f {
    if (view.floor.w == 0.0) {
        return light;
    }
    let over = textureSampleLevel(veil, soft, uv, 0.0).rg;
    let slice = (textureSampleLevel(near, soft, uv, 0.0).g * (1.0 - over.g) + over.r) * SLICES;
    let fog = textureSampleLevel(air, soft, (vec3f(uv * (NODES - 1.0), slice) + 0.5) / vec3f(NODES, SLICES + 1.0), 0.0);
    return light * mix(1.0, fog.a, share) + fog.rgb * share;
}

fn light(uv: vec2f) -> vec3f {
    return min(cube(textureSampleLevel(scene, soft, uv, 0.0).rgb) * MAX + textureSampleLevel(glow, soft, uv, 0.0).rgb, vec3f(MAX));
}

// 升ごとの明るさの平均と、1/z の平均
@fragment fn shrink(in: Spot) -> @location(0) vec4f {
    var sum = vec4f(0.0);
    for (var i = 0u; i < 256u; i++) {
        let uv = in.uv + ((vec2f(vec2u(i % 16u, i / 16u)) + 0.5) / 16.0 - 0.5) / view.size.zw;
        sum += vec4f(haze(uv, light(uv), textureSampleLevel(glow, soft, uv, 0.0).a), textureSampleLevel(near, soft, uv, 0.0).r);
    }
    return sum / 256.0;
}

var<workgroup> sums: array<f32, 64>;

// 画面の明るさに、目のように少しずつ慣れる。明るい窓に引っ張られすぎないよう、上を抑えて平均する
@compute @workgroup_size(64) fn expose(@builtin(local_invocation_index) id: u32) {
    let size = textureDimensions(cells);
    let count = size.x * size.y;
    var sum = 0.0;
    for (var i = id; i < count; i += 64u) {
        sum += min(dot(textureLoad(cells, vec2u(i % size.x, i / size.x), 0).rgb, vec3f(0.3, 0.6, 0.1)), 0.7);
    }
    sums[id] = sum;
    for (var half = 32u; half > 0u; half >>= 1u) {
        workgroupBarrier();
        if (id < half) {
            sums[id] += sums[id + half];
        }
    }
    if (id == 0u) {
        let goal = clamp(view.look.z / max(sums[0] / f32(count), 0.01), EXPOSURE.x, EXPOSURE.y);
        adapting = mix(adapting, goal, select(view.eye.w, 1.0, adapting == 0.0));
    }
}

struct Lit {
    @location(0) cell: vec4f,
    @location(1) gain: vec4f,
}

// 撃った瞬間の火などが照らす分。暗い所ほど、同じ光でも大きく明るくなる
@fragment fn kindle(in: Spot) -> Lit {
    let cell = textureLoad(cells, vec2i(in.at.xy), 0);
    var sum = vec3f(0.0);
    if (cell.a > 0.0) {
        let at = view.eye.xyz + way(vec2f(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0)) / cell.a;
        for (var i = 0u; i < u32(view.noise.z); i++) {
            let gap = view.lamps[i * 2u].xyz - at;
            sum += view.lamps[i * 2u + 1u].rgb / (dot(gap, gap) + 0.25);
        }
        sum *= PALE * 3.0 / (cell.r + cell.g + cell.b + 0.012);
        sum *= MOST / max(max(sum.r, max(sum.g, sum.b)), MOST);
    }
    return Lit(vec4f(cell.rgb * (1.0 + sum), 1.0), vec4f(1.0 + sum, 1.0));
}

fn cell(at: vec2i) -> vec4f {
    return textureLoad(cells, clamp(at, vec2i(0), vec2i(textureDimensions(cells)) - 1), 0);
}

@fragment fn halve(in: Spot) -> @location(0) vec4f {
    let at = vec2i(in.at.xy) * 2;
    return (cell(at) + cell(at + vec2i(1, 0)) + cell(at + vec2i(0, 1)) + cell(at + vec2i(1, 1))) * 0.25;
}

// 粗い段から順に広げて足し、なだらかなにじみにする
@fragment fn spread(in: Spot) -> @location(0) vec4f {
    var share = SHARE;
    let at = vec2i(in.at.xy);
    var own = cell(at);
    if (in.level == 0u) {
        own = vec4f(0.0);
        for (var i = 0; i < 9; i++) {
            let step = vec2i(i % 3, i / 3) - 1;
            own += cell(at + step) * f32((2 - abs(step.x)) * (2 - abs(step.y))) / 16.0;
        }
    }
    let far = textureSampleLevel(wide, soft, in.at.xy * 0.5 / vec2f(textureDimensions(wide)), 0.0);
    return own * share[in.level] + far * select(1.0, share[4], in.level == 3u);
}

// 床に映る景色をぼかす。縦に 1-2-3-2-1、横に 1-2-1 の割合で、明るさに直して混ぜる。床の見えていない所に写ったものは、
// 壁や物の裏側から見た景色なので、ほとんど混ぜない（混ぜると、壁ぎわの床が光って見える）
@fragment fn blur(in: Spot) -> @location(0) vec4f {
    var sum = vec4f(0.0);
    for (var i = 0; i < 15; i++) {
        let step = vec2i(i % 3 - 1, i / 3 - 2);
        let at = in.uv + vec2f(step) * 2.0 / vec2f(textureDimensions(scene));
        let weight = f32((2 - abs(step.x)) * (3 - abs(step.y))) * select(FAINT, 1.0, textureSampleLevel(floors, soft, at, 0.0).r > 0.99);
        sum += vec4f(cube(textureSampleLevel(scene, soft, at, 0.0).rgb), 1.0) * weight;
    }
    return vec4f(root(sum.rgb / sum.w), 1.0);
}

// 仕上げ
@fragment fn develop(in: Spot) -> @location(0) vec4f {
    let ui = textureLoad(hud, vec2i(in.at.xy), 0);
    if (ui.a == 0.0 || view.size.x == 0.0) {
        return vec4f(ui.rgb, 1.0);
    }
    let share = textureSampleLevel(glow, soft, in.uv, 0.0).a;
    var color = haze(in.uv, light(in.uv) * mix(vec3f(1.0), textureSampleLevel(gain, soft, in.uv, 0.0).rgb, share), share);
    color = mix(color, textureSampleLevel(cells, soft, in.uv, 0.0).rgb, view.look.x);

    // 画面の角を少し暗くし、粒子を足してから、色の調子を決める曲線に通す
    let edge = 1.0 - view.look.w * 0.5 * pow(in.uv * 2.0 - 1.0, vec2f(4.0));
    let grain = textureLoad(grains, vec2i(in.at.xy + view.noise.xy) % GRAIN, 0).r;
    let dense = root(color * exposure * GAIN / MAX) + (grain - 0.5) * view.look.y / 255.0;
    let t = max(1.0 - dense * edge.x * edge.y / TOP, vec3f(0.0));
    let curve = t * (CURVE[0] + t * (CURVE[1] + t * (CURVE[2] + t * CURVE[3])));
    var rgb = clamp(1.0 - (1.0 - LIFT) * curve, vec3f(0.0), vec3f(1.0));
    if (view.noise.w > 0.0) {
        rgb = graded(rgb, in.uv);
    }
    // HUD は、重ねる色と、背景が残る割合
    return vec4f(ui.rgb + rgb * ui.a, 1.0);
}

// オープニングの色。周辺を落とし、赤を少し抑え、暗い所は青緑、明るい所は琥珀へ寄せる。post::Grade と同じ
fn graded(rgb: vec3f, uv: vec2f) -> vec3f {
    let flash = view.scope.x;
    let scope = view.scope.y;
    let size = view.scope.zw;
    let d = uv - 0.5;
    let gain = (1.13 + flash * 0.22) * (1.0 - 0.62 * d.x * d.x - 0.5 * d.y * d.y);
    let p = (rgb * 255.0 - vec3f(13.0, 17.0, 19.0)) * gain + vec3f(3.0, 6.0, 13.0) + flash * vec3f(22.0, 11.0, 2.0);
    let l = clamp(dot(p, vec3f(0.3, 0.59, 0.11)), 0.0, 255.0);
    let u = l / 255.0;
    var clear = 1.0;
    if (scope > 0.0) {
        let s = abs(d * size);
        let edge = scope * 0.94;
        let r = length(s) / (size.y * 0.5);
        clear = clamp((edge - r) * size.y * 0.25, 0.0, 1.0) * (1.0 - 0.55 * min(pow(r / max(edge, 0.01), 6.0), 1.0));
        let thin = 1.2 * size.y / 1080.0 * select(1.0, 3.5, r > 0.45 * scope);
        if (scope <= 1.0 && min(s.x, s.y) < thin && r < edge) {
            clear *= 0.06;
        }
    }
    let rich = vec3f(select(0.92, 0.84, p.r > p.g), 0.92, 0.92);
    let tone = vec3f(-3.0, 2.0, 5.0) * (1.0 - u) * 1.4 + vec3f(7.0, 3.0, -5.0) * u * u * 1.3;
    let v = clamp(l + (p - l) * rich + tone, vec3f(0.0), vec3f(255.0));
    return mix(v / 255.0, view.grade.rgb, view.grade.a) * clear;
}
