// マップの面と空。varm の surface（模様 × 焼いた光 × 凹凸）、shade（人物の影）、mirror（床の映り込み）と同じ計算

struct Slab {
    plane: vec4f, // 法線と、法線 · 点
    uv: vec4f,    // Face::uv
    emit: vec4f,  // 照明なら、色の 3 乗根と 1。自分で光る材質なら、1 m に並ぶ glows の点の数（2 を底とする対数）、使う段、0、-1
    skin: vec4f,  // 高さの差を傾きにする割合、つやの強さ（高さ 0 での値と、1 までの増え方）、細かい凹凸の番号（なければ -1）
    glow: vec4f,  // glows の読んでよい範囲（左、上、右、下）
    light: vec4u, // 焼いた光のまとまりの始まり、横に並ぶ数、光の点の間隔の数（横 | 縦 << 16）、つやのある床の番号
}

struct Shade {
    corner: vec4f, // 絵の左上に当たる点と、影の落ちる面の番号
    across: vec4f, // corner からの位置との内積が、絵の上の横の割合になる向きと、絵の番号
    down: vec4f,
    size: vec4f, // 絵の大きさ（画素）。shadows の 1 枚の、左上の一部を使う
}

@group(0) @binding(1) var soft: sampler;
@group(0) @binding(2) var glass: texture_2d<f32>; // 床に映る景色
@group(0) @binding(3) var<storage, read> shades: array<Shade>; // 面の番号の順
@group(0) @binding(4) var shadows: texture_2d_array<f32>; // 残る光の 3 乗根

@group(1) @binding(0) var<storage, read> slabs: array<Slab>;
@group(1) @binding(1) var<storage, read> blocks: array<u32>; // 光の点のまとまりの、lights の上の位置（横 12 ビット、縦 14 ビット）と粗さ
@group(1) @binding(2) var<storage, read> marked: array<u32>; // 面ごとの弾痕の、marks の中の始まり << 16 | 数
@group(1) @binding(3) var<storage, read> marks: array<vec4f>; // 面の上の位置、大きさ、向き
@group(1) @binding(4) var lights: texture_2d_array<f32>;
@group(1) @binding(5) var grains: texture_2d_array<f32>; // 横と縦の傾きと、明るさに出る割合
@group(1) @binding(6) var dome: texture_cube<f32>;
@group(1) @binding(7) var tiled: sampler;
@group(1) @binding(8) var even: sampler; // 高さと凹凸を読む

@group(2) @binding(0) var picture: texture_2d<f32>; // 色と、模様の高さ
@group(2) @binding(1) var glows: texture_2d<f32>;   // 自分で光る強さ

struct Corner {
    @location(0) at: vec3f,
    @location(1) st: vec2f,
    @location(2) face: u32,
}

struct Spot {
    @builtin(position) @invariant at: vec4f,
    @location(0) place: vec3f,
    @location(1) st: vec2f, // 面の上の位置（m）
    @location(2) @interpolate(flat) face: u32,
    @location(3) @interpolate(flat) list: vec2u, // 面に落ちる影の、shades の中の範囲
}

struct Paint {
    @location(0) color: vec4f,
    @location(1) near: vec2f, // 1/z と、霞の区切りの上での位置
}

@vertex fn face(in: Corner) -> Spot {
    // 裏から見る面は描かない
    let plane = slabs[in.face].plane;
    let front = dot(plane.xyz, view.eye.xyz) > plane.w;
    var list = vec2u(0u);
    for (var i = 0u; i < u32(view.floor.z); i++) {
        if (u32(shades[i].corner.w) == in.face) {
            list = vec2u(select(i, list.x, list.y > 0u), i + 1u);
        }
    }
    return Spot(select(vec4f(0.0, 0.0, 0.0, 1.0), seen(in.at), front), in.at, in.st, in.face, list);
}

