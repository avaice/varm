# 紬。元の形と色は添付の GLB。裾、髪、肩掛け鞄を別々に扱う。
SCALE = 1.731
SHOULDER = [-0.124, 0.012, 1.391]
ELBOW = [-0.178, 0.004, 1.152]
WRIST = [-0.223, -0.016, 0.936]
ARM_RADIUS = 0.077
ARM_LOW = 0.81
ARM_SIDE = 0.101
HAIR_TOP = 1.6
HAIR_LOW = 1.395
LOCKS_CUT = 1.505
NECK_CUT = 1.459
WAIST_CUT = 1.205
HEM = 0.466
FACE_CENTER = (0.000, 1.553)
FACE_SPAN = 0.152
FACE_TOP = 0.067
EYES = [(127, 244), (387, 244)]
EYE = (71, 48)
MOUTH = (253, 421)
LINE = (0.19, 0.17, 0.15)
LIP = (0.52, 0.30, 0.27)
FAR_SHOE_FALLBACK = True
UV_PACK_SHAPE = 'AABB'
LOD_RATIOS = (0.56, 0.21, 0.083)

def hair(col):
    r, g, b = col.T
    return (r < .58) & (g < .52) & (r-g > .012) & (g-b < .055)

def hair_region(co, col):
    return (co[:,2] > HAIR_LOW) & (hair(col) | ((co[:,2] > 1.60) & (col[:,0] < .7)))

def skirt(col):
    r, g, b = col.T
    return ((g > r + .012) & (g < .57)) | ((r > .74) & (g > .70) & (r-b < .13))

def leather(col):
    r, g, b = col.T
    return (r > g+.035) & (g>b+.022) & (r<.67)

def arm_region(co, col):
    x, y, z = co.T
    r, g, b = col.T
    sleeve = (r > .60) & (g > .54)
    armband = (r > .60) & (r-g > .18) & (b < .43) & (z > 1.18) & (z < 1.36)
    return (np.abs(x) > .105 + (z < 1.09)*.035) & (sleeve | armband)

def upper(co, col, edges, hair):
    x,y,z=co.T
    r,g,b=col.T
    brown = (r>g+.035) & (g>b+.02)
    bag = (x < -.033) & (x > -.185) & (y < -.115) & (z > .828) & (z < 1.12)
    return (bag & (brown | (r > .4))) | ((z > 1.04) & (y < -.089) & brown)

# 目と口の絵（face.py）
IRIS = [(.05, .20, .17), (.10, .47, .33), (.60, .91, .68), (.03, .11, .11)]
LASH = (.10, .08, .09)
BROW = (.24, .20, .21)
LIPS = 'faint'
FACE_HAIR = False
