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
@group(0) @binding(4) var wrap: sampler;
@group(0) @binding(5) var cloud: texture_2d<f32>;
@group(0) @binding(6) var flare: texture_2d<f32>;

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

// 奥行き z にある物の色を重ねる
fn mixed(color: vec3f, part: f32, z: f32) -> Light {
    let left = 1.0 - part;
    return Light(vec4f(color * part, part), vec4f(0.0, 0.0, 0.0, 1.0 - left * left * left), vec4f(deep(z) * part, part, 0.0, part));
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
    let wall = textureLoad(near, vec2i(in.at.xy), 0).r;
    let clear = select(clamp((own.a.w - wall) * own.b.x + 0.3, 0.0, 1.0), 1.0, own.b.x == 0.0);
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
    let clear = mix(own.a.z, own.b.z, t) > textureLoad(near, vec2i(in.at.xy), 0).r;
    return added(own.c.rgb * select(0.0, part, clear));
}

// 銃口の火。a は真ん中の位置と、絵の上での進み方
@fragment fn flash(in: Spot) -> Light {
    let own = strokes[in.id];
    let p = in.at.xy - own.a.xy;
    let at = vec2f(p.x * own.a.z - p.y * own.a.w, p.x * own.a.w + p.y * own.a.z) / FLARE + 0.5;
    return added(cube(textureSampleLevel(flare, soft, at, 0.0).rgb) * MAX * own.b.x);
}

// 煙。いくつかの球を重ね、目から見て通り抜ける長さだけ濃くする。a は場所と半径、b は濃さ、始まってからの時間、使う最初の球、c は色
@fragment fn smoke(in: Spot) -> Light {
    let own = strokes[in.id];
    let screen = in.at.xy / view.size.xy;
    let ray = way(vec2f(screen.x * 2.0 - 1.0, 1.0 - screen.y * 2.0));
    let long = dot(ray, ray);
    let center = view.eye.xyz - own.a.xyz;
    let radius = own.a.w;
    var lumps = LUMPS;
    var lengths = array<f32, 5>();
    var front = 1e9;
    var back = 0.0;
    for (var i = u32(own.b.z); i < 5u; i++) {
        let lump = lumps[i * 2u];
        let out = center - lump.xyz * radius;
        let size = lump.w * radius;
        let b = dot(ray, out);
        let root = sqrt(max(b * b - long * (dot(out, out) - size * size), 0.0));
        let start = max((-b - root) / long, 0.0);
        let through = max((root - b) / long - start, 0.0);
        if (through > 0.0) {
            front = min(front, start);
            back = max(back, start + through);
        }
        lengths[i] = through * through * long * 9.0 / (size * size);
    }
    if (front > 1e8) {
        discard;
    }
    // 入る所の高さとムラで、明るさと濃さを変える
    let p = center + ray * front;
    let flat = vec2f(p.x + p.z * 0.6, p.y + p.z * 0.45);
    let rough = textureSampleLevel(cloud, wrap, (flat * 17.0 + own.b.y * vec2f(2.0, -3.5) + 0.5) / CLOUD, 0.0).b;
    let fine = textureSampleLevel(cloud, wrap, (flat * 39.0 + own.b.y * vec2f(-3.0, -7.0) + 0.5) / CLOUD, 0.0).g;
    let spot = rough * 0.68 + fine * 0.32;
    let grain = 0.12 + spot * spot * 3.2;
    var through = 1.0;
    var lit = 0.0;
    var sum = 1e-6;
    for (var i = u32(own.b.z); i < 5u; i++) {
        let dense = lengths[i] * grain;
        through *= 1.0 + dense;
        lit += dense * lumps[i * 2u + 1u].x;
        sum += dense;
    }
    let part = min((1.0 - 1.0 / through) * 1.08, 1.0) * own.b.x;
    let shade = clamp(0.66 + p.y * 0.16 / radius + spot * 0.34, 0.2, 1.1) * lit / sum;
    // 面が煙の中にあれば、そこまでの分だけ濃くする
    let wall = 1.0 / max(textureLoad(near, vec2i(in.at.xy), 0).r, 1e-4);
    let clear = clamp((wall - front) * 2.2 / max(back - front, 0.05), 0.0, 1.0);
    // 霞は、煙の手前の側までの分を掛ける
    return mixed(own.c.rgb * min(shade, 1.4), part * clear, max(dot(own.a.xyz - view.eye.xyz, view.forward.xyz) - radius * 0.5, 0.0));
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
