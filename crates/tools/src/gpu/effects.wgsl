// マップと人物の上に重ねる、煙、火、光る線、雪や埃、手に持った物。varm の objects、held と同じ計算。
// 色を混ぜるものは color に重ね、光を足すものは glow に足しておいて、仕上げで合わせる

struct Stroke {
    rect: vec4f, // 描く範囲（画素）
    a: vec4f,
    b: vec4f,
    c: vec4f,
}

@group(0) @binding(1) var soft: sampler;
@group(0) @binding(2) var<storage, read> strokes: array<Stroke>;
@group(0) @binding(3) var near: texture_2d<f32>;
@group(0) @binding(4) var flare: texture_2d<f32>;
// 混ぜる前の、画素の中の点ごとの、色と 1/z
@group(0) @binding(8) var colors: texture_multisampled_2d<f32>;
@group(0) @binding(9) var depths: texture_multisampled_2d<f32>;

struct Spot {
    @builtin(position) at: vec4f,
    @location(0) @interpolate(flat) id: u32,
}

struct Light {
    @location(0) color: vec4f, // 透け具合を掛けた色と、透け具合
    @location(1) glow: vec4f,  // 足す光と、前からある光を弱める割合
    @location(2) veil: vec4f,  // 霞の区切りの上での位置に透け具合を掛けたもの、透け具合、-、透け具合
}

