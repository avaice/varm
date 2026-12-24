# VARM のキャラを、GLB から作る共通の処理。Blender の中で読み込んで使う:
#   path = '<repo>/crates/tools/cast/varm_cast.py'
#   ns = {'__file__': path}; exec(compile(open(path).read(), path, 'exec'), ns)
#   ns['survey'](GLB)                 # 大きさ・色・腕の位置を調べる（設定を書く前）
#   ns['prepare']('<名前>', GLB)        # 読み込み・腕を構える・作業用の形
#   ns['preview']()                   # 部位の分け方を色で見る（設定を直したら何度でも）
#   ns['build']()                     # 段階・UV・焼き付け・表情・build/cast/<名前>.kpc（detail.py の元になる）
# キャラごとの値は cast/<名前>.py に書く（shiori.py が例）
# 座標は Blender のまま（Z が上、-Y が前、キャラの右手が -X）。単位は m
import os
import time
from types import SimpleNamespace

import numpy as np

try:
    import bmesh
    import bpy
except ImportError:
    pass  # detail.py は、設定と腕を曲げる計算だけを、Blender の外で使う

HERE = os.path.dirname(__file__) + '/'
REPO = os.path.normpath(HERE + '../../..') + '/'
TEXTURES = '/private/tmp/kingy-cast/'

PARTS = ['UPPER', 'HEAD', 'LOCKS', 'SKIRT', 'SHIN', 'SHOE']
UPPER, HEAD, LOCKS, SKIRT, SHIN, SHOE, THIGH = range(7)

# VARM の関節（bin/models.rs, body.rs と同じ値。VARM の座標）
WAIST = np.array([0.0, 1.06, 0.0])
NECK = np.array([0.0, 1.48, 0.01])
KNOT = np.array([0.0, 1.64, 0.0])
HIP_Y = 0.91
# 材質（cast.rs の番号）。HAIR は弾が当たらない
CLOTH, HAIR, SKIN, LEATHER = 0, 3, 5, 8

# 作業用の形に対する面の割合、絵の大きさ、消す離れ島の大きさ（m）。メモリは 1 人約 3 MB
LEVELS = [(0.10, 1024, 0.0), (0.035, 512, 0.02), (0.011, 384, 0.05), (0.0045, 384, 0.09)]
# UV の切り方（smart_project の角度、ならす回数、吸収する島の面数）。粗い段階は小さい島ばかりなので、吸収の基準を下げる
UNWRAP = [(80, 20, 20), (80, 20, 20), (75, 5, 8)]
# 重ねない組（スカートの裾と脚はつながっていないので、重ねると脚の動きについていかない面が出る）
APART = {SKIRT: (SHIN, SHOE), SHIN: (SKIRT,), SHOE: (SKIRT,)}
WORK_FACES = 400_000  # 作業用の形の面の数
FACE_SIZE = 512       # 表情を描く大きさ
FACE_TILE = 128       # しまう大きさ
FACE_OFFSET = 0.0015  # 表情の面を、頭の面から浮かせる距離（m）


# ---- キャラごとの設定 ----

def colors_none(col):
    return np.zeros(len(col), bool)


def skin_default(col):
    r, g, b = col[:, 0], col[:, 1], col[:, 2]
    return (r > 0.8) & (r - b > 0.05) & (r - b < 0.22) & (g > 0.7)


def face_skin_default(col):
    r, g, b = col[:, 0], col[:, 1], col[:, 2]
    return (r > 0.78) & (g > 0.68) & (r - b > 0.0) & (r - b < 0.3)


DEFAULTS = dict(
    SCALE=1.0,                    # GLB を何倍するか（首が 1.48 m に来るように）
    SHOULDER=None, ELBOW=None, WRIST=None,  # 立った形の右腕の関節（左は X を逆に）
    # 構えたときの手首と、肘を向ける向き。VARM の銃は (0.10, 1.475) を通って前へ伸びる
    TARGET={'R': ([-0.115, -0.165, 1.365], [-1.0, 0.3, -0.9]), 'L': ([-0.075, -0.375, 1.40], [0.6, 0.0, -1.0])},
    ROLL={'R': 0.0, 'L': 0.0},    # 手首から先を前腕のまわりに回す角度
    ARM_RADIUS=0.10,              # 腕の軸からこの距離までを腕にする
    ARM_LOW=0.72,                 # これより下は腕にしない
    ARM_SIDE=0.112,               # 肩の近くは、体の中心からこれより外だけを腕にする
    NECK_CUT=1.455,               # これより上は頭
    LOCKS_CUT=1.50,               # これより下の髪は揺れる（LOCKS）
    WAIST_CUT=1.22,               # これより下はスカート（upper() の分を除く）
    KNEE_CUT=0.56, ANKLE_CUT=0.085,
    HAIR_TOP=1.62, HAIR_LOW=0.95,  # 髪は HAIR_TOP より上から、HAIR_LOW までたどる
    LEG_X=0.08, LEG_Y=0.01,       # 脚の中心
    SHORTS_CUT=None,              # If set, separate the painted thighs and shorts legs here.
    THIGH_TOP=0.86,               # スカートの中の太もも（全員共通の形を使うので捨てる）
    HEM=0.0,                      # スカートの裾。これより下でスカートになった物（靴のリボンなど）は脚にする
    FACE_CENTER=(0.0, 1.565), FACE_SPAN=0.15,  # 表情の絵に写す範囲（X, Z の中心と幅）
    FACE_TOP=0.075,               # 表情の面の上端（FACE_CENTER の Z から）。前髪を含めない高さにする
    EYES=None, EYE=(80, 74), MOUTH=None,       # 表情の絵（512 四方、上が 0）の上の目と口
    LASH_ENDS=(),                 # 開いた目のまつ毛の端が、表情の絵の外に出ている所（絵の左上からの割合で、左、上、右、下）
    LINE=(0.24, 0.11, 0.12), LIP=(0.62, 0.24, 0.28), TONGUE=(0.88, 0.48, 0.50),
    hair=colors_none,             # 髪の色
    LOD_RATIOS=None,              # optional three geometry ratios, near to far
    FAR_SHOE_FALLBACK=False,      # retain L1 shoe if an opt-in character loses it at L2
    knee_backing=None,            # opt-in cover inside the joint of painted bare legs
    upper_backing=None,           # optional recessed lining for incomplete source surfaces
    classify_override=None,       # optional character-specific seam cleanup
    UV_PACK_SHAPE="CONCAVE",     # UV island boundary used for packing
    arm_region=None,              # optional position-aware arm mask
    hair_region=None,             # optional position-aware hair mask
    arm_skip=colors_none,         # 腕に入れない色（髪、スカートなど）
    arm_space=None,               # 腕に入れない場所（co → bool）。手が服と同じ色で、服に触れているとき
    skirt=colors_none,            # スカートの色（太ももの高さでも残す）
    leather=colors_none,          # 革の材質にする色
    skin=skin_default,            # 肌の材質にする色
    face_skin=face_skin_default,  # 目を消すときに広げる肌の色
    upper=None,                   # 腰より下でも上半身と一緒に動かす頂点（上着の裾、かばん）
    extra=None,                   # 消す頂点（原画にない物）
    bake_hide=None,               # 焼く前に元の形から消す頂点（前髪の隙間から奥の肌を焼かないため）
    MEND=None,                    # 腕が体に付いていて、模様がない所の埋め方（detail.py が使う。書き方は SKILL.md）
)

C = SimpleNamespace(**DEFAULTS)


def use(name):
    # cast/<名前>.py を読んで、C に入れる
    global C
    ns = {'np': np, 'flood': flood}
    path = HERE + name + '.py'
    exec(compile(open(path).read(), path, 'exec'), ns)
    C = SimpleNamespace(**DEFAULTS)
    C.NAME = name
    for key in DEFAULTS:
        if key in ns:
            setattr(C, key, ns[key])
    for key in ('SHOULDER', 'ELBOW', 'WRIST'):
        setattr(C, key, np.array(getattr(C, key), float))
    C.TARGET = {k: (np.array(t, float), np.array(p, float)) for k, (t, p) in C.TARGET.items()}
    return C


# ---- 道具 ----

def arrays(m):
    n = len(m.vertices)
    co = np.empty(n * 3, np.float32)
    m.vertices.foreach_get('co', co)
    ed = np.empty(len(m.edges) * 2, np.int32)
    m.edges.foreach_get('vertices', ed)
    return co.reshape(-1, 3).astype(np.float64), ed.reshape(-1, 2)


def face_verts(m):
    fv = np.empty(len(m.polygons) * 3, np.int32)
    m.polygons.foreach_get('vertices', fv)
    return fv.reshape(-1, 3)