// 面の上の st に届く光。3 方向ごと
fn baked(light: vec4u, st: vec2f) -> mat3x3f {
    let cells = vec2u(light.z & 0xFFFFu, light.z >> 16u);
    let at = clamp(st * CELLS, vec2f(0.0), vec2f(cells));
    let block = min(vec2u(at), cells - 1u) / BLOCK;
    let word = blocks[light.x + block.y * light.y + block.x];
    let first = vec2f(vec2u(word & 0xFFFu, word >> 12u & 0x3FFFu));
    let uv = (first + 0.5 + (at - vec2f(block * BLOCK)) / f32(1u << (word >> 26u))) / vec2f(textureDimensions(lights));
    return mat3x3f(
        textureSampleLevel(lights, soft, uv, 0, 0.0).rgb,
        textureSampleLevel(lights, soft, uv, 1, 0.0).rgb,
        textureSampleLevel(lights, soft, uv, 2, 0.0).rgb,
    );
}

// 弾痕。色と、つやに掛ける割合
fn struck(face: u32, st: vec2f, pixel: f32) -> vec2f {
    var keep = vec2f(1.0);
    let list = marked[face];
    for (var i = list >> 16u; i < (list >> 16u) + (list & 0xFFFFu); i++) {
        let mark = marks[i];
        let d = (st - mark.xy) / pixel;
        // 1 画素より小さくなる遠さでは、その分薄くする
        let size = max(mark.z / pixel, 0.35);
        let cover = min(mark.z / pixel / size, 1.0);
        if (max(abs(d.x), abs(d.y)) > size * 2.2 + 1.0) {
            continue;
        }
        let angle = atan2(d.y, d.x) + mark.w;
        let edge = 1.0 + sin(angle * 3.0) * 0.14 + sin(angle * 7.0 + mark.w * 5.0) * 0.13;
        let far = length(d) / (size * edge);
        let hole = clamp((0.48 - far) * size * 2.0 + 0.5, 0.0, 1.0);
        let chip = clamp((1.0 - far) * size * 2.0 + 0.5, 0.0, 1.0);
        let dirt = clamp(1.0 - far / 2.2, 0.0, 1.0);
        // 欠けた所は、光の当たる下側を明るくする
        let rim = 1.08 + d.y / (size * edge) * 0.24;
        let shade = mix(mix(1.0 - dirt * 0.07, rim, chip), 0.26, hole);
        keep *= vec2f(1.0 + (shade - 1.0) * cover, 1.0 - dirt * cover);
    }
    return keep;
}

// 人物などの影。色に掛ける割合
fn shaded(list: vec2u, place: vec3f) -> vec3f {
    var keep = vec3f(1.0);
    for (var i = list.x; i < list.y; i++) {
        let p = place - shades[i].corner.xyz;
        let at = vec2f(dot(p, shades[i].across.xyz), dot(p, shades[i].down.xyz));
        if (all(at >= vec2f(0.0)) && all(at <= vec2f(1.0))) {
            let size = shades[i].size.xy;
            keep *= textureSampleLevel(shadows, soft, clamp(at * size, vec2f(0.5), size - 0.5) / SIDE, i32(shades[i].across.w), 0.0).rgb;
        }
    }
    return keep;
}

fn tall(uv: vec2f, level: f32) -> f32 {
    return textureSampleLevel(picture, even, uv, level).a;
}

