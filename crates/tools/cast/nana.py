# Nana の設定（varm_cast.py が読む）。元の GLB は git の外（ポニーテールを一つにまとめたもの）
# 色は元のテクスチャの値（0〜1）、座標は Blender（Z が上、-Y が前、右手が -X）、単位は m

SCALE = 1.827  # 首が 1.48 m に来る大きさ

# 立った形の右腕（腕は体の横に下ろしている）
SHOULDER = [-0.13, -0.03, 1.38]
ELBOW = [-0.18, -0.065, 1.12]
WRIST = [-0.235, -0.08, 0.97]

# 表情の絵に写す範囲の中心（X, Z）と、絵（512 四方）の上の右目・左目・口の中心
FACE_CENTER = (0.0, 1.592)
FACE_TOP = 0.04  # 目の上端（1.626）のすぐ上まで。上は前髪
EYES = [(92, 228), (402, 228)]
EYE = (84, 74)
MOUTH = (246, 430)


def hair(col):
    # 暗い紫（リボンと裾の紫は明るい）
    r, g, b = col[:, 0], col[:, 1], col[:, 2]
    return (r < 0.6) & (g < 0.44) & (r - g > 0.07) & (b - g > 0.03) & (b - g < r - g)


def lilac(col):
    # リボン・帯・裾の明るい紫
    r, g, b = col[:, 0], col[:, 1], col[:, 2]
    return (g >= 0.44) & (b - g > 0.06) & (r - g > 0.1) & (r < 0.85)


def arm_skip(col):
    return hair(col) | lilac(col)


def skirt(col):
    return ~hair(col)


ARM_LOW = 0.87  # 手の先の高さ。これより下はドレス
HEM = 0.26  # ドレスの裾（0.28 m）のすぐ下


def arm_space(co):
    # 手のすぐ内側の、白いドレスの脇（袖口より下）
    return (co[:, 2] < 0.99) & (np.abs(co[:, 0]) < 0.205)


def extra(co, col, edges):
    # 腕を曲げた後に、手の内側の跡として残った破片（この高さのドレスは |x| < 0.2）
    return (co[:, 2] > 0.86) & (co[:, 2] < 1.0) & (np.abs(co[:, 0]) > 0.205)


def bake_hide(co, col):
    # 前髪の奥の額。前髪の束の隙間から、肌の色を焼かない
    r, g, b = col[:, 0], col[:, 1], col[:, 2]
    skin = (r > 0.8) & (g > 0.68) & (r - b < 0.25)
    return skin & (co[:, 2] > 1.635) & (co[:, 2] < 1.76) & (co[:, 1] < 0.0) & (np.abs(co[:, 0]) < 0.1)

# 目と口の絵（face.py）
IRIS = [(.24, .13, .42), (.50, .31, .76), (.90, .76, .99), (.17, .08, .31)]
LASH = (.21, .09, .17)
BROW = (.46, .28, .36)
LIPS = 'calm'
