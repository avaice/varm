# Mia: settings measured from the supplied textured source, in Blender metres.
SCALE = 1.772
UV_PACK_SHAPE = "AABB"  # avoid long concave-island packing for this GLB
SHOULDER = [-0.144, 0.018, 1.375]
ELBOW = [-0.208, 0.013, 1.137]
WRIST = [-0.263, -0.018, 0.904]
ARM_RADIUS = 0.087
ARM_LOW = 0.76
ARM_SIDE = 0.119
WAIST_CUT = 1.186
NECK_CUT = 1.444
LOCKS_CUT = 1.515
HAIR_TOP = 1.565
HAIR_LOW = 0.92
LEG_X = 0.076
LEG_Y = 0.008
THIGH_TOP = 0.758
ANKLE_CUT = 0.085
FACE_CENTER = (-0.003, 1.566)
FACE_SPAN = 0.167
EYES = [(101, 241), (408, 241)]
MOUTH = (253, 430)
EYE = (85, 70)

def hair(col):
    r,g,b = col.T
    return (r < 0.48) | ((b > g + 0.08) & (r < 0.61))
def skirt(col):
    r,g,b = col.T
    return np.zeros(len(col), dtype=bool)
def arm_skip(col):
    r,g,b = col.T
    return r < 0.44
def leather(col):
    return col[:,0] < 0.43
def upper(co, col, edges, hair):
    return (co[:,2] > 1.015) & (np.abs(co[:,0]) < 0.12) & (co[:,1] < -0.035) & (col[:,0] > 0.53)

def arm_region(co, col):
    x, y, z = co.T
    # Keep the black lace cuff attached to the hands without pulling the dark
    # skirt and the two pink-backed hair locks into the rifle pose.
    cuff = (z < 0.954) & (z > 0.80) & (np.abs(x) > 0.223) & (np.abs(y) < 0.086)
    return (~arm_skip(col) & ((y < 0.080) | (z > 1.31))) | cuff

def hair_region(co, col):
    x, y, z = co.T
    # Below the clip, follow the source's trailing volume, not the similarly
    # coloured corset surface or the fronts of the pink sleeves.
    fall = (np.abs(x) > 0.118) & (y > 0.065)
    return np.where(z > 1.48, hair(col), fall & (hair(col) | (col[:,0] < 0.88)))

LOD_RATIOS = (0.29, 0.115, 0.040)
FAR_SHOE_FALLBACK = True

def classify_override(co, col, part, moved):
    x, y, z = co.T
    side = x < -0.012
    lower = z < 0.754
    # The source legs are continuous. Cut their entire cross-section at
    # the actual engine pivots; a radial crop opens holes at calf and toes.
    part[lower] = -1
    part[lower & side & (z <= 0.085)] = 5
    part[lower & side & (z > 0.085) & (z < 0.575)] = 4
    # Remove tiny unposed cuff fragments outside the hair and skirt.
    loose = (z < 0.931) & (z > 0.81) & (np.abs(x) > 0.229) & (y < 0.073) & ~(moved > 0)
    part[loose] = -1
    return part

def upper_backing(position, normal, uv, material):
    # Closed blouse/corset lining. The original scan underneath the dropped
    # arms is open; these recessed sections use the nearby baked cloth swatches.
    sections = (
        # height, half-width, front, back, in posed Blender metres
        (0.974, 0.081, -0.098, 0.040),
        (1.042, 0.085, -0.104, 0.044),
        (1.087, 0.084, -0.110, 0.046),
        (1.120, 0.084, -0.108, 0.044),
        (1.177, 0.084, -0.108, 0.031),
        (1.230, 0.091, -0.129, 0.046),
        (1.280, 0.105, -0.139, 0.062),
        (1.340, 0.112, -0.112, 0.070),
        (1.391, 0.102, -0.087, 0.062),
        (1.425, 0.062, -0.070, 0.046),
    )
    k = 12
    ring = []
    for y, w, front, back in sections:
        for j in range(k):
            theta = 2 * np.pi * j / k
            ring.append([w * np.cos(theta), y - 1.06, -(front + back) / 2 + (back - front) / 2 * np.sin(theta)])
    ring += [[0., sections[0][0] - 1.06, 0.04], [0., sections[-1][0] - 1.06, 0.015]]
    ring = np.array(ring)
    faces = []
    for i in range(len(sections)-1):
        for j in range(k):
            a, b = i*k+j, i*k+(j+1)%k
            faces.extend(((a, a+k, b), (a+k, b+k, b)))
    top = (len(sections) - 1)*k
    for j in range(k):
        q = (j + 1) % k
        faces.extend(((len(ring)-2, j, q), (len(ring)-1, top+q, top+j)))
    pts = ring[np.array(faces)]
    ns = np.cross(pts[:,1]-pts[:,0], pts[:,2]-pts[:,0])
    ns /= np.maximum(np.linalg.norm(ns,axis=1), 1e-9)[:,None]
    mid = pts.mean(1)
    candidates = (np.abs(position[:,0]) < 0.14) & (material != 5)
    ids = np.flatnonzero(candidates)
    if not len(ids):
        ids = np.arange(len(position))
    delta = (position[ids][None,:,:] - mid[:,None,:]) * np.array([1,2.2,0.8])
    d = np.sum(delta**2,axis=2)
    dark = material[ids] == 8
    if dark.any():
        d[(mid[:,1] < 0.08)] += (~dark)[None,:] * 1.0
    ids = ids[np.argmin(d,axis=1)]
    samples = np.repeat(uv[ids], 3, axis=0)
    return pts.reshape(-1,3), np.repeat(ns,3,axis=0), samples, np.repeat(material[ids], 3)