// lit なら、撃った火などの光も当てる
fn tile(in: Spot, lit: bool) -> vec3f {
    let slab = slabs[in.face];
    let across = dpdx(in.st);
    let down = dpdy(in.st);
    let uv = slab.uv.xz + in.st * slab.uv.yw;
    let texel = textureSampleGrad(picture, tiled, uv, across * slab.uv.yw, down * slab.uv.yw);
    if (slab.emit.w > 0.0) {
        return texel.rgb * slab.emit.rgb;
    }
    // 画面の 1 画素に当たる長さ。CPU の描画の、一番細かい面の絵より細かくはしない
    let sides = vec2f(dot(across, across), dot(down, down));
    let long = max(sides.x, sides.y);
    let pixel = max(sqrt(sqrt(long * max(min(sides.x, sides.y), long * 0.04))), 1.0 / DENSITY);
    // となりとの高さの差から、面の傾きを求める
    let step = slab.uv.yw * pixel;
    let texels = abs(slab.uv.yw) * vec2f(textureDimensions(picture)) * pixel;
    let level = log2(max(texels.x, texels.y));
    let rise = vec2f(
        tall(uv - vec2f(step.x, 0.0), level) - tall(uv + vec2f(step.x, 0.0), level),
        tall(uv - vec2f(0.0, step.y), level) - tall(uv + vec2f(0.0, step.y), level),
    );
    var grain = vec3f(0.0);
    if (slab.skin.w >= 0.0) {
        grain = textureSampleLevel(grains, even, in.st, i32(slab.skin.w), log2(pixel * DENSITY)).xyz;
    }
    let slope = rise * slab.skin.x / pixel + grain.xy;
    // 3 方向それぞれに向いている割合
    let side = slope.y * BASIS.y;
    let faces = max(vec3f(slope.x * BASIS.x, slope.x * -0.5 * BASIS.x + side, slope.x * -0.5 * BASIS.x - side) + BASIS.z, vec3f(0.0));
    // 光の点の間隔より長く伸びた画素では、伸びた向きに何点か平均する。1 点だけでは、遠くの床の影のふちがぎざぎざになる
    let along = select(down, across, sides.x > sides.y);
    let count = clamp(ceil(sqrt(long) * CELLS), 1.0, 8.0);
    var arriving = mat3x3f();
    for (var i = 0.5; i < count; i += 1.0) {
        arriving += baked(slab.light, in.st + along * (i / count - 0.5));
    }
    let weight = faces * faces * ((1.0 + grain.z) / (1.0 + dot(slope, slope)));
    var light = arriving * (weight / count);
    var plain = (arriving[0] + arriving[1] + arriving[2]) / (3.0 * count); // 凹凸のない面に届く光
    if (slab.emit.w < 0.0) {
        let level = max(slab.emit.y, slab.emit.x + log2(pixel * 2.0));
        let own = textureSampleLevel(glows, even, clamp(uv, slab.glow.xy, slab.glow.zw), level).r;
        light += own * (weight.x + weight.y + weight.z);
        plain += own;
    }
    if (lit) {
        light *= 1.0 + min(kindled(in.place, slab.plane) / (plain + DIM), vec3f(MOST));
    }
    let keep = struck(in.face, in.st, pixel);
    let color = texel.rgb * root(light * (1.0 / MAX)) * keep.x * shaded(in.list, in.place);
    if (slab.light.w == 0u || f32(slab.light.w) != view.floor.x) {
        return color;
    }
    // 映り込み。床を浅い角度で見る所ほど強い。つやは、模様の低い所（目地や傷）ほど弱い
    let ray = in.place - view.eye.xyz;
    let steep = max(-ray.y / length(ray), 0.0);
    let part = (BASE + (1.0 - BASE) * pow(1.0 - steep, 5.0)) * view.floor.y;
    let gloss = clamp(slab.skin.y + texel.a * slab.skin.z, 0.0, 1.0) * keep.y;
    let mirrored = textureSampleLevel(glass, soft, in.at.xy / view.size.xy, 0.0).rgb;
    return root(cube(color) + cube(mirrored * gloss) * part);
}

// 奥行きだけを描く
@fragment fn nothing() {
}

@fragment fn paved(in: Spot) -> Paint {
    return Paint(vec4f(tile(in, true), 1.0), vec2f(in.at.z / NEAR, deep(NEAR / in.at.z)));
}

// 床に映る側。床より下は描かない
@fragment fn mirrored(in: Spot) -> @location(0) vec4f {
    let color = tile(in, false);
    if (in.place.y < view.forward.w) {
        discard;
    }
    return vec4f(color, 1.0);
}

struct Beyond {
    @builtin(position) at: vec4f,
    @location(0) way: vec3f,
}

@vertex fn horizon(@builtin(vertex_index) i: u32) -> Beyond {
    return Beyond(vec4f(cover(i), 0.0, 1.0), way(cover(i)));
}

@fragment fn sky(in: Beyond) -> Paint {
    return Paint(vec4f(textureSample(dome, soft, in.way).rgb, 1.0), vec2f(0.0, deep(SKY)));
}

@fragment fn mirrored_sky(in: Beyond) -> @location(0) vec4f {
    return vec4f(textureSample(dome, soft, in.way).rgb, 1.0);
}
