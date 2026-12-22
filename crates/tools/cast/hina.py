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

# 目と口の絵（face.py）
IRIS = [(.34, .16, .08), (.74, .42, .12), (1.0, .85, .45), (.22, .09, .05)]
LASH = (.27, .13, .09)
BROW = (.50, .31, .24)
LIPS = 'smile'