# 腕が体に付いていて、元の GLB に模様がない所の埋め方。場所は、体を軸のまわりに開いた絵の上の、角度と高さ（m）。
# 角度は正面が 0 で、右手の側が正。4 つの数は四角（左、右、下、上）、並びは多角形
MEND = dict(
    axis=0.0087,
    close=[(76.8, 99.5, 0.813, 0.897),
          (-98.8, -78.5, 0.821, 0.895)],
    body=[(-123.9, -65.3, 1.277, 1.329)],
    find=[(-131, -61.3, 1.212, 1.4),
          (59.6, 128.2, 1.212, 1.4),
          (-98.8, -77.3, 0.82, 0.875),
          (74.4, 99, 0.82, 0.876)],
    fill=[(-122.7, -52.2, 0.96, 1.212),
          (-102.4, -73.7, 0.87, 0.993),
          (67.2, 119.1, 0.96, 1.212),
          (75.6, 101.9, 0.873, 0.97),
          (-83.3, -76.1, 1.26, 1.287)],
    avoid=[(-180, -128.6, 0.927, 1.212),
          (128.2, 180, 0.927, 1.212),
          (3.9, 67.2, 0.927, 1.113),
          (-43.8, 39.8, 1.119, 1.212),
          (-180, -127.4, 1.212, 1.447),
          (-58.2, -12.8, 1.212, 1.447),
          (-39.1, 39.8, 1.303, 1.447),
          (123.4, 180, 1.212, 1.447),
          (30.2, 58.9, 1.212, 1.447),
          [(58.9, 1.447), (79.2, 1.447), (67.2, 1.34), (58.9, 1.34)],
          [(-78.5, 1.447), (-58.2, 1.447), (-58.2, 1.327), (-65.3, 1.333)]],
    notch=[(0.015, (-113.1, -69.6, 0.879, 1.063))],
    copy=[('move', 68.1, 0, 5, (-125.1, -86.4, 0.867, 1.119)),
          ('flip', -53.2, 0, 5, (-86.4, -51, 0.867, 1.119)),
          ('flip', 31.2, 0, 5, (66.1, 120.5, 0.867, 1.119)),
          ('move', 164.8, 0, 0, (-123.9, -98.8, 1.119, 1.2)),
          ('flip', -16.4, 0, 0, (-98.8, -73.7, 1.119, 1.2)),
          ('move', 114.7, 0, 0, (-73.7, -51, 1.119, 1.2)),
          ('flip', 66.6, 0, 0, (67.2, 92.3, 1.119, 1.2)),
          ('move', -53, 0, 0, (92.3, 119.8, 1.119, 1.2)),
          ('move', 136.2, 0, 0, (-123.9, -107.1, 1.2, 1.237)),
          ('flip', -39.1, 0, 0, (-107.1, -90.4, 1.2, 1.237)),
          ('move', 102.7, 0, 0, (-90.4, -73.7, 1.2, 1.237)),
          ('flip', -22.3, 0, 0, (-73.7, -51, 1.2, 1.237)),
          ('move', -53.7, 0, 0, (66.1, 82.8, 1.2, 1.237)),
          ('flip', 55.9, 0, 0, (82.8, 99.5, 1.2, 1.237)),
          ('move', -87.2, 0, 0, (99.5, 116.2, 1.2, 1.237)),
          ('flip', 72.6, 0, 0, (116.2, 123.4, 1.2, 1.237))],
)
