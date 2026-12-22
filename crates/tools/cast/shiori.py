# Shiori の設定（varm_cast.py が読む）。元の GLB は git の外
# 色は元のテクスチャの値（0〜1）、座標は Blender（Z が上、-Y が前、右手が -X）、単位は m

SCALE = 1.76  # 首が 1.48 m に来る大きさ

# 立った形の右腕（腕は体の横に下ろしている）
SHOULDER = [-0.145, 0.01, 1.39]
ELBOW = [-0.205, 0.015, 1.16]
WRIST = [-0.245, 0.005, 0.95]

# 表情の絵（512 四方）の上の、右目・左目・口の中心
EYES = [(95, 222), (400, 220)]
MOUTH = (246, 402)


def brown(col):
    # 髪とかばんの茶色（腕章のオレンジは除く）
    r, g, b = col[:, 0], col[:, 1], col[:, 2]
    orange = (r > 0.75) & (g > 0.3) & (g < 0.65) & (b < 0.35)
    return (r - b > 0.1) & (r < 0.75) & ~orange


def blue(col):
    # ワンピースの青
    return col[:, 2] > col[:, 0] + 0.03


def hair(col):
    return brown(col)


def arm_skip(col):
    return brown(col) | blue(col)


def skirt(col):
    return blue(col)


def leather(col):
    r, b = col[:, 0], col[:, 2]
    return (r - b > 0.1) & (r < 0.75)


def bag_leather(col):
    lum = col.mean(1)
    return brown(col) & (lum < 0.62) & (lum > 0.2)


def upper(co, col, edges, hair):
    # 腰より下のカーディガンの裾と、右腰のかばん
    r, g, b = col[:, 0], col[:, 1], col[:, 2]
    z = co[:, 2]
    cream = (r > 0.72) & (g > 0.66) & (b > 0.55) & (r - b < 0.22)
    leather = bag_leather(col)
    sack = flood(leather & (co[:, 0] < -0.1) & (z > 0.88) & (z < 1.12) & (co[:, 1] < 0.03), leather & ~hair, edges)
    return (cream & (z > 1.0) & (z < 1.22)) | sack


def extra(co, col, edges):
    # 左腰の、原画にない 2 つ目のかばん（腕を曲げた後の位置で選ぶ）
    r, b = col[:, 0], col[:, 2]
    lum = col.mean(1)
    leather = (r - b > 0.12) & (lum < 0.62) & (lum > 0.2)
    box = (co[:, 0] > 0.10) & (co[:, 2] > 0.84) & (co[:, 2] < 1.14) & (co[:, 1] < 0.09)
    allowed = box & ~blue(col) & ((co[:, 1] < 0.03) | leather)
    return flood(leather & box & (co[:, 1] < 0.03), allowed, edges)

# 目と口の絵（face.py）
IRIS = [(.11, .12, .46), (.19, .33, .86), (.58, .86, 1.0), (.07, .07, .30)]
LASH = (.23, .10, .10)
BROW = (.42, .26, .24)
SPARK = 'star'
LIPS = 'smile'
