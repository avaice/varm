// どのシェーダーの前にも付ける部分。大文字の定数は、CPU の描画と同じ値を pipes.rs が前に書く。
// 色は、明るさ（0〜4）の 3 乗根を 0〜1 にしたもの（varm の light::encode と同じ）で持つ

struct View {
    eye: vec4f,     // 目の位置と、露出が 1 枚の間に近づく割合
    right: vec4f,   // 画面の右の向きと、1 / 右端の傾き
    up: vec4f,      // 画面の上の向きと、1 / 上端の傾き
    forward: vec4f, // 正面の向きと、映る側の絵なら、これより下を描かない高さ
    size: vec4f,    // 描く絵の画素の数と、にじみの升の数
    floor: vec4f,   // 映り込みのある床の番号、映り込みの濃さ、影の数、霞があれば 1
    look: vec4f,    // にじみの割合、粒子の強さ、明るさの目安、角の暗さ
    noise: vec4f,   // 粒子の模様の始まりと、点いている明かりの数と、grade を掛けるなら 1
    grade: vec4f,   // 寄せる色と、その割合
    scope: vec4f,   // 撃った光の強さと、スコープの円の大きさと、出す絵の大きさ（画素）
    dark: vec4f,    // 物の陰を調べてある明かりの、調べた所と、番号（なければ -1）
    lamps: array<vec4f, LAMPS * 2>, // 場所と大きさ、強さと、1 / 届く距離の 2 乗
}

@group(0) @binding(0) var<uniform> view: View;

fn cube(v: vec3f) -> vec3f {
    return v * v * v;
}

fn root(v: vec3f) -> vec3f {
    return pow(max(v, vec3f(0.0)), vec3f(1.0 / 3.0));
}

fn seen(p: vec3f) -> vec4f {
    let d = p - view.eye.xyz;
    // 奥行きは NEAR / z。遠くほど 0 に近い
    return vec4f(dot(d, view.right.xyz) * view.right.w, dot(d, view.up.xyz) * view.up.w, NEAR, dot(d, view.forward.xyz));
}

// 奥行き z の、霞を足し集める区切りの上での位置（0〜1）。varm の air::code と同じ並び方
fn deep(z: f32) -> f32 {
    let least = bitcast<u32>(f32(SHIFT));
    return f32(bitcast<u32>(min(z, FAR) + SHIFT) - least) / f32(bitcast<u32>(f32(FAR + SHIFT)) - least);
}

// 画面を覆う三角形の、画面の上の位置（-1〜1）
fn cover(i: u32) -> vec2f {
    return vec2f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0);
}

// 画面の上の位置（-1〜1）の先の向き。正面の成分が 1
fn way(at: vec2f) -> vec3f {
    return view.forward.xyz + view.right.xyz * (at.x / view.right.w) + view.up.xyz * (at.y / view.up.w);
}
