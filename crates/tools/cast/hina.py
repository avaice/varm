# Hina: original GLB hoodie, backpack, shorts, and sneakers.
SCALE = 1.75
SHOULDER = [-0.132, 0.003, 1.386]
ELBOW = [-0.185, -0.033, 1.157]
WRIST = [-0.225, -0.056, 0.885]
ARM_RADIUS = 0.092
ARM_SIDE = 0.105
ARM_LOW = 0.735
NECK_CUT = 1.452
LOCKS_CUT = 1.495
HAIR_TOP = 1.624
HAIR_LOW = 1.423
WAIST_CUT = 1.15
LEG_X = 0.104
LEG_Y = 0.015
KNEE_CUT = .528
ANKLE_CUT = .153
SHORTS_CUT = .914
FACE_CENTER = (-0.002, 1.552)
FACE_SPAN = .154
FACE_TOP = .074
EYES = [(120, 222), (420, 211)]
EYE = (78, 62)
MOUTH = (267, 414)
LASH_ENDS = [(1.0, .27, 1.06, .46)]
LINE = (.31, .21, .17)
LIP = (.60, .30, .25)
LOD_RATIOS = (.49, .17, .063)
UV_PACK_SHAPE = 'AABB'
FAR_SHOE_FALLBACK = True

def hair(col):
    r,g,b = col.T
    return (r > .44) & (r < .78) & (g > .30) & (r-g > .069) & (g-b>.023) & (g-b < .15)

def hair_region(co,col):
    x,y,z = co.T
    return (z > HAIR_LOW) & (hair(col) | ((z > 1.585) & (col[:,0] < .78)))

def arm_region(co, col):
    x,y,z = co.T
    r,g,b=col.T
    outer = np.abs(x) > np.interp(z,[.74,.94,1.11,1.30,1.41],[.172,.16,.135,.108,.095])
    packed = (y > .105) & (np.abs(x) < .159)
    return outer & ~packed & (z < 1.455)

def upper(co,col,edges,hair):
    x,y,z=co.T
    r,g,b=col.T
    jacket = (z > .815) & (r > .65) & (g > .48) & (r-b > .25)
    backpack = (z > .875) & (y > .047) & (np.abs(x)<.159) & (r>.65) & (g>.64)
    return (jacket | backpack) & ~hair

def knee_backing(p, n, uv, mat):
    """Small painted surface inside the split knee, visible only when it bends."""
    skin = np.flatnonzero(mat == 5)
    if not len(skin):
        skin = np.arange(len(p))
    target = np.array([0., -.019, .036])
    tex = uv[skin[np.argmin(np.linalg.norm(p[skin] - target, axis=1))]]
    center = np.array([.003, .005, -.002])
    radii = np.array([.050, .062, .064])
    rings = []
    for t in np.linspace(-np.pi/2, np.pi/2, 5):
        a = np.arange(10) * 2*np.pi/10
        rings.append(np.stack((np.cos(t)*np.cos(a), np.full(10, np.sin(t)), np.cos(t)*np.sin(a)), axis=1))
    dirs = np.concatenate(rings)
    verts = center + dirs*radii
    normals = dirs/radii
    normals /= np.linalg.norm(normals, axis=1)[:,None]
    faces = []
    for j in range(4):
        for i in range(10):
            a,b,c,d=j*10+i,j*10+(i+1)%10,(j+1)*10+i,(j+1)*10+(i+1)%10
            for tri in [(a,b,c),(b,d,c)]:
                v=verts[list(tri)]
                cross=np.cross(v[1]-v[0],v[2]-v[0])
                if np.linalg.norm(cross)<1e-8:
                    continue
                faces.append(tri if np.dot(cross,v.mean(0)-center)>0 else tri[::-1])
    index=np.asarray(faces,int).ravel()
    return verts[index],normals[index],np.tile(tex,(len(index),1)),np.full(len(index),5)


# 腕が体に付いていて、元の GLB に模様がない所の埋め方。場所は、体を軸のまわりに開いた絵の上の、角度と高さ（m）。
# 角度は正面が 0 で、右手の側が正。4 つの数は四角（左、右、下、上）、並びは多角形
MEND = dict(
    axis=0.0332,
    find=[[(-132.2, 1.393), (-38.6, 1.393), (-38.6, 0.953), (-135.8, 0.953), (-133.4, 1.193)],
          [(36.2, 1.393), (141.3, 1.393), (141.3, 0.953), (32.6, 0.953), (31.4, 1.16)]],
    fill=[[(-123.6, 1.367), (-79.7, 1.387), (-51, 1.36), (-51, 1.267), (-64.9, 1.26), (-64.9, 1.16), (-51, 1.157), (-51, 1.083), (-64.9, 1.083), (-64.9, 0.97), (-108.3, 0.961), (-114.1, 1.027), (-116.5, 1.14), (-123.6, 1.26)],
          [(48.1, 1.34), (61.3, 1.373), (130.6, 1.367), (128.2, 1.207), (138.9, 1.2), (138.9, 1.097), (123.4, 1.087), (119.8, 0.967), (69.6, 0.961), (66.5, 1.06), (48.1, 1.06), (48.1, 1.167), (49.8, 1.207)]],
    avoid=[(-180, -131, 0.7, 1.46),
          (140.1, 180, 0.7, 1.46),
          (-39.1, 36.2, 0.7, 1.46),
          (-131, -36.7, 1.34, 1.46),
          [(35, 1.46), (141.3, 1.46), (141.3, 1.173), (127.7, 1.173), (127.7, 1.317), (73.2, 1.35), (61.3, 1.317), (48.1, 1.317), (48.1, 1.387), (35, 1.387)],
          (-131, 140.1, 0.7, 0.957)],
    copy=[('flip', -61.3, 0, 4, (-81.1, -60.6, 0.952, 1.003)),
          ('move', -25.8, 0, 4, (-109.3, -81.1, 0.952, 1.003)),
          ('flip', 48.9, 0, 4, (48.1, 63.2, 0.952, 1.003)),
          ('flip', 118.6, 0, 4, (99.5, 119.8, 0.952, 1.003)),
          ('move', -123, 0, 4, (63.2, 80.4, 0.952, 1.003)),
          ('move', -140.9, 0, 4, (80.4, 99.5, 0.952, 1.003))],
)