def attribute(m, name):
    v = np.empty(len(m.vertices), np.float32)
    m.attributes[name].data.foreach_get('value', v)
    return v


def flood(seed, allowed, edges):
    # seed から、allowed の頂点を辺でたどる
    inside = seed & allowed
    a, b = edges[:, 0], edges[:, 1]
    while True:
        grow = np.zeros(len(seed), bool)
        grow[b[inside[a] & allowed[b] & ~inside[b]]] = True
        grow[a[inside[b] & allowed[a] & ~inside[a]]] = True
        if not grow.any():
            return inside
        inside |= grow


def tidy(part, edges, rounds=8):
    # となりの多い部位に合わせて、境目のギザギザをならす
    n = len(part)
    a, b = edges[:, 0], edges[:, 1]
    for _ in range(rounds):
        votes = np.zeros((n, len(part_names()) + 1))
        np.add.at(votes, (a, part[b] + 1), 1)
        np.add.at(votes, (b, part[a] + 1), 1)
        np.add.at(votes, (np.arange(n), part + 1), 1.5)
        part = votes.argmax(1) - 1
    return part


def pixels_of(image):
    w, h = image.size
    a = np.empty(w * h * 4, np.float32)
    image.pixels.foreach_get(a)
    return a.reshape(h, w, 4)


def base_image(src):
    # 元の形の色の絵（Principled BSDF の Base Color につながった絵）
    for mat in src.data.materials:
        if not mat or not mat.use_nodes:
            continue
        bsdf = next((n for n in mat.node_tree.nodes if n.type == 'BSDF_PRINCIPLED'), None)
        if bsdf and bsdf.inputs[0].is_linked:
            node = bsdf.inputs[0].links[0].from_node
            if node.type == 'TEX_IMAGE':
                return node.image
    raise ValueError('色の絵が見つかりません')


def atlas(image, size=2048):
    s = image.copy()
    s.scale(size, size)
    px = pixels_of(s)[:, :, :3].copy()
    bpy.data.images.remove(s)
    return px


def vertex_colors(m, px, layer=None):
    # 頂点ごとの色（元のテクスチャから）
    size = px.shape[0]
    uv = np.empty(len(m.loops) * 2, np.float32)
    (m.uv_layers[layer] if layer else m.uv_layers[0]).data.foreach_get('uv', uv)
    uv = uv.reshape(-1, 2)
    vi = np.empty(len(m.loops), np.int32)
    m.loops.foreach_get('vertex_index', vi)
    col = np.zeros((len(m.vertices), 3), np.float32)
    col[vi] = px[np.clip((uv[:, 1] * size).astype(int), 0, size - 1), np.clip((uv[:, 0] * size).astype(int), 0, size - 1)]
    return col


def load(path, scale, name='Src'):
    # 読んで、継ぎ目の頂点をつなぎ、大きさを合わせる
    old = bpy.data.objects.get(name)
    if old:
        bpy.data.objects.remove(old)
    bpy.ops.import_scene.gltf(filepath=path)
    meshes = [o for o in bpy.context.selected_objects if o.type == 'MESH']
    bpy.ops.object.select_all(action='DESELECT')
    for o in meshes:
        o.select_set(True)
    bpy.context.view_layer.objects.active = meshes[0]
    if len(meshes) > 1:
        bpy.ops.object.join()
    src = bpy.context.view_layer.objects.active
    src.parent = None
    src.name = name
    src.scale = [s * scale for s in src.scale]
    bpy.ops.object.transform_apply(location=False, rotation=True, scale=True)
    m = src.data
    bm = bmesh.new()
    bm.from_mesh(m)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-6)
    bmesh.ops.triangulate(bm, faces=[f for f in bm.faces if len(f.verts) > 3])
    bm.to_mesh(m)
    bm.free()
    if m.has_custom_normals:
        bpy.ops.mesh.customdata_custom_splitnormals_clear()
    for a in ['sharp_face', 'sharp_edge']:
        if a in m.attributes:
            m.attributes.remove(m.attributes[a])
    return src


def decimated(src, name, ratio):
    old = bpy.data.objects.get(name)
    if old:
        bpy.data.objects.remove(old)
    o = src.copy()
    o.data = src.data.copy()
    o.name = o.data.name = name
    bpy.context.collection.objects.link(o)
    md = o.modifiers.new('dec', 'DECIMATE')
    md.ratio = min(ratio, 1.0)
    md.use_collapse_triangulate = True
    bpy.context.view_layer.objects.active = o
    bpy.ops.object.modifier_apply(modifier='dec')
    return o


# ---- 調べる ----

def survey(glb, scale=None, name=None):
    # 設定を書く前に見る数字。scale を省くと、首の高さから決める。
    # name を渡すと、設定の arm_skip の色を除いて腕の関節を測る
    src = load(glb, scale or 1.0, 'Survey')
    m = src.data
    co, _ = arrays(m)
    col = vertex_colors(m, atlas(base_image(src), 1024))
    z = co[:, 2]
    top = z.max()
    if scale is None:
        # 首: 上から 8〜25% の高さで、肌の色の頂点の幅がいちばん細い所（髪は入れない）
        skin = face_skin_default(col)
        band = np.linspace(top * 0.75, top * 0.92, 35)
        def width(h):
            s = skin & (np.abs(z - h) < top * 0.004)
            return np.ptp(co[s, 0]) if s.sum() > 20 else 9
        neck = band[int(np.argmin([width(h) for h in band]))]
        print(f'首の高さ {neck:.3f}（GLB の単位）→ SCALE = {1.48 / neck:.3f}')
        print('この SCALE で survey(GLB, SCALE) をもう一度呼ぶ')
        bpy.data.objects.remove(src)
        return
    print(f'高さ {top:.3f} m、面 {len(m.polygons)}')
    print('高さ（m）: 幅 X、奥行き Y、多い色（RGB）')
    for h in np.arange(0.0, top, 0.05):
        s = (z >= h) & (z < h + 0.05)
        if s.sum() < 10:
            continue
        c = np.round(np.median(col[s], 0), 2)
        print(f'{h:4.2f}: X {co[s, 0].min():+.3f}〜{co[s, 0].max():+.3f}  Y {co[s, 1].min():+.3f}〜{co[s, 1].max():+.3f}  {tuple(c)}')
    # 色のまとまり（k 平均、8 個）
    pick = np.random.default_rng(0).choice(len(col), min(len(col), 60000), replace=False)
    pts, at = col[pick], co[pick]
    centers = pts[np.linspace(0, len(pts) - 1, 8).astype(int)].copy()
    for _ in range(20):
        lab = np.argmin(((pts[:, None] - centers[None]) ** 2).sum(2), 1)
        centers = np.array([pts[lab == k].mean(0) if (lab == k).any() else centers[k] for k in range(8)])
    print('色のまとまり: RGB、割合、高さ（5〜95%）')
    for k in np.argsort(-np.bincount(lab, minlength=8)):
        s = lab == k
        if s.any():
            lo, hi = np.percentile(at[s, 2], [5, 95])
            print(f'  {tuple(np.round(centers[k], 2))}  {s.mean() * 100:4.1f}%  {lo:.2f}〜{hi:.2f} m')
    # 右腕（-X 側）の、体の横の中心
    skip = use(name).arm_skip(col) if name else np.zeros(len(col), bool)
    print('右腕の候補（高さごとの、体の横の頂点の中心）' + ('' if name else '。髪やスカートが混ざるので、色を書いたら name を付けて測り直す'))
    for h in np.arange(0.85, 1.45, 0.05):
        s = (np.abs(z - h) < 0.01) & (co[:, 0] < -0.12) & (np.abs(co[:, 1]) < 0.08) & ~skip
        if s.sum() > 5:
            print(f'  {h:.2f}: X {np.median(co[s, 0]):+.3f}  Y {np.median(co[s, 1]):+.3f}  ({s.sum()} 頂点)')
    bpy.data.objects.remove(src)


# ---- 腕を構える ----

def unit(v):
    return v / np.linalg.norm(v)


def turn(a, b):
    # a の向きを b の向きへ回す、いちばん小さい回転
    a, b = unit(a), unit(b)
    v, c = np.cross(a, b), float(np.dot(a, b))
    if np.linalg.norm(v) < 1e-9:
        return np.eye(3)
    k = np.array([[0, -v[2], v[1]], [v[2], 0, -v[0]], [-v[1], v[0], 0]])
    return np.eye(3) + k + k @ k / (1 + c)


def spin(axis, angle):
    x, y, z = unit(axis)
    k = np.array([[0, -z, y], [z, 0, -x], [-y, x, 0]])
    return np.eye(3) + np.sin(angle) * k + (1 - np.cos(angle)) * k @ k


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def joints(side):
    flip = np.array([1.0, 1, 1]) if side == 'R' else np.array([-1.0, 1, 1])
    return C.SHOULDER * flip, C.ELBOW * flip, C.WRIST * flip


