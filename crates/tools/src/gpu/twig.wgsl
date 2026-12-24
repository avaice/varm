// 木や生け垣の枝先。どこに、どの向きで、どの明るさで描くかは、CPU の描画と同じく varm の twigs（Canopy）が決めてある

struct Twig {
    rect: vec4f, // 描く範囲（画素）
    turn: vec4f, // 右へ、下へ 1 画素進むごとに、絵の上で進む量
    at: vec4f,   // 範囲の左上の角での、絵の上の位置と、1/z と、絵の番号
    color: vec4f, // 掛ける光
}

@group(1) @binding(0) var<storage, read> twigs: array<Twig>; // 遠い順
@group(1) @binding(1) var leaves: texture_2d_array<f32>; // 濃さを掛けた色と、濃さ

struct Leaf {
    @builtin(position) at: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) id: u32,
}

struct Cover {
    @location(0) color: vec4f,
    @location(1) near: vec4f, // 1/z と、霞の区切りの上での位置に、濃さを掛けたもの。最後が濃さ
}

@vertex fn sprig(@builtin(vertex_index) i: u32, @builtin(instance_index) id: u32) -> Leaf {
    let own = twigs[id];
    let side = vec2f(f32(i & 1u), f32(i >> 1u)) * (own.rect.zw - own.rect.xy);
    let place = (own.rect.xy + side) / view.size.xy;
    let uv = own.at.xy + own.turn.xy * side.x + own.turn.zw * side.y;
    return Leaf(vec4f(place.x * 2.0 - 1.0, 1.0 - place.y * 2.0, NEAR * own.at.z, 1.0), uv, id);
}

@fragment fn leafy(in: Leaf) -> Cover {
    let own = twigs[in.id];
    let texel = textureSample(leaves, soft, in.uv, i32(own.at.w));
    return Cover(vec4f(texel.rgb * own.color.rgb, texel.a), vec4f(own.at.z, deep(1.0 / own.at.z), 0.0, 1.0) * texel.a);
}