fn corner(rect: vec4f, i: u32) -> vec4f {
    let p = vec2f(select(rect.x, rect.z, (i & 1u) == 1u), select(rect.y, rect.w, i > 1u)) / view.size.xy;
    return vec4f(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
}

// 奥行き z にある物の色を重ねる。前に足した光も、その分だけ隠れる。色は明るさの 3 乗根のまま混ぜるので、覆う物が
// 明るいほど、光は多く残る。残る割合は光の強さでも変わるが、銃の火くらい（3 乗根で 0.8）とみなす
fn mixed(color: vec3f, part: f32, z: f32) -> Light {
    let own = dot(color, vec3f(0.3, 0.6, 0.1)) * part / 0.8;
    let sum = 1.0 - part + own;
    let left = clamp(sum * sum * sum - own * own * own, 0.0, 1.0);
    return Light(vec4f(color * part, part), vec4f(0.0, 0.0, 0.0, 1.0 - left), vec4f(deep(z) * part, part, 0.0, part));
}

// 画素の中で、1/z が z の物より奥にある割合。人物のふちでは、後ろの火や煙は、人物の外の点にだけ掛かる
fn clear(at: vec4f, z: f32) -> f32 {
    var sum = 0.0;
    for (var i = 0; i < SAMPLES; i++) {
        sum += select(0.0, 1.0, z > textureLoad(depths, vec2i(at.xy), i).r);
    }
    return sum / f32(SAMPLES);
}

fn added(light: vec3f) -> Light {
    return Light(vec4f(0.0), vec4f(light, 0.0), vec4f(0.0));
}

@vertex fn stroke(@builtin(vertex_index) i: u32, @builtin(instance_index) id: u32) -> Spot {
    return Spot(corner(strokes[id].rect, i), id);
}

// 雪や埃。小さいので、真ん中の 1 点だけで、物の裏に隠れるかを決める
@vertex fn mote(@builtin(vertex_index) i: u32, @builtin(instance_index) id: u32) -> Spot {
    let own = strokes[id];
    let hidden = textureLoad(near, vec2i(own.a.xy), 0).r > own.a.w;
    return Spot(select(corner(own.rect, i), vec4f(0.0, 0.0, 0.0, 1.0), hidden), id);
}

// 床に映る電球。映る側の絵を描く間に重ねるので、隠れるかは奥行きの絵で決まる
@vertex fn glint(@builtin(vertex_index) i: u32, @builtin(instance_index) id: u32) -> Spot {
    let at = corner(strokes[id].rect, i);
    return Spot(vec4f(at.xy, NEAR * strokes[id].a.w, 1.0), id);
}

@fragment fn sparkle(in: Spot) -> @location(0) vec4f {
    let own = strokes[in.id];
    let d = (in.at.xy - own.a.xy) / own.a.z;
    let part = max(1.0 - dot(d, d), 0.0);
    return vec4f(root(own.c.rgb * (part * part * own.b.y / MAX)), 1.0);
}

// ふちのぼけた丸。a は真ん中の位置、半径、1/z。b は、面との奥行きの差に掛ける割合（0 なら比べない）、濃さ、光なら 1
@fragment fn blot(in: Spot) -> Light {
    let own = strokes[in.id];
    let d = (in.at.xy - own.a.xy) / own.a.z;
    let part = max(1.0 - dot(d, d), 0.0);
    // 壁や床にめり込む所は、だんだん薄くする
    var clear = 0.0;
    for (var i = 0; i < SAMPLES; i++) {
        let wall = textureLoad(depths, vec2i(in.at.xy), i).r;
        clear += select(clamp((own.a.w - wall) * own.b.x + 0.3, 0.0, 1.0), 1.0, own.b.x == 0.0) / f32(SAMPLES);
    }
    let cover = part * part * own.b.y * clear;
    if (own.b.z > 0.0) {
        return added(own.c.rgb * cover);
    }
    return mixed(own.c.rgb, cover, 1.0 / own.a.w);
}

// 光る線。a と b は、両端の位置と 1/z。a.w は太さの半分
@fragment fn trail(in: Spot) -> Light {
    let own = strokes[in.id];
    let along = own.b.xy - own.a.xy;
    let p = in.at.xy - own.a.xy;
    let t = clamp(dot(p, along) / max(dot(along, along), 1e-3), 0.0, 1.0);
    let gap = p - along * t;
    let part = max(1.0 - dot(gap, gap) / (own.a.w * own.a.w), 0.0);
    return added(own.c.rgb * part * clear(in.at, mix(own.a.z, own.b.z, t)));
}

// 銃口の火。a は真ん中の位置、1/z、強さ、b は右と下へ 1 画素進むごとに絵（-1〜1）の上で進む量、c.x は絵の段
@fragment fn flash(in: Spot) -> Light {
    let own = strokes[in.id];
    let p = in.at.xy - own.a.xy;
    let at = (own.b.xy * p.x + own.b.zw * p.y) * 0.5 + 0.5;
    let light = cube(textureSampleLevel(flare, soft, at, own.c.x).rgb) * MAX * own.a.w;
    return added(light * clear(in.at, own.a.z));
}

// 爆発の煙と炎、煙玉の煙。varm の puff と同じ計算。もくもくした塊の絵を、手前から順に別の絵（heap）に重ねておき、
// 最後に、壁や床にめり込む所を薄くして、画面に重ねる

struct Cloud {
    rect: vec4f, // 画面で描く範囲（画素）
    fold: vec4f, // heap の 1 画素の、画面での幅、画面の 1 画素の、heap の上での割合（横と縦）、全体の濃さ
    core: vec4f, // 芯の真ん中と、煙の半径。芯のない、爆発の煙なら、半径は 0
    deep: vec4f, // 霞を掛ける奥行き、床から目までの高さ、一番先に重ねる煙なら 1
    base: vec4f, // 芯の色。画面の左上の角での色と、右と下へ 1 画素進むごとの違いと、色の範囲
    across: vec4f,
    down: vec4f,
    low: vec4f,
    high: vec4f,
}

struct Daub {
    place: vec4f, // 塊の真ん中（画素）、半径、濃さ
    turn: vec4f,  // 右へ 1 画素進むごとに、絵の上で進む割合（横、縦）、絵の番号（芯なら -1）、段
    base: vec4f,  // 色と、1/z
    right: vec4f, // 絵の右を向いた所の色から base を引いたものと、芯より手前なら 1
    up: vec4f,    // 上の、同じものと、clouds の番号
    gain: vec4f,  // 火の色を求める割合と、引く値
    loss: vec4f,
}

@group(0) @binding(5) var lumps: texture_2d_array<f32>; // 塊の絵。表面の向き（青と緑）、火の見えやすさ（赤）、濃さ
@group(0) @binding(6) var<storage, read> daubs: array<Daub>;
@group(0) @binding(7) var<storage, read> clouds: array<Cloud>;

struct Heap {
    @location(0) color: vec4f, // 透け具合を掛けた色と、透け具合
    @location(1) near: vec4f,  // 透け具合を掛けた 1/z と、芯より手前の透け具合
}

// 視線 ray が、煙の半径の part 倍の球に入る所と出る所の奥行き。外れた視線でも、厚みの半分の 2 乗が least はあることにする
fn crossing(cloud: Cloud, ray: vec3f, part: f32, least: f32) -> vec2f {
    let out = view.eye.xyz - cloud.core.xyz;
    let size = cloud.core.w * part;
    let long = dot(ray, ray);
    let toward = -dot(ray, out);
    let half = sqrt(max(toward * toward - long * (dot(out, out) - size * size), least * long));
    return max((toward + vec2f(-half, half)) / long, vec2f(0.0));
}

fn looking(at: vec2f) -> vec3f {
    return way(vec2f(at.x / view.size.x * 2.0 - 1.0, 1.0 - at.y / view.size.y * 2.0));
}

@vertex fn daub(@builtin(vertex_index) i: u32, @builtin(instance_index) id: u32) -> Spot {
    let own = daubs[id];
    let corner = own.place.xy + (vec2f(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0) * own.place.z;
    let at = corner * clouds[u32(own.up.w)].fold.yz;
    return Spot(vec4f(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0), id);
}

@fragment fn heaped(in: Spot) -> Heap {
    let own = daubs[in.id];
    let cloud = clouds[u32(own.up.w)];
    let at = in.at.xy * cloud.fold.x;
    var color: vec3f;
    var part: f32;
    if (own.turn.z < 0.0) {
        // 芯。塊の間を埋めて、決まった範囲の向こうを必ず隠す
        let ray = looking(at);
        let ends = crossing(cloud, ray, SOLID, 0.0);
        let through = ends.y - ends.x;
        let size = 2.0 * cloud.core.w * SOLID;
        let thin = 1.0 - min(through * through * dot(ray, ray) / (size * size * SHUT), 1.0);
        part = 1.0 - thin * thin;
        color = clamp(cloud.base.rgb + cloud.across.rgb * at.x + cloud.down.rgb * at.y, cloud.low.rgb, cloud.high.rgb);
    } else {
        let d = at - own.place.xy;
        let turned = vec2f(d.x * own.turn.x + d.y * own.turn.y, d.y * own.turn.x - d.x * own.turn.y) + 0.5;
        let texel = textureSampleLevel(lumps, soft, turned, i32(own.turn.z), own.turn.w);
        let normal = texel.bg * (255.0 / 128.0) - 1.0;
        let smoke = max(own.base.rgb + own.right.rgb * normal.x + own.up.rgb * normal.y, vec3f(0.0));
        let fire = clamp(texel.r * own.gain.rgb - own.loss.rgb, vec3f(0.0), vec3f(1.0));
        // 2 つの光の和の 3 乗根の、およその値
        color = min(max(smoke, fire) + min(smoke, fire) / 8.0, vec3f(1.0));
        part = texel.a;
    }
    part *= own.place.w;
    return Heap(vec4f(color * part, part), vec4f(own.base.w * part, 0.0, 0.0, part * own.right.w));
}

@group(1) @binding(0) var heap: texture_2d<f32>;
@group(1) @binding(1) var heap_near: texture_2d<f32>;

@vertex fn cloud(@builtin(vertex_index) i: u32, @builtin(instance_index) id: u32) -> Spot {
    return Spot(corner(clouds[id].rect, i), id);
}

@fragment fn billow(in: Spot) -> Light {
    let own = clouds[in.id];
    let uv = in.at.xy * own.fold.yz;
    let sum = textureSampleLevel(heap, soft, uv, 0.0);
    let back = textureSampleLevel(heap_near, soft, uv, 0.0);
    // 煙の見え始める奥行きと、そこから 1 m 奥へ行くごとに見える割合
    var front = sum.a / max(back.r, 1e-6) - SOFT.y;
    var gain = 1.0 / SOFT.x;
    if (own.core.w > 0.0) {
        let ray = looking(in.at.xy);
        let near_side = crossing(own, ray, SOLID, 0.0).x;
        // 手前に塊のある所では塊のふちから、ない所では芯の表面から、向こうが隠れ始める。床との境目が、塊の形にまだらになる
        let ends = crossing(own, ray, REACH, own.core.w * own.core.w * 0.16);
        let hidden = ends.x + (ends.y - ends.x) / DEEP;
        front = min(mix(near_side, ends.x, back.a), hidden - FADE);
        // 床に当たる視線は、そこまで
        let bottom = select(1e6, own.deep.y / max(-ray.y, 1e-3), ray.y < -1e-3);
        gain = 1.0 / max((min(hidden, bottom) - front) * 0.9, FADE);
    }
    // 点ごとに、煙の掛かる割合と、その点の元の色を調べる
    var seen = 0.0;
    var whole = vec3f(0.0);
    var hid = vec3f(0.0);
    for (var i = 0; i < SAMPLES; i++) {
        let wall = 1.0 / max(textureLoad(depths, vec2i(in.at.xy), i).r, 1e-6);
        let part = clamp((wall - front) * gain, 0.0, 1.0);
        let old = textureLoad(colors, vec2i(in.at.xy), i).rgb;
        seen += part;
        whole += old;
        hid += old * part;
    }
    // 混ぜた後の色に重ねると、掛からない点の色まで隠れ、掛かる点の元の色が残る。その差を、煙の色に足しておく
    let shift = select(vec3f(0.0), whole / f32(SAMPLES) - hid / max(seen, 1e-3), own.deep.z > 0.0);
    let color = clamp(sum.rgb / max(sum.a, 1e-4) + shift, vec3f(0.0), vec3f(1.0));
    return mixed(color, sum.a * seen / f32(SAMPLES) * own.fold.w, own.deep.x);
}

struct Grip {
    place: vec4f, // 画面の上の左と上、1 / 画面の上での絵の大きさ（画素）
    label: vec4f, // 絵の上の、ラベルの範囲の左と上、1 / 大きさ。0 なら、ない
    tint: vec4f,  // 掛ける明るさの 3 乗根
    weights: array<vec4f, LAYERS>, // 光の来る向きごとの絵に掛ける割合
}

@group(1) @binding(0) var<storage, read> grips: array<Grip>;
@group(1) @binding(1) var layers: texture_2d_array<f32>;
@group(1) @binding(2) var label: texture_2d<f32>;

@vertex fn hand(@builtin(vertex_index) i: u32, @builtin(instance_index) id: u32) -> Spot {
    let place = grips[id].place;
    // 下は画面の端まで続ける
    return Spot(corner(vec4f(place.xy, place.x + 1.0 / place.z, max(view.size.y, place.y + 1.0 / place.w)), i), id);
}

@fragment fn held(in: Spot) -> Light {
    let id = in.id;
    let place = grips[id].place;
    let at = (in.at.xy - place.xy) * place.zw;
    var sum = vec3f(0.0);
    var cover = 0.0;
    for (var i = 0u; i < LAYERS; i++) {
        let texel = textureSampleGrad(layers, soft, at, i, vec2f(place.z, 0.0), vec2f(0.0, place.w));
        sum += cube(texel.rgb) * grips[id].weights[i].rgb;
        // 透け具合は、最初の 1 枚だけが持つ
        cover = select(cover, texel.a, i == 0u);
    }
    var color = min(root(sum) * grips[id].tint.rgb, vec3f(1.0));
    let on = (at - grips[id].label.xy) * grips[id].label.zw;
    if (grips[id].label.z > 0.0 && all(on > vec2f(0.0)) && all(on < vec2f(1.0))) {
        color *= textureSampleLevel(label, soft, on, 0.0).rgb;
    }
    return Light(vec4f(color, cover), vec4f(0.0, 0.0, 0.0, cover), vec4f(0.0));
}