def ik(side):
    s, e, w = joints(side)
    target, pole = C.TARGET[side]
    a, b = np.linalg.norm(e - s), np.linalg.norm(w - e)
    reach = target - s
    d = min(np.linalg.norm(reach), (a + b) * 0.999)
    axis = unit(reach)
    along = (a * a - b * b + d * d) / (2 * d)
    out = np.sqrt(max(a * a - along * along, 0))
    pole = unit(pole - axis * np.dot(pole, axis))
    return s + axis * along + pole * out, s + axis * d


def far(a, b, p):
    # 線分 ab からの距離
    ab = b - a
    t = np.clip((p - a) @ ab / (ab @ ab), 0, 1)
    return np.linalg.norm(p - (a + t[:, None] * ab), axis=1)


def arm(co, col, edges, side):
    # 腕の頂点。手の先から、腕の色で軸の近くにある頂点をたどる
    s, e, w = joints(side)
    sign = 1 if side == 'R' else -1
    hand = w + unit(w - e) * 0.12
    radial = np.minimum(far(s, e, co), np.minimum(far(e, w, co), far(w, hand, co)))
    t1 = (co - s) @ unit(e - s)
    color_ok = C.arm_region(co, col) if C.arm_region else ~C.arm_skip(col)
    allowed = (radial < C.ARM_RADIUS) & color_ok & (co[:, 2] > C.ARM_LOW)
    if C.arm_space:
        allowed &= ~C.arm_space(co)
    allowed &= (co[:, 0] * sign < -C.ARM_SIDE) | (t1 > 0.10)
    return flood(allowed & (far(w, hand, co) < 0.03), allowed, edges)


def weights(co, col, edges, side):
    # 上腕と前腕（手を含む）の重み
    s, e, w = joints(side)
    t1 = (co - s) @ unit(e - s)
    t2 = (co - e) @ unit(w - e)
    wu = smooth(-0.03, 0.06, t1) * arm(co, col, edges, side)
    wf = smooth(-0.035, 0.035, t2) * wu
    return wu - wf, wf


def pose(co, col, edges):
    out = co.copy()
    moved = np.zeros(len(co))
    for side in 'RL':
        s, e, w = joints(side)
        e2, w2 = ik(side)
        ru = turn(e - s, e2 - s)
        rf = spin(w2 - e2, C.ROLL[side]) @ turn(ru @ (w - e), w2 - e2) @ ru
        wu, wf = weights(co, col, edges, side)
        out += wu[:, None] * ((co - s) @ ru.T + s - co) + wf[:, None] * ((co - e) @ rf.T + e2 - co)
        moved = np.maximum(moved, wu + wf)
    return out, moved


def membrane(bm, patch):
    # 埋めた面を細かく割って、縁を動かさずにならす
    for _ in range(3):
        faces = [f for f in bm.faces if f[patch]]
        edges = list({e for f in faces for e in f.edges if all(g[patch] for g in e.link_faces) and e.calc_length() > 0.006})
        if not edges:
            break
        bmesh.ops.subdivide_edges(bm, edges=edges, cuts=1, use_grid_fill=True)
        bmesh.ops.triangulate(bm, faces=[f for f in bm.faces if len(f.verts) > 3])
    inner = [v for v in bm.verts if v.link_faces and all(f[patch] for f in v.link_faces)]
    for _ in range(40):
        new = {v: sum((e.other_vert(v).co for e in v.link_edges), v.co * 0) / len(v.link_edges) for v in inner}
        for v, p in new.items():
            v.co = v.co * 0.4 + p * 0.6


def reshape(o, col, fill):
    # 腕を構えの形に曲げ、extra() の頂点を消し、引き伸ばされる面を消す。fill なら穴に膜を張る
    m = o.data
    co, edges = arrays(m)
    out, moved = pose(co, col, edges)
    fv = face_verts(m)
    def lengths(p):
        p = p[fv]
        return np.stack([np.linalg.norm(p[:, i] - p[:, (i + 1) % 3], axis=1) for i in range(3)], 1)
    l0, l1 = lengths(co), lengths(out)
    stretched = ((l1 / np.maximum(l0, 1e-7)).max(1) > 2.5) & (l1.max(1) > 0.008)
    gone = C.extra(out, col, edges) if C.extra else np.zeros(len(co), bool)
    drop = stretched | gone[fv].any(1)
    m.vertices.foreach_set('co', out.astype(np.float32).ravel())
    for name, values in [('moved', moved), ('r', col[:, 0]), ('g', col[:, 1]), ('b', col[:, 2])]:
        if name in m.attributes:
            m.attributes.remove(m.attributes[name])
        m.attributes.new(name, 'FLOAT', 'POINT').data.foreach_set('value', values.astype(np.float32))
    bm = bmesh.new()
    bm.from_mesh(m)
    bm.faces.ensure_lookup_table()
    bmesh.ops.delete(bm, geom=[bm.faces[i] for i in np.where(drop)[0]], context='FACES_ONLY')
    bmesh.ops.delete(bm, geom=[v for v in bm.verts if not v.link_faces], context='VERTS')
    bmesh.ops.delete(bm, geom=[e for e in bm.edges if not e.link_faces], context='EDGES')
    patch = bm.faces.layers.int.new('patch')
    if fill:
        made = bmesh.ops.holes_fill(bm, edges=[e for e in bm.edges if e.is_boundary], sides=0)['faces']
        made = bmesh.ops.triangulate(bm, faces=made, quad_method='BEAUTY', ngon_method='BEAUTY')['faces']
        for f in made:
            f[patch] = 1
        membrane(bm, patch)
    bm.to_mesh(m)
    bm.free()
    m.update()
    return int(drop.sum())


# ---- 部位に分ける ----

def classify(co, col, edges, moved):
    # 頂点ごとの部位（PARTS の番号）。脚は右脚だけを使い、左脚は -1
    z = co[:, 2]
    hair_color = C.hair_region(co, col) if C.hair_region else C.hair(col)
    hair = flood(hair_color & (z > C.HAIR_TOP), hair_color & (z > C.HAIR_LOW), edges)
    part = np.full(len(co), SKIRT)
    part[z >= C.WAIST_CUT] = UPPER
    if C.upper:
        part[C.upper(co, col, edges, hair)] = UPPER
    part[moved > 0] = UPPER
    part[(z >= C.NECK_CUT) & ~(moved > 0)] = HEAD
    part[hair & (z < C.LOCKS_CUT)] = LOCKS
    near = np.hypot(co[:, 0] - np.sign(co[:, 0]) * C.LEG_X, co[:, 1] - C.LEG_Y)
    # 脚の面からつながっている所だけ（スカートの裏地の破片を入れない）
    leg = flood((z > 0.25) & (z < 0.4) & (near < 0.06), (z < 0.9) & (near < 0.1), edges)
    leg &= (z < C.KNEE_CUT) & (near < (0.109 if C.SHORTS_CUT else 0.085))
    part[leg & (z >= C.ANKLE_CUT)] = SHIN
    part[(z < C.ANKLE_CUT) & (np.abs(co[:, 0]) < 0.2)] = SHOE
    part[(z < C.KNEE_CUT) & leg & (co[:, 0] > 0)] = -1
    part[(z < C.ANKLE_CUT) & (co[:, 0] > 0)] = -1
    if C.SHORTS_CUT:
        return shorts_labels(co, tidy(part, edges))
    # スカートの中の太ももは、全員で同じ形（cast::THIGH）を使う
    thigh = (z >= C.KNEE_CUT) & (z < C.THIGH_TOP) & (np.hypot(np.abs(co[:, 0]) - C.LEG_X - 0.005, co[:, 1] - C.LEG_Y) < 0.075)
    part[thigh & ~C.skirt(col)] = -1
    below = (part == SKIRT) & (z < C.HEM)
    part[below & (z >= C.ANKLE_CUT)] = SHIN
    part[below & (z < C.ANKLE_CUT)] = SHOE
    part[below & (co[:, 0] > 0)] = -1
    part = tidy(part, edges)
    return C.classify_override(co, col, part, moved) if C.classify_override else part


def shorts_labels(co, part):
    # Below the shorts hem there is no pelvis mesh to keep. Keep only the
    # right leg, as the player bones mirror it onto the left.
    x, y, z = co.T
    lower = z < C.SHORTS_CUT - 0.107
    split = (z < C.SHORTS_CUT) & (part == SKIRT) & (np.abs(x) > 0.021)
    leg = lower | split
    stray = lower & ((np.abs(x) > .185) | (y < -.216) | (y > .137))
    part[stray] = -1
    leg &= ~stray
    part[leg & (x >= 0)] = -1
    part[leg & (x < 0) & (z >= C.KNEE_CUT)] = THIGH
    part[leg & (x < 0) & (z < C.KNEE_CUT)] = SHIN
    part[leg & (x < 0) & (z < C.ANKLE_CUT)] = SHOE
    return part


def labels_from(work, part, target):
    # 作業用の形の部位を、いちばん近い頂点から写す
    from mathutils import kdtree
    co, _ = arrays(work.data)
    tree = kdtree.KDTree(len(co))
    for i, p in enumerate(co):
        tree.insert(p, i)
    tree.balance()
    tco, ted = arrays(target.data)
    out = tidy(np.array([part[tree.find(p)[1]] for p in tco]), ted, 3)
    # 脚の部位は、膝と足首の高さで切る（スカートの内側を脚に持っていかない）
    z = tco[:, 2]
    if C.SHORTS_CUT:
        return shorts_labels(tco, out)
    out[(out == SHIN) & (z > C.KNEE_CUT)] = SKIRT
    # 減らした時に脚へ垂れたスカートの面は、脚と一緒に動かないので捨てる
    near = np.hypot(np.abs(tco[:, 0]) - C.LEG_X - 0.005, tco[:, 1] - C.LEG_Y)
    out[(out == SKIRT) & (z < C.KNEE_CUT - 0.02) & (near < 0.08)] = -1
    out[(out == SHOE) & (z > C.ANKLE_CUT + 0.08)] = SHIN
    return out


def leg_joints(co, part):
    # 右脚の、膝（0.49 m）と足首（0.085 m）の高さの断面の中心（VARM の座標）
    out = []
    for h, k in ((0.49, SHIN), (0.085, SHIN)):
        s = (np.abs(co[:, 2] - h) < 0.01) & (co[:, 0] < 0) & np.isin(part, (SHIN, SHOE))
        p = co[s]
        c = (p.min(0) + p.max(0)) / 2
        out.append(np.array([-c[0], h, -c[1]]))
    return out


def part_names():
    return PARTS + (['THIGH'] if C.SHORTS_CUT else [])


def split(o, part, prefix='P_', rings=2):
    # 面は、頂点の部位の多い方へ。部位ごとの物を作る
    m = o.data
    fv = face_verts(m)
    p = part[fv]
    best = np.array([np.bincount(row + 1, minlength=len(PARTS) + 1).argmax() - 1 for row in p])
    best[(p < 0).any(1)] = -1  # 捨てる頂点に触れる面（裾から脚へ伸びた面など）も捨てる
    made = {}
    for k, name in enumerate(part_names()):
        # 継ぎ目にすき間が出ないよう、まわりの面を重ねる
        keep = best == k
        for _ in range(rings):
            touched = np.zeros(len(m.vertices), bool)
            touched[fv[keep].ravel()] = True
            keep = touched[fv].any(1) & (best >= 0) & ~np.isin(best, APART.get(k, ()))
        if C.SHORTS_CUT:
            # Limit overlapping rings to the actual seams. Otherwise a
            # triangle borrowed over a limb boundary can hang from the hips.
            co, _ = arrays(m)
            corners = co[fv]
            lo = corners[:, :, 2].min(1)
            hi = corners[:, :, 2].max(1)
            right = corners[:, :, 0].max(1) < 0.032
            if k == SKIRT:
                keep &= (lo >= C.SHORTS_CUT - 0.132) & (hi < C.WAIST_CUT + 0.12)
            elif k == THIGH:
                keep &= right & (lo > C.KNEE_CUT - .052) & (hi < C.SHORTS_CUT + .104)
            elif k == SHIN:
                keep &= right & (lo > C.ANKLE_CUT - .065) & (hi < C.KNEE_CUT + .059)
            elif k == SHOE:
                keep &= right & (hi < C.ANKLE_CUT + .047)
            elif k == UPPER:
                edge = np.linalg.norm(corners - np.roll(corners, 1, axis=1), axis=2).max(1)
                hand = corners[:, :, 1].min(1) < -.185
                keep &= ~hand | (edge < .13)
        bm = bmesh.new()
        bm.from_mesh(m)
        bm.faces.ensure_lookup_table()
        bmesh.ops.delete(bm, geom=[bm.faces[i] for i in np.where(~keep)[0]], context='FACES_ONLY')
        bmesh.ops.delete(bm, geom=[v for v in bm.verts if not v.link_faces], context='VERTS')
        old = bpy.data.objects.get(prefix + name)
        if old:
            bpy.data.objects.remove(old)
        me = bpy.data.meshes.new(prefix + name)
        bm.to_mesh(me)
        bm.free()
        ob = bpy.data.objects.new(prefix + name, me)
        bpy.context.collection.objects.link(ob)
        for mat in m.materials:
            me.materials.append(mat)
        made[name] = ob
    return made


def drop_islands(o, size):
    # 差し渡しが size より小さい離れ島を消す
    if size <= 0:
        return
    bm = bmesh.new()
    bm.from_mesh(o.data)
    seen, gone = set(), []
    for f in bm.faces:
        if f in seen:
            continue
        stack, island = [f], []
        seen.add(f)
        while stack:
            x = stack.pop()
            island.append(x)
            for e in x.edges:
                for y in e.link_faces:
                    if y not in seen:
                        seen.add(y)
                        stack.append(y)
        pts = np.array([v.co for x in island for v in x.verts])
        if np.linalg.norm(pts.max(0) - pts.min(0)) < size:
            gone += island
    bmesh.ops.delete(bm, geom=gone, context='FACES')
    bm.to_mesh(o.data)
    bm.free()


def whole_levels(work, part):
    # 全身をまとめて間引いてから、段階ごとに部位へ分ける
    out = {}
    for level, (ratio, size, small) in enumerate(LEVELS[:3]):
        ratio = C.LOD_RATIOS[level] if C.LOD_RATIOS else ratio
        o = work.copy()
        o.data = work.data.copy()
        bpy.context.collection.objects.link(o)
        drop_islands(o, small)
        base = o
        o = decimated(base, f'L{level}', ratio * len(work.data.polygons) / max(len(base.data.polygons), 1))
        bpy.data.objects.remove(base)
        made = split(o, labels_from(work, part, o), f'L{level}_', 1)
        bpy.data.objects.remove(o)
        objs = [made[n] for n in part_names()]
        unwrap(objs, size, *UNWRAP[level])
        out[level] = objs
    return out


# ---- UV ----

def unwrap(objs, size, angle=80, rounds=20, least=20):
    # 形をならしてから UV を切ると、島が大きくなる。島の大きさは、元の形に合わせ直してから詰める
    import math
    saved = {}
    for o in objs:
        m = o.data
        co, ed = arrays(m)
        saved[o] = co.copy()
        deg = np.bincount(ed.ravel(), minlength=len(co)).astype(np.float64)
        s = co.copy()
        # 縮めると押し戻す（Taubin）。細い部位がつぶれて UV が線にならないように
        for k in range(rounds * 2):
            acc = np.zeros_like(s)
            np.add.at(acc, ed[:, 0], s[ed[:, 1]])
            np.add.at(acc, ed[:, 1], s[ed[:, 0]])
            s += (0.5 if k % 2 == 0 else -0.53) * (acc / np.maximum(deg, 1)[:, None] - s)
        m.vertices.foreach_set('co', s.astype(np.float32).ravel())
        while m.uv_layers:
            m.uv_layers.remove(m.uv_layers[0])
        m.uv_layers.new(name='Game')
    bpy.ops.object.select_all(action='DESELECT')
    for o in objs:
        o.hide_set(False)
        o.select_set(True)
    bpy.context.view_layer.objects.active = objs[0]
    bpy.ops.object.mode_set(mode='EDIT')
    bpy.ops.mesh.select_all(action='SELECT')
    bpy.ops.uv.smart_project(angle_limit=math.radians(angle), island_margin=0.0, area_weight=0.0, correct_aspect=True, scale_to_bounds=False)
    bpy.ops.object.mode_set(mode='OBJECT')
    for o in objs:
        o.data.vertices.foreach_set('co', saved[o].astype(np.float32).ravel())
        o.data.update()
    merge_islands(objs, least)
    even_islands(objs)
    bpy.ops.object.mode_set(mode='EDIT')
    bpy.ops.mesh.select_all(action='SELECT')
    bpy.ops.uv.select_all(action='SELECT')
    bpy.ops.uv.pack_islands(udim_source='CLOSEST_UDIM', rotate=True, margin_method='FRACTION', margin=2.0 / size, shape_method=C.UV_PACK_SHAPE)
    bpy.ops.object.mode_set(mode='OBJECT')


def merge_islands(objs, least=8):
    # 小さい島をとなりの大きな島へ吸収させ、残った境目を切れ目にして開き直す
    from bpy_extras import bmesh_utils
    for o in objs:
        bm = bmesh.new()
        bm.from_mesh(o.data)
        bm.faces.ensure_lookup_table()
        layer = bm.loops.layers.uv['Game']
        label = np.full(len(bm.faces), -1)
        small = np.zeros(len(bm.faces), bool)
        for i, island in enumerate(bmesh_utils.bmesh_linked_uv_islands(bm, layer)):
            for f in island:
                label[f.index] = i
                small[f.index] = len(island) < least
        while True:
            changed = False
            for f in bm.faces:
                if not small[f.index]:
                    continue
                votes = [label[g.index] for e in f.edges for g in e.link_faces if g is not f and not small[g.index]]
                if votes:
                    label[f.index] = max(set(votes), key=votes.count)
                    small[f.index] = False
                    changed = True
            if not changed:
                break
        first = bm.loops.layers.uv.new('First')
        for f in bm.faces:
            for l in f.loops:
                l[first].uv = l[layer].uv
        for e in bm.edges:
            faces = e.link_faces
            e.seam = bool(len(faces) != 2 or label[faces[0].index] != label[faces[1].index])
        bm.to_mesh(o.data)
        bm.free()
        o.data.uv_layers.active = o.data.uv_layers['Game']
    bpy.ops.object.mode_set(mode='EDIT')
    bpy.ops.mesh.select_all(action='SELECT')
    bpy.ops.uv.unwrap(method='MINIMUM_STRETCH', fill_holes=True, correct_aspect=True, margin=0.0)
    bpy.ops.object.mode_set(mode='OBJECT')
    # 解けずにつぶれた島は、最初に投影した UV に戻す
    for o in objs:
        m = o.data
        bm = bmesh.new()
        bm.from_mesh(m)
        layer = bm.loops.layers.uv['Game']
        first = bm.loops.layers.uv['First']
        for island in bmesh_utils.bmesh_linked_uv_islands(bm, layer):
            flat = sum(abs((f.loops[1][layer].uv - f.loops[0][layer].uv).cross(f.loops[2][layer].uv - f.loops[0][layer].uv)) for f in island)
            if flat < 1e-9:
                for f in island:
                    for l in f.loops:
                        l[layer].uv = l[first].uv
        bm.to_mesh(m)
        bm.free()
        m.uv_layers.remove(m.uv_layers['First'])
        m.uv_layers.active = m.uv_layers['Game']


def even_islands(objs):
    # 島ごとに、元の形の面積に合う大きさへ揃える。つぶれた島（UV の面積がほぼ 0）は広げすぎない
    from bpy_extras import bmesh_utils
    found, meshes = [], []
    for o in objs:
        bm = bmesh.new()
        bm.from_mesh(o.data)
        meshes.append((o, bm))
        layer = bm.loops.layers.uv['Game']
        for island in bmesh_utils.bmesh_linked_uv_islands(bm, layer):
            area = sum(f.calc_area() for f in island)
            flat = 0.0
            for f in island:
                p = [l[layer].uv for l in f.loops]
                flat += abs((p[1] - p[0]).cross(p[2] - p[0])) / 2
            found.append((layer, island, area, flat))
    middle = np.median([np.sqrt(a / f) for _, _, a, f in found if a > 1e-10 and f > 1e-12])
    for layer, island, area, flat in found:
        k = np.sqrt(area / flat) if area > 1e-10 and flat > 1e-12 else middle
        k = np.clip(k, middle / 4, middle * 4)
        loops = [l for f in island for l in f.loops]
        c = sum((l[layer].uv for l in loops), loops[0][layer].uv * 0) / len(loops)
        for l in loops:
            l[layer].uv = c + (l[layer].uv - c) * k
    for o, bm in meshes:
        bm.to_mesh(o.data)
        bm.free()


def uv_report(objs, size):
    # 詰め込み率、島の数、1 m あたりの画素（面積で重みを付けた 10・50・90%）
    from bpy_extras import bmesh_utils
    fill, count, rates, weights = 0.0, 0, [], []
    for o in objs:
        m = o.data
        co, _ = arrays(m)
        p = co[face_verts(m)]
        area = np.linalg.norm(np.cross(p[:, 1] - p[:, 0], p[:, 2] - p[:, 0]), axis=1) / 2
        uv = np.empty(len(m.loops) * 2, np.float32)
        m.uv_layers['Game'].data.foreach_get('uv', uv)
        uv = uv.reshape(-1, 3, 2)
        e1, e2 = uv[:, 1] - uv[:, 0], uv[:, 2] - uv[:, 0]
        flat = np.abs(e1[:, 0] * e2[:, 1] - e1[:, 1] * e2[:, 0]) / 2
        fill += flat.sum()
        ok = area > 1e-9
        rates.append(np.sqrt(flat[ok] * size * size / area[ok]))
        weights.append(area[ok])
        bm = bmesh.new()
        bm.from_mesh(m)
        count += len(bmesh_utils.bmesh_linked_uv_islands(bm, bm.loops.layers.uv['Game']))
        bm.free()
    r, w = np.concatenate(rates), np.concatenate(weights)
    order = np.argsort(r)
    cw = np.cumsum(w[order]) / w.sum()
    return round(float(fill), 3), count, [round(float(r[order][np.searchsorted(cw, q)])) for q in (0.1, 0.5, 0.9)]


# ---- 焼き付け ----

def bake(src, objs, size, name):
    # 部位をまとめた写しに、元の形の色を焼く
    image = bpy.data.images.get(name)
    if image:
        bpy.data.images.remove(image)
    image = bpy.data.images.new(name, size, size)
    image.generated_color = (1, 0, 1, 1)
    mat = bpy.data.materials.get('Bake') or bpy.data.materials.new('Bake')
    mat.use_nodes = True
    nodes = mat.node_tree.nodes
    node = next((n for n in nodes if n.type == 'TEX_IMAGE'), None) or nodes.new('ShaderNodeTexImage')
    node.image = image
    nodes.active = node
    bpy.ops.object.select_all(action='DESELECT')
    copies = []
    for o in objs:
        c = o.copy()
        c.data = o.data.copy()
        bpy.context.collection.objects.link(c)
        c.data.materials.clear()
        c.data.materials.append(mat)
        copies.append(c)
    bpy.context.view_layer.objects.active = copies[0]
    for c in copies:
        c.select_set(True)
    bpy.ops.object.join()
    target = bpy.context.view_layer.objects.active
    scene = bpy.context.scene
    scene.render.engine = 'CYCLES'
    scene.cycles.samples = 1
    try:
        scene.cycles.device = 'GPU'
    except TypeError:
        pass
    src.hide_set(False)
    src.hide_render = False
    bpy.ops.object.select_all(action='DESELECT')
    src.select_set(True)
    target.select_set(True)
    bpy.context.view_layer.objects.active = target
    bpy.ops.object.bake(type='DIFFUSE', pass_filter={'COLOR'}, use_selected_to_active=True, use_cage=False, cage_extrusion=0.012, max_ray_distance=0.03, margin=16, use_clear=False)
    bpy.data.objects.remove(target)
    src.hide_set(True)
    return image


def mark_patches(image, objs):
    # 腕を離した跡に張った膜は、焼いた色を捨てて、まわりの色で埋める
    w, h = image.size
    px = pixels_of(image)
    mask = np.zeros((h, w), bool)
    for o in objs:
        m = o.data
        if 'patch' not in m.attributes:
            continue
        flag = np.empty(len(m.polygons), np.int32)
        m.attributes['patch'].data.foreach_get('value', flag)
        uv = np.empty(len(m.loops) * 2, np.float32)
        m.uv_layers['Game'].data.foreach_get('uv', uv)
        uv = uv.reshape(-1, 3, 2) * np.array([w, h])
        for tri in uv[flag > 0]:
            lo = np.maximum(np.floor(tri.min(0)).astype(int) - 1, 0)
            hi = np.minimum(np.ceil(tri.max(0)).astype(int) + 2, [w, h])
            if (hi <= lo).any():
                continue
            y, x = np.mgrid[lo[1]:hi[1], lo[0]:hi[0]] + 0.5
            a, b, c = tri
            d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1])
            if abs(d) < 1e-12:
                continue
            l1 = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / d
            l2 = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / d
            e = 1.5 / max(np.abs(tri.max(0) - tri.min(0)).max(), 1)
            mask[lo[1]:hi[1], lo[0]:hi[0]] |= (l1 > -e) & (l2 > -e) & (1 - l1 - l2 > -e)
    px[mask, 0], px[mask, 1], px[mask, 2] = 1, 0, 1
    image.pixels.foreach_set(px.ravel())
    return int(mask.sum())


def spread(rgb, known):
    # known でない所を、まわりの色で埋める（縮めて埋めて広げ、最後にならす）
    def fill(c, ok):
        if min(c.shape[:2]) <= 1 or ok.all():
            return c
        hh, ww = c.shape[0] // 2 * 2, c.shape[1] // 2 * 2
        cw = (c * ok[:, :, None])[:hh, :ww].reshape(hh // 2, 2, ww // 2, 2, 3).sum((1, 3))
        n = ok[:hh, :ww].reshape(hh // 2, 2, ww // 2, 2).sum((1, 3))
        small = fill(cw / np.maximum(n, 1)[:, :, None], n > 0)
        big = np.repeat(np.repeat(small, 2, 0), 2, 1)
        out = c.copy()
        out[:hh, :ww][~ok[:hh, :ww]] = big[~ok[:hh, :ww]]
        return out
    return fill(rgb, known)


def fill_holes(image):
    # 焼けなかった所（マゼンタ）を、まわりの色で埋める
    px = pixels_of(image)
    rgb = px[:, :, :3].copy()
    r, g, b = rgb[:, :, 0], rgb[:, :, 1], rgb[:, :, 2]
    hole = (r - g > 0.3) & (b - g > 0.3) & (b > 0.45)  # マゼンタと、それが混ざった縁
    rgb = spread(rgb, ~hole)
    for _ in range(120):
        avg = (np.roll(rgb, 1, 0) + np.roll(rgb, -1, 0) + np.roll(rgb, 1, 1) + np.roll(rgb, -1, 1)) / 4
        rgb[hole] = avg[hole]
    px[:, :, :3] = rgb
    px[:, :, 3] = 1
    image.pixels.foreach_set(px.ravel())
    return int(hole.sum())


def shrink(image, k):
    # k 倍小さくする（k×k 画素の平均）
    w, h = image.size
    a = pixels_of(image).reshape(h // k, k, w // k, k, 4).mean((1, 3))
    image.scale(w // k, h // k)
    image.pixels.foreach_set(a.ravel())


# ---- 書き出し ----

def varm(v):
    # Blender（Z が上、-Y が前、右手が -X）から VARM（x が右、y が上、z が前）へ
    return np.stack([-v[:, 0], v[:, 2], -v[:, 1]], 1)


def local(name, p, n, legs):
    # 部位の関節から見た位置と法線
    knee, ankle = legs
    if name == 'THIGH':
        hip = np.array([0.098, HIP_Y, 0.0])
        r = turn(knee - hip, np.array([0.0, -1.0, 0.0]))
        return (p - hip) @ r.T, n @ r.T
    if name == 'SHIN':
        r = turn(ankle - knee, np.array([0.0, -1.0, 0.0]))
        return (p - knee) @ r.T, n @ r.T
    if name == 'SHOE':
        return p - ankle, n
    origin = {'UPPER': WAIST, 'HEAD': NECK, 'LOCKS': KNOT, 'SKIRT': np.array([0.0, HIP_Y, 0.0])}[name]
    return p - origin, n


def stuff_of(name, rgb):
    out = np.full(len(rgb), CLOTH)
    out[C.skin(rgb)] = SKIN
    if name in ('HEAD', 'LOCKS'):
        out[C.hair(rgb)] = HAIR
    else:
        out[C.leather(rgb)] = LEATHER
    return out


def mesh_bytes(name, o, pixels, atlas, legs):
    # 1 つの形を、cast ファイルの形式にする
    import struct
    m = o.data
    uv = np.empty(len(m.loops) * 2, np.float32)
    m.uv_layers['Game'].data.foreach_get('uv', uv)
    uv = uv.reshape(-1, 2)
    vi = np.empty(len(m.loops), np.int32)
    m.loops.foreach_get('vertex_index', vi)
    co, _ = arrays(m)
    nor = np.empty(len(m.vertices) * 3, np.float32)
    m.vertices.foreach_get('normal', nor)
    nor = nor.reshape(-1, 3)
    # 頂点と UV の組ごとに 1 つの角にする
    key = np.round(uv * 65535).astype(np.int64)
    key = vi.astype(np.int64) * (1 << 34) + key[:, 0] * (1 << 17) + key[:, 1]
    uniq, first, inverse = np.unique(key, return_index=True, return_inverse=True)
    if len(uniq) > 65535:
        raise ValueError(f'{o.name}: 頂点が多すぎます')
    cv, cuv = vi[first], uv[first]
    p, n = local(name, varm(co[cv]), varm(nor[cv]), legs)
    n /= np.maximum(np.linalg.norm(n, axis=1), 1e-9)[:, None]
    h, w = pixels.shape[:2]
    stuff = stuff_of(name, pixels[np.clip((cuv[:, 1] * h).astype(int), 0, h - 1), np.clip((cuv[:, 0] * w).astype(int), 0, w - 1)])
    # 鏡に映した向きになるので、回る向きを逆にして表を保つ
    tri = inverse.reshape(-1, 3)[:, [0, 2, 1]]
    a, b, c = p[tri[:, 0]], p[tri[:, 1]], p[tri[:, 2]]
    front = (np.cross(b - a, c - a) * (n[tri[:, 0]] + n[tri[:, 1]] + n[tri[:, 2]])).sum(1)
    backing = {'UPPER': C.upper_backing, 'SHIN': C.knee_backing}.get(name)
    if backing:
        pos, nor, uv, mat = backing(p, n, cuv, stuff)
        start = len(cv)
        if start + len(pos) > 65535:
            raise ValueError(f'{o.name}: 頂点が多すぎます')
        p = np.concatenate((p, pos))
        n = np.concatenate((n, nor))
        cuv = np.concatenate((cuv, uv))
        stuff = np.concatenate((stuff, mat))
        tri = np.concatenate((tri, np.arange(start, start + len(pos)).reshape(-1, 3)))
    out = bytearray(struct.pack('<III', len(p), len(tri), atlas))
    for i in range(len(p)):
        out += struct.pack('<8fBBH', *p[i], *n[i], cuv[i, 0], 1.0 - cuv[i, 1], int(stuff[i]), 255, 0)
    out += tri.astype('<u2').tobytes()
    return bytes(out), float((front > 0).mean())


def export(path, levels, atlases, legs):
    # levels: 段階ごとの [(部位の名前, 物, 模様の番号, 模様の画素)]。atlases: JPEG のバイト列
    import struct
    out = bytearray(b'KPC2' if C.SHORTS_CUT else b'KPC1')
    out += struct.pack('<I', len(atlases))
    for data in atlases:
        out += struct.pack('<I', len(data)) + data
    report = []
    for level, parts in enumerate(levels):
        for name, o, atlas, pixels in parts:
            if o is None:
                out += struct.pack('<III', 0, 0, 0xFFFFFFFF)
                continue
            data, front = mesh_bytes(name, o, pixels, atlas, legs)
            out += data
            report.append((level, name, len(o.data.polygons), round(front, 3)))
    open(path, 'wb').write(bytes(out))
    return report


# ---- 表情 ----

def ellipse(center, radius, size=FACE_SIZE):
    y, x = np.mgrid[0:size, 0:size]
    return ((x - center[0]) / radius[0]) ** 2 + ((y - center[1]) / radius[1]) ** 2 < 1


def stroke(rgb, points, width, color, size=FACE_SIZE):
    # 折れ線を、なめらかな太さで塗る（太さは点ごとに変えられる）
    y, x = np.mgrid[0:size, 0:size].astype(np.float64)
    pts = np.array([p[:2] for p in points], np.float64)
    wid = np.array([p[2] if len(p) > 2 else width for p in points], np.float64)
    best = np.full((size, size), 1e9)
    for (a, b), (wa, wb) in zip(zip(pts[:-1], pts[1:]), zip(wid[:-1], wid[1:])):
        ab = b - a
        t = np.clip(((x - a[0]) * ab[0] + (y - a[1]) * ab[1]) / max(ab @ ab, 1e-9), 0, 1)
        d = np.hypot(x - a[0] - t * ab[0], y - a[1] - t * ab[1]) - (wa + (wb - wa) * t) / 2
        best = np.minimum(best, d)
    alpha = np.clip(0.5 - best, 0, 1)[:, :, None]
    return rgb * (1 - alpha) + np.array(color) * alpha


def curve(cx, cy, half, bend, n=24, tilt=0.0, width=None):
    # 中心 (cx, cy)、幅 2*half、bend > 0 で下へふくらむ弧
    out = []
    for i in range(n + 1):
        t = i / n * 2 - 1
        p = (cx + t * half, cy + bend * (1 - t * t) + tilt * t)
        out.append(p if width is None else (*p, width * (1 - 0.65 * abs(t) ** 2)))
    return out


def fill_shape(rgb, mask, color):
    a = mask[:, :, None].astype(np.float64)
    return rgb * (1 - a) + np.array(color) * a


def inpaint(rgb, mask):
    # 肌の画素だけから色を広げる（前髪の色を拾わない）
    known = ~mask & C.face_skin(rgb.reshape(-1, 3)).reshape(rgb.shape[:2])
    out = spread(rgb.copy(), known)
    for _ in range(400):
        avg = (np.roll(out, 1, 0) + np.roll(out, -1, 0) + np.roll(out, 1, 1) + np.roll(out, -1, 1)) / 4
        out[~known] = avg[~known]
    return np.where(mask[:, :, None], out, rgb)


def expressions(rest):
    # Rest, Blink, Focus, Hurt, Happy, Down（cast::FACES の順）。大きさは EYE の幅 80 画素を基準に合わせる
    k = C.EYE[0] / 80
    line, lip, tongue = C.LINE, C.LIP, C.TONGUE
    mx, my = C.MOUTH
    eyes = np.zeros(rest.shape[:2], bool)
    for cx, cy in C.EYES:
        eyes |= ellipse((cx, cy - 8 * k), C.EYE)
    mouth = ellipse(C.MOUTH, (60 * k, 22 * k))
    shut = inpaint(rest, eyes)
    out = [rest]
    # まばたき: 下へふくらむ線と、目尻のまつ毛
    f = shut.copy()
    for i, (cx, cy) in enumerate(C.EYES):
        side = -1 if i == 0 else 1
        f = stroke(f, curve(cx, cy + 6 * k, 58 * k, 12 * k, width=9 * k), 0, line)
        f = stroke(f, [(cx + side * 52 * k, cy + 8 * k), (cx + side * 70 * k, cy - 2 * k)], 5 * k, line)
    out.append(f)
    # 集中: 上まぶたを下げて、目を細める
    f = rest.copy()
    for i, (cx, cy) in enumerate(C.EYES):
        side = -1 if i == 0 else 1
        lid = ellipse((cx, cy - 50 * k), (84 * k, 46 * k)) & ellipse((cx, cy - 8 * k), C.EYE)
        f = np.where(lid[:, :, None], shut, f)
        f = stroke(f, curve(cx, cy - 8 * k, 64 * k, -4 * k, tilt=side * 5 * k, width=11 * k), 0, line)
    out.append(f)
    # 痛み: ぎゅっと閉じた目（> <）と、への字の口
    f = inpaint(shut, mouth)
    for i, (cx, cy) in enumerate(C.EYES):
        side = -1 if i == 0 else 1
        f = stroke(f, [(cx + side * 40 * k, cy - 22 * k, 6 * k), (cx - side * 34 * k, cy + 4 * k, 10 * k), (cx + side * 40 * k, cy + 26 * k, 6 * k)], 0, line)
    f = stroke(f, curve(mx, my + 6 * k, 34 * k, -10 * k, width=6 * k), 0, line)
    out.append(f)
    # 笑顔: 上へふくらむ目と、開いた口
    f = inpaint(shut, mouth)
    for cx, cy in C.EYES:
        f = stroke(f, curve(cx, cy + 14 * k, 52 * k, -24 * k, width=10 * k), 0, line)
    y, _ = np.mgrid[0:FACE_SIZE, 0:FACE_SIZE]
    smile = ellipse((mx, my - 6 * k), (34 * k, 30 * k)) & (y > my - 6 * k)
    f = fill_shape(f, smile, lip)
    f = fill_shape(f, ellipse((mx, my + 16 * k), (20 * k, 10 * k)) & smile, tongue)
    f = stroke(f, [(mx - 34 * k, my - 6 * k), (mx + 34 * k, my - 6 * k)], 4 * k, line)
    out.append(f)
    # 倒れた: 閉じて垂れた目と、少し開いた口
    f = inpaint(shut, mouth)
    for i, (cx, cy) in enumerate(C.EYES):
        side = -1 if i == 0 else 1
        f = stroke(f, curve(cx, cy + 8 * k, 54 * k, 6 * k, tilt=side * 8 * k, width=8 * k), 0, line)
    f = fill_shape(f, ellipse((mx, my + 2 * k), (14 * k, 9 * k)), lip)
    out.append(f)
    return out


def face_patch(head, name):
    # 頭の前面のうち、目と口のまわりを切り出し、正面から写した UV を付ける
    cx, cz = C.FACE_CENTER
    bm = bmesh.new()
    bm.from_mesh(head.data)
    keep = set()
    for f in bm.faces:
        c, n = f.calc_center_median(), f.normal
        if c.y < -0.03 and abs(c.x - cx) < C.FACE_SPAN / 2 and cz - 0.06 < c.z < cz + C.FACE_TOP and n.y < -0.25:
            keep.add(f)
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if f not in keep], context='FACES')
    bm.normal_update()
    for v in bm.verts:
        v.co = v.co + v.normal * FACE_OFFSET
    uv = bm.loops.layers.uv.verify()
    for f in bm.faces:
        for l in f.loops:
            l[uv].uv = ((l.vert.co.x - cx) / C.FACE_SPAN + 0.5, (l.vert.co.z - cz) / C.FACE_SPAN + 0.5)
    me = bpy.data.meshes.get(name) or bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    while len(me.uv_layers) > 1:
        me.uv_layers.remove(me.uv_layers[0])
    me.uv_layers[0].name = 'Game'
    o = bpy.data.objects.get(name) or bpy.data.objects.new(name, me)
    if o.name not in bpy.context.collection.objects:
        bpy.context.collection.objects.link(o)
    return o


def face_rest(src, head):
    # 表情を描く元の顔（上が 0 行目、FACE_SIZE 四方）
    face = bake(src, [face_patch(head, 'FacePatch_L0')], FACE_SIZE, 'Tex_Face')
    fill_holes(face)
    return pixels_of(face)[::-1, :, :3].astype(np.float64)


def face_atlas(rest, file):
    # 6 つの表情を 3 列 2 段に並べた絵。返すのは JPEG と、Blender の向き（下が 0 行目）の画素
    k, t = FACE_SIZE // FACE_TILE, FACE_TILE
    grid = np.zeros((2 * t, 3 * t, 3))
    for i, f in enumerate(expressions(rest)):
        r, c = divmod(i, 3)
        grid[r * t:(r + 1) * t, c * t:(c + 1) * t] = f.reshape(t, k, t, k, 3).mean((1, 3))
    out = bpy.data.images.get('FaceGrid')
    if out:
        bpy.data.images.remove(out)
    out = bpy.data.images.new('FaceGrid', 3 * t, 2 * t)
    p = np.ones((2 * t, 3 * t, 4), np.float32)
    p[:, :, :3] = np.clip(grid[::-1], 0, 1)
    out.pixels.foreach_set(p.ravel())
    out.filepath_raw = file
    out.file_format = 'JPEG'
    out.save()
    return open(file, 'rb').read(), p[:, :, :3]


def face_parts(patch, atlas_index, pixels, prefix=''):
    # 表情ごとに、UV を絵の升目へずらした写し
    out = []
    edge = 0.5 / FACE_TILE  # 隣の升目の色を拾わない
    for i in range(6):
        r, c = divmod(i, 3)
        old = bpy.data.objects.get(f'{prefix}FACE_{i}')
        if old:
            bpy.data.objects.remove(old)
        o = patch.copy()
        o.data = patch.data.copy()
        o.name = o.data.name = f'{prefix}FACE_{i}'
        uv = np.empty(len(o.data.loops) * 2, np.float32)
        o.data.uv_layers['Game'].data.foreach_get('uv', uv)
        uv = uv.reshape(-1, 2)
        # 絵の上が 0 段目なので、Blender の向き（下が 0）では 1 - r 段目
        uv[:, 0] = (c + np.clip(uv[:, 0], edge, 1 - edge)) / 3
        uv[:, 1] = (1 - r + np.clip(uv[:, 1], edge, 1 - edge)) / 2
        o.data.uv_layers['Game'].data.foreach_set('uv', uv.ravel())
        out.append(('HEAD', o, atlas_index, pixels))
    return out


def face_preview(file=TEXTURES + 'faces_preview.png'):
    # 6 つの表情を、描いた大きさのまま並べて PNG にする（EYES・MOUTH を決めるとき）
    os.makedirs(TEXTURES, exist_ok=True)
    rest = face_rest(bpy.data.objects['Src'], bpy.data.objects['L0_HEAD'] if 'L0_HEAD' in bpy.data.objects else work_head())
    grid = np.zeros((2 * FACE_SIZE, 3 * FACE_SIZE, 3))
    for i, f in enumerate(expressions(rest)):
        r, c = divmod(i, 3)
        grid[r * FACE_SIZE:(r + 1) * FACE_SIZE, c * FACE_SIZE:(c + 1) * FACE_SIZE] = f
    save_png(grid, file)
    return file


def work_head():
    # 作業用の形の、頭の部分だけの写し（表情の下見用）
    work = bpy.data.objects['Work']
    co, ed = arrays(work.data)
    made = split(work, np.where(co[:, 2] >= C.NECK_CUT, HEAD, SKIRT), 'Look_', 0)
    for name, o in made.items():
        if name != 'HEAD':
            bpy.data.objects.remove(o)
    return made['HEAD']


def save_png(rgb, file):
    # rgb は上が 0 行目
    h, w = rgb.shape[:2]
    image = bpy.data.images.new('Out', w, h)
    p = np.ones((h, w, 4), np.float32)
    p[:, :, :3] = np.clip(rgb[::-1], 0, 1)
    image.pixels.foreach_set(p.ravel())
    image.filepath_raw = file
    image.file_format = 'PNG'
    image.save()
    bpy.data.images.remove(image)


def montage(files, out, columns=None, crop=None):
    # PNG を横（columns ごとに折り返し）に並べる。crop = (上, 下, 左, 右) の割合
    tiles = []
    for f in files:
        image = bpy.data.images.load(f, check_existing=False)
        p = pixels_of(image)[::-1, :, :3].copy()
        bpy.data.images.remove(image)
        if crop:
            h, w = p.shape[:2]
            p = p[int(h * crop[0]):int(h * crop[1]), int(w * crop[2]):int(w * crop[3])]
        tiles.append(p)
    columns = columns or len(tiles)
    rows = [tiles[i:i + columns] for i in range(0, len(tiles), columns)]
    rows[-1] += [np.zeros_like(tiles[0])] * (columns - len(rows[-1]))
    save_png(np.concatenate([np.concatenate(r, 1) for r in rows], 0), out)
    return out


# ---- 手順 ----

def prepare(name, glb):
    # 読み込み、作業用の形（約 40 万面）を作り、両方の腕を構えの形に曲げる
    use(name)
    t = time.time()
    src = load(glb, C.SCALE)
    px = atlas(base_image(src))
    work = decimated(src, 'Work', WORK_FACES / len(src.data.polygons))
    reshape(work, vertex_colors(work.data, px), True)
    reshape(src, vertex_colors(src.data, px), False)
    src.hide_set(True)
    print(f'prepare: {time.time() - t:.0f} 秒、元 {len(src.data.polygons)} 面、作業用 {len(work.data.polygons)} 面')


def classified():
    work = bpy.data.objects['Work']
    m = work.data
    co, ed = arrays(m)
    col = np.stack([attribute(m, c) for c in 'rgb'], 1)
    return work, co, classify(co, col, ed, attribute(m, 'moved'))


PART_COLORS = [(0.9, 0.5, 0.1), (0.9, 0.85, 0.2), (0.6, 0.2, 0.8), (0.2, 0.5, 0.95), (0.2, 0.8, 0.3), (0.9, 0.2, 0.2), (0.05, 0.68, 0.66), (0.3, 0.3, 0.3)]


def preview(name=None):
    # 部位を色で塗った写し 'Parts' を作る。UPPER 橙、HEAD 黄、LOCKS 紫、SKIRT 青、SHIN 緑、SHOE 赤、捨てる 灰
    use(name or C.NAME)
    work, co, part = classified()
    old = bpy.data.objects.get('Parts')
    if old:
        bpy.data.objects.remove(old)
    o = work.copy()
    o.data = work.data.copy()
    o.name = 'Parts'
    bpy.context.collection.objects.link(o)
    color = np.array(PART_COLORS)[np.where(part < 0, 7, part)]
    attr = o.data.color_attributes.new('Part', 'FLOAT_COLOR', 'POINT')
    attr.data.foreach_set('color', np.concatenate([color, np.ones((len(color), 1))], 1).astype(np.float32).ravel())
    mat = bpy.data.materials.get('Parts') or bpy.data.materials.new('Parts')
    mat.use_nodes = True
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    nodes.clear()
    a = nodes.new('ShaderNodeVertexColor')
    a.layer_name = 'Part'
    e = nodes.new('ShaderNodeEmission')
    out = nodes.new('ShaderNodeOutputMaterial')
    links.new(a.outputs[0], e.inputs[0])
    links.new(e.outputs[0], out.inputs[0])
    o.data.materials.clear()
    o.data.materials.append(mat)
    for other in bpy.data.objects:
        if other.name != 'Parts' and other.type == 'MESH':
            try:
                other.hide_set(True)
            except RuntimeError:
                pass
    print('頂点の数:', {part_names()[k] if k >= 0 else '捨てる': int((part == k).sum()) for k in range(-1, len(part_names()))})
    return o


def hide_for_bake(src):
    # bake_hide() の頂点を元の形から消す。焼けなかった所は、まわりの色で埋まる
    if not C.bake_hide:
        return
    m = src.data
    co, _ = arrays(m)
    gone = C.bake_hide(co, np.stack([attribute(m, c) for c in 'rgb'], 1))
    if not gone.any():
        return
    bm = bmesh.new()
    bm.from_mesh(m)
    bm.verts.ensure_lookup_table()
    bmesh.ops.delete(bm, geom=[bm.verts[i] for i in np.where(gone)[0]], context='VERTS')
    bm.to_mesh(m)
    bm.free()
    print(f'焼く前に消した頂点: {int(gone.sum())}')


def build(name=None, out=None):
    # 作業用の形から、部位・段階・模様・表情を作り、build/cast/<名前>.kpc に書く。ゲームに入れる形は、これを元に detail.py が作る
    use(name or C.NAME)
    os.makedirs(TEXTURES, exist_ok=True)
    t = time.time()
    src = bpy.data.objects['Src']
    for o in list(bpy.data.objects):
        if o.name[:3] in ('L0_', 'L1_', 'L2_') or o.name.startswith(('FacePatch', 'Parts', 'Look_')):
            bpy.data.objects.remove(o)
    hide_for_bake(src)
    work, co, part = classified()
    legs = leg_joints(co, part)
    levels = whole_levels(work, part)
    atlases, pixels = [], {}
    for level in range(3):
        # 2 倍で焼いて縮める（近くで画素の縁がギザギザにならない）
        image = bake(src, levels[level], LEVELS[level][1] * 2, f'Tex_L{level}')
        mark_patches(image, levels[level])
        fill_holes(image)
        shrink(image, 2)
        file = TEXTURES + f'{C.NAME}_l{level}.jpg'
        image.filepath_raw = file
        image.file_format = 'JPEG'
        image.save()
        atlases.append(open(file, 'rb').read())
        pixels[level] = pixels_of(image)[:, :, :3].copy()
    # 表情は段階ごとの頭に合わせた面に、同じ絵を貼る
    data, face_pixels = face_atlas(face_rest(src, levels[0][HEAD]), TEXTURES + f'{C.NAME}_faces.jpg')
    atlases.append(data)
    parts = []
    for level in range(4):
        use_level = min(level, 2)
        row = [(n, o, use_level, pixels[use_level]) for n, o in zip(part_names(), levels[use_level])]
        if C.FAR_SHOE_FALLBACK and use_level == 2 and not len(levels[2][SHOE].data.polygons):
            # Keep feet visible if a coarse decimation erases an entire sole.
            row[SHOE] = ('SHOE', levels[1][SHOE], 1, pixels[1])
        thigh = row.pop() if C.SHORTS_CUT else None
        if level < 3:
            row += face_parts(face_patch(levels[level][HEAD], f'FacePatch_L{level}'), 3, face_pixels, f'L{level}_')
        else:
            row += [('FACE', None, 0, None)] * 6
        if thigh is not None:
            row.append(thigh)
        parts.append(row)
    path = out or REPO + 'build/cast/' + C.NAME + '.kpc'
    os.makedirs(os.path.dirname(path), exist_ok=True)
    report = export(path, parts, atlases, legs)
    print(f'build: {time.time() - t:.0f} 秒 → {path}（{os.path.getsize(path) // 1024} KB）')
    print('膝・足首の中心（VARM）:', np.round(legs[0], 3), np.round(legs[1], 3))
    for level in range(3):
        print(f'L{level} UV（詰め込み率、島、1 m あたり画素 10/50/90%）:', uv_report(levels[level], LEVELS[level][1]))
    bad = [r for r in report if r[3] < 0.75]
    if bad:
        print('表を向く面が少ない形（法線を確かめる）:', bad)
    for o in bpy.data.objects:
        if o.name.startswith(('L0_', 'L1_', 'L2_', 'FacePatch')) and o.name in bpy.context.view_layer.objects:
            o.hide_set(True)
    return report

