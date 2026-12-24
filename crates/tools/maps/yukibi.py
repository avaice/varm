#!/usr/bin/env python3
"""雪灯 / Yukibi. Build the level and its hand-drawn minimap together."""
import json
from pathlib import Path
from random import Random
from varm_map import Map

m = Map("yukibi")

HERE = Path(__file__).resolve().parent
solids, cuts, props, steps = m.solids, [], [], []
floor = [[0, 0, 66, 20.8], [0, 26.2, 66, 48]]
bridges = [(7,14), (29,36), (53,60)]
S, N, E, W = "-z", "+z", "+x", "-x"


def vec(*v):
    return [round(i, 4) for i in v]


def box(mat, a,b,c,d, low,high, panel=None, rot=None, kind="box", **opts):
    # Four footprint coordinates in the same order as a minimap rect.
    assert a<c and b<d and low<high, (a,b,c,d,low,high)
    item = dict(type=kind, material="yk_"+mat, min=vec(a,low,b), max=vec(c,high,d), **opts)
    if panel:
        item["panel"] = dict(side=panel[0], material="yk_"+panel[1])
    if rot:
        item["rotate"] = vec(*rot)
    solids.append(item)


def lamp(x,y,z,w=1.5,d=.3,k=18, tint=(1,.54,.25)):
    solids.append(dict(type="lamp", material="yk_copper", center=vec(x,y,z), size=vec(w,d),
                       color=vec(*(k*i for i in tint))))


def put(mat, x,z,y, w,h, side, thick=.075, mount="sugi"):
    # Position on the exterior plane; backs and edges never repeat the lettering.
    q = 1 if side in (N,E) else -1
    if mat is not None:
        x0 = x + (q*thick if side in (W,E) else 0)
        z0 = z + (q*thick if side in (N,S) else 0)
        place = m.wide_sign if mat in ("shop","bath","noren","inn_noren","mural") else m.sign
        place("yk_"+mat, (x0,y,z0), w,h, side, thick, "yk_"+mount)
        return
    if side in (N,S):
        rect = (x-w/2,min(z,z+q*thick),x+w/2,max(z,z+q*thick))
    else:
        rect = (min(x,x+q*thick),z-w/2,max(x,x+q*thick),z+w/2)
    box(mount, *rect, y-h/2,y+h/2)


def wall(mat,a,b,c,d,h=4, snow=True):
    box(mat,a,b,c,d,-.07,h)
    cuts.append(vec(a,b,c,d))
    if snow:
        box("snow",a-.055,b-.055,c+.055,d+.055,h,h+.17)


def prop(mat,a,b,c,d,h,base=0, snow=True, panel=None):
    box(mat,a,b,c,d,base-.01,base+h,panel=panel)
    props.append(vec(a,b,c,d))
    if snow:
        box("snow",a-.026,b-.026,c+.026,d+.026,base+h,base+h+.11)


def roof(a,b,c,d,y,rise=.95,e=.54):
    # Low, deep-eaved gables. Two pitched snow fields and a copper ridge cap.
    # S39/T58: weathered standing seams show through uneven snow on
    # the roadside shop, bridge kiosk and roof of the inn, not all buildings.
    thawed = (a,b) in {(46.6,26.2),(31.1,5.3),(30.8,16.5),(26.8,9.6),(10.9,26.22)}
    snow = "roofthaw" if thawed else "snow"
    box("sugi",a-e,b-e,c+e,d+e,y,y+.16)
    box("copper",a-e-.05,b-e-.05,c+e+.05,d+e+.05,y+.16,y+.25)
    a,b,c,d = a-e+.015,b-e+.015,c+e-.015,d+e-.015
    y+=.25
    if c-a>d-b:
        m=(b+d)/2
        box(snow,a,b,c,m,y,y+rise,kind="ramp",up=N)
        box(snow,a,m,c,d,y,y+rise,kind="ramp",up=S)
        box("copper",a-.08,m-.09,c+.08,m+.09,y+rise-.05,y+rise+.12)
    else:
        m=(a+c)/2
        box(snow,a,b,m,d,y,y+rise,kind="ramp",up=E)
        box(snow,m,b,c,d,y,y+rise,kind="ramp",up=W)
        box("copper",m-.09,b-.08,m+.09,d+.08,y+rise-.05,y+rise+.12)


def face(a,b,c,d,side,level,count,lit,windows=True):
    flat=side in (S,N)
    length=(c-a if flat else d-b)
    def pos(t):
        return (a+t,b if side==S else d) if flat else (c if side==E else a,b+t)
    cx,cz=pos(length/2)
    put(None,cx,cz,level+.26,length,.52,side,.085,"stone" if level==0 else "sugi")
    put(None,cx,cz,level+2.81,length,.23,side,.18)
    for i in range(count+1):
        px,pz=pos(.1+(length-.2)*i/count)
        put(None,px,pz,level+1.595,.165,2.15,side,.13,"cedar")
    for i in range(count):
        px,pz=pos(.1+(length-.2)*(i+.5)/count)
        if windows:
            tag = "shoji" if i in lit else "shade"
            w, h = (length-.2)/count-.28, 1.68
            yc = level+1.63
            if not level:
                if (a,b) in [(39,7), (15,7), (38,35.3)] and i != 0:
                    tag = ("komakusa_glass" if i == 1 else "komakusa_back") if (a,b) == (39,7) else "shopglass"
                    if tag == "komakusa_glass":
                        # The west garden wall ends at x=43.10, its snow cap
                        # at x=43.126. Keep 0.43 m of visible timber beside it.
                        # Shorten just the west jamb; leave the east one fixed.
                        px += .36
                        w -= .72
                if (a,b) in [(0,26), (5.7,38), (16,27.9)]:
                    tag = "bathglass"
                if ((a,b),i) in [((39,7),0),((15,7),1),((26.8,9.6),0),((0,0),2),((62,8),1),
                                  ((5.7,38),1),((38,35.3),0),((28.5,38.6),1),((20,36.4),0)]:
                    tag,w,h,yc = "door",min(1.96,w),2.37,1.185
                elif (i+int(a+b))%3 == 1 and tag == "shade":
                    put(None,px,pz,yc,w,h,side,.094,"cedar")
                    for j in range(6):
                        sx,sz=pos(.1+(length-.2)*(i+.5)/count + (j-2.5)*w/6)
                        put(None,sx,sz,yc,.092,h+.124,side,.14,"sugi")
                    continue
            put(tag,px,pz,yc,w,h,side,.105)
        if i in lit:
            q=1 if side in (N,E) else -1
            nx,nz=(0,q) if flat else (q,0)
            lamp(px+.42*nx,level+2.88,pz+.42*nz,.58 if flat else .32,.32 if flat else .58,30)
    # Eave covers the light fixtures.
    put(None,cx,cz,level+3.0,length+.38,.15,side,.77,"copper")
    put(None,cx,cz,level+3.14,length+.29,.13,side,.68,"snow")


def house(a,b,c,d,h,side,lit=(),skin="plaster",count=3):
    wall(skin,a,b,c,d,h,False)
    face(a,b,c,d,side,0,count,lit)
    if h>6.15:
        face(a,b,c,d,side,3.2,count,[i for i in range(count) if i%3==1])
    roof(a,b,c,d,h,min(1.6,(min(c-a,d-b)+1)*.24))


def frame(a,b,c,d,h=2.8):
    # Post + black foot, kept on minimap even in front of an open passage.
    box("cedar",a,b,c,d,0,h)
    box("stone",a-.035,b-.035,c+.035,d+.035,0,.32)
    props.append(vec(a,b,c,d))


def gate(a,c,z):
    for x in (a,c):
        frame(x-.18,z-.18,x+.18,z+.18,3.27)
    box("cedar",a-.42,z-.17,c+.42,z+.17,2.66,2.94)
    roof(a-.18,z-.23,c+.18,z+.23,3.27,.53,.54)
    lamp((a+c)/2,3.18,z-.47,2.2,.32,16)


# Bank foundations. The stone coping and handrails connect without a gap.
box("sleet",-.075,-.05,66.075,21,-1.64,0)
box("sleet",-.075,25.975,66.075,48.05,-1.6,0)
box("stream",-1,21,67,26,-1.98,-1.22)
for a,c in [(0,7),(14,29),(36,53),(60,66)]:
    for z in [20.8,26.2]:
        box("stone",a,z-.16,c,z+.16,-1.36,1.18)
        box("snow",a-.01,z-.175,c+.01,z+.175,1.18,1.32)
for a,c in bridges:
    floor.append([a+.14,20.8,c-.14,26.2])
    box("deck",a,21,c,25.975,-.36,0)
    for x in [a,c]:
        box("red",x-.091,20.58,x+.091,26.42,-.07,.236)
        box("red",x-.091,20.58,x+.091,26.42,1.017,1.2)
        if a==29:
            box("red",x-.064,20.63,x+.064,26.37,.612,.723)
        box("sugi",x-.12,20.54,x+.12,26.46,1.2,1.31)
        box("snow",x-.106,20.59,x+.106,26.41,1.31,1.38)
        for z in [20.8,23.5,26.2]:
            box("red",x-.145,z-.14,x+.145,z+.14,-.42,1.45)
            box("copper",x-.18,z-.18,x+.18,z+.18,1.45,1.59)
# Banks of the creek continue beneath closed walkways.
for a,c in [(17,22),(43,48)]:
    wall("stone",a,18,c,29,3.25,False)
    box("cedar",a-.07,18.1,c+.07,28.9,3.25,5.78)
    roof(a-.07,18.1,c+.07,28.9,5.78)
    for x,side in [(a-.07,W),(c+.07,E)]:
        put("shoji",x,23.5,4.55,4.3,1.8,side)
        lamp(x+(.42 if side==E else -.42),5.69,23.5,.32,2.7,13)

# No artificial invisible perimeter. Buildings, slopes and high stone retainers.
for a,b,c,d,h in [(-1,0,0,48,3.25),(66,0,67,48,3.6),(0,-1,66,0,3.4),(0,48,66,49,3.7)]:
    wall("stone",a,b,c,d,h)
house(0,0,11,10,6.52,E,(0,2))
house(55,0,66,8,5.28,W,(0,),count=2)
house(0,10,5,18,4.15,E,(1,),count=2)
house(62,8,66,18,6.58,W,(1,),skin="sugi")
house(0,38,10,48,4.82,E,(1,))
house(55,40,66,48,6.49,W,(0,),count=2)
# South: the smoked-fish shops, bath ticket booth and service stairs.
house(15,7,24,12.5,6.45,S,(0,2),count=3)
house(39,7,50,11.4,4.25,S,(0,),skin="cedar")
house(26.8,9.6,33.8,14.1,4.15,S,(0,),skin="sugi",count=2)
house(37.7,14,47.5,18,4.42,N,(1,),count=3)
wall("stone",17,15.25,27.6,17.95,2.9)
wall("sugi",9.65,16.1,17,19.4,3.36,False)
roof(9.65,16.1,17,19.4,3.36,.8)
wall("stone",50.18,11.4,54.4,16.6,3.07)
prop("cedar",21,0,24.8,2.7,2.14)
prop("stone",40.2,2.4,43.1,7,1.92)
prop("sugi",31.1,5.3,35.6,7.3,2.10,0,False)
prop("stone",5,10.1,9.5,12.1,1.57)
prop("cedar",13.5,7,15,10,1.05)
prop("sugi",59.5,8,62,10.37,1.95)
prop("stone",48,19.53,57.19,20.55,2.43)
# Broad raised east service passage. End each flight on a real landing;
# leave space to turn at the foot, even when the route hugs the wall.
box("stone",54.4,13,62,16.6,-.05,1.0)
for b,d,up in [(10.99,13,N),(16.6,18.65,S)]:
    box("bathstone",54.4,b,62,d,0,1,kind="stairs",up=up,steps=6)
    steps.append(dict(rect=[54.4,b,62,d],up=up))
# Offset timber vent house on the approach to the red bridge.
house(30.2,15.8,37.7,18.1,3.42,S,(0,),count=2)
box("cedar",30.8,16.5,34.1,18.7,3.45,6.5)
put("shoji",32.45,16.5,5.59,2.75,1.04,S)
put("shoji",32.45,18.7,5.59,2.75,1.04,N)
roof(30.8,16.5,34.1,18.7,6.5,.82)
# Two routes into each objective: the waterfront and the sheltered inner lane.
house(16,27.9,25.8,32.1,5.4,N,(1,),skin="sugi")
wall("stone",25.8,26.4,26.73,30.8,2.15)
house(37.5,26.65,46.58,31,6.48,W,(0,),count=1)
house(20,36.4,28.50,42.5,4.6,N,(1,),count=2)
house(38,35.3,46.6,42,4.2,N,(0,),count=2)
house(28.5,38.6,34.1,43.4,4.27,N,(1,),skin="sugi",count=2)
wall("cedar",32.8,28.9,35.45,32.6,3.15)
prop("stone",27.4,32.1,29.2,36.2,2.42)
prop("sugi",35.6,40.4,38,42,1.93)
prop("stone",24,42.5,26.3,44.8,1.95)
prop("sugi",45.9,44.6,49.3,48,1.9)
prop("stone",18.1,39.3,20,41.65,1.2)
# A: open stone court outside the old town bath.
house(0,26,5.7,38,6.58,E,(0,1),count=3)
house(5.7,38,15.8,41.65,4.18,S,(0,2))
wall("cedar",10.9,26.22,16,30.3,3.24,False)
roof(10.9,26.22,16,30.3,3.24,.72)
box("bathstone",6,30.3,19.92,38,-.03,.065)
prop("stone",8.25,32,10.55,34.72,1.53,.065,False,(E,"basin"))
prop("cedar",15.65,34.75,17.12,35.87,1.77,.065)
gate(6.05,10.51,28.9)
put("bath",10.75,38,3.94,3.47,1.14,S,.84)
put("site_a",13.58,30.3,1.65,1.75,1.75,N,.12)
put("noren",10.75,37.82,2.08,2.8,1.4,S,.04)
# B: covered lobby of Kawane Inn. A deep timber balcony shades its genkan.
house(60.9,26.2,66,40,6.45,W,(0,2),count=4)
wall("cedar",46.58,26.2,53.5,31.15,4.49,False)
wall("sugi",57.62,26.2,60.9,29.1,4.49,False)
wall("plaster",46.6,35.3,49,39.35,4.49,False)
wall("cedar",53.8,38.9,61,40,4.49,False)
box("deck",46.6,28.55,60.9,39.65,-.05,.12)
box("sugi",46.6,26,60.9,40,4.49,4.86)
box("plaster",46.6,26.2,60.9,39.7,4.86,7.98)
face(46.6,26.2,60.9,39.7,S,4.86,4,(0,1,3))
roof(46.6,26.2,60.9,39.7,7.98,1.89,.91)
for z in (30.42,35.1,38.9):
    box("cedar",46.6,z-.17,60.9,z+.17,4.06,4.49)
for x in (50.36,56.88):
    for z in (30.42,35.1):
        frame(x-.21,z-.21,x+.21,z+.21,4.06)
for x in (51,56):
    for z in (28.3,32.8,37.2):
        lamp(x,4.39,z,1.68,.54,26,(1,.72,.48))
        # Timber-framed milky glass, in three panes under each ceiling bay.
        for dx in [-.844,-.28,.28,.844]:
            box("sugi",x+dx-.023,z-.31,x+dx+.023,z+.31,4.319,4.371)
        for dz in (-.287,.287):
            box("sugi",x-.825,z+dz-.023,x+.825,z+dz+.023,4.318,4.372)
prop("cedar",49,35.3,52.13,36.85,1.09,.12,False)
prop("sugi",55.5,32.45,57.25,35.3,1.98,.12,False)
put("site_b",53.5,28.56,1.75,1.62,1.62,E)
put("inn",51.7,26.2,2.34,1.22,3.66,S,.14)
put("door",57.45,38.9,1.36,2.04,2.48,S,.11)
put("inn_noren",55.56,26.2,3.75,3.42,1.71,S,.08)
prop("cedar",28.74,28.48,34.1,28.9,1.98)
# S08, S13-16, T59: narrow dark handrail, bronze foot, red inner slats.
for a,c in bridges:
    for x in (a,c):
        n={7:12,29:8,53:14}[a]
        for i in range(n):
            z=20.8+(i+.5)*5.4/n
            if x==29 and 21.12<z<22.77:
                continue
            box("red",x-.058,z-.053,x+.058,z+.053,.236,1.017)
# S02, T55-57: a mineral-darkened basin at the old bath.
box("cedar",8.16,31.94,10.64,34.78,1.595,1.72)
box("stream",8.35,32.13,10.45,34.59,1.72,1.738)
for a,b,c,d in [(8.16,31.94,10.64,32.13),(8.16,34.59,10.64,34.78),
                (8.16,32.13,8.35,34.59),(10.45,32.13,10.64,34.59)]:
    box("sugi",a,b,c,d,1.72,1.82)
box("cedar",8.24,33.18,8.56,33.55,1.82,2.14)
box("sugi",8.15,33.21,8.94,33.52,2.14,2.23)
box("stream",8.85,33.27,8.91,33.45,1.733,2.14)
# A small lit eave at the bathhouse. Side entrance return is a raised plinth, not a deep right-angle recess.
put("mural",13.4,26.22,1.87,4.35,1.45,S,.105)
put("grille",14.1,19.4,1.72,3.63,1.78,N)
put("grille",10.2,41.65,1.78,3.8,1.9,N)
put("poster",23.4,15.25,1.46,.82,1.23,S,.072)
put("shopglass",24,9.7,1.65,3.75,1.76,E)
put("shelf",33.8,11.72,1.63,3.6,1.8,E)
put(None,13.87,26.22,3.01,3.6,.26,S,.13)
# B reception desk: stepped counter with corner wrapping, register, timber lattice screen.
box("sugi",48.93,35.2,52.24,36.93,1.205,1.298)
put("register",51.37,35.3,.71,.93,.93,S,.04)
box("cedar",49.35,35.56,50.12,36.04,1.298,1.5)
put("screen",56.38,32.45,1.17,1.63,1.52,S)
put("mural",51.16,31.15,2.16,4.4,1.47,N)
put("shelf",48.81,26.2,1.61,3.65,1.8,S)
put("grille",59.19,26.2,1.76,2.81,1.53,S)
put("site_b",60.76,33.07,1.9,1.64,1.64,W,.1)
put("site_a",6.9,38,1.71,1.26,1.26,S,.18)
prop("cedar",46.58,31.15,48.09,33.64,1.45,.12,False)
box("sugi",46.55,31.15,48.13,33.67,1.57,1.66)
# Back service alleys and landmarks.
put("grille",18.93,15.25,1.58,3.43,1.73,S)
put("start_guide",32.41,5.3,1.22,.87,1.3,S,.092)
put("shopglass",42.67,14,1.67,3.93,1.82,S)
put("shade",41.01,35.3,1.68,3.65,1.82,S)
put("shelf",34.12,32.6,1.47,2.45,1.23,N)
put("bridge_guide",31.42,28.48,1.05,3.49,1.73,S)
put("mural",31.44,38.6,1.86,4.36,1.45,S)
for x,z in [(26.1,11.6),(40.5,13.5),(45.6,13.5),(19.5,14.65)]:
    if x==26.1:
        box("cedar",24,z-.18,26.8,z+.18,3.41,3.6)
        lamp(25.4,3.32,z,1.26,.29,17)
    else:
        box("cedar",x-.17,z-2.19,x+.17,z+.65,3.38,3.57)
        lamp(x,3.29,z-.77,.27,1.45,14)
# Covered assembly lantern: line-of-sight baffle reads as an actual town fixture.
roof(31.1,5.3,35.6,7.3,2.1,.61,.27)
put("grille",33.6,7.3,1.08,3.13,1.57,N,.088)
put("screen",34.29,5.3,1.10,1.68,1.5,S,.095)
# Western cut, north road and eastern loading bay are defined with screens.
put("screen",42.08,2.4,1.12,1.87,1.37,S,.08)
put("bathglass",51.8,19.53,1.27,3.14,1.56,S,.088)
put("grille",55.78,19.53,1.35,2.33,1.59,S,.091)
put("grille",22.78,2.7,1.17,3.48,1.72,N)
put("screen",36.85,40.4,1.18,2.07,1.59,S)
put("poster",29.2,34.62,1.1,.88,1.32,E)
put("grille",25.14,44.8,1.21,2.08,1.29,N)
put("grille",47.61,44.6,1.04,2.78,1.44,S)
# S35/46, T36/37: snow that remains at the edge of the swept path; the
# long taper stays well below step height. Keep objectives and stairs clear.
def drift(x,z,length,depth,side,h=.19):
    def wedge(at,L,width,H):
        if side in (N,S):
            end=z+(width if side==N else -width)
            rect=(at-L/2,min(z,end),at+L/2,max(z,end))
            up=S if side==N else N
        else:
            end=x+(width if side==E else -width)
            rect=(min(x,end),at-L/2,max(x,end),at+L/2)
            up=W if side==E else E
        box("crust",*rect,-.016,H,kind="ramp",up=up)
    t=x if side in (N,S) else z
    wedge(t,length,depth*.66,h*.77)
    wedge(t-.17*length,length*.52,depth,h)
    wedge(t+.26*length,length*.27,depth*.86,h*.93)
for x,z,l,d,side in [(17,0,8,1.6,N),(30,0,7,.93,N),(50,0,8,1.68,N),(11,2,3,1.2,E),
                     (21,7,5,1.13,S),(39,9.46,4,1.18,W),(48.1,7,3.6,1.56,S),
                     (1.9,18,3.8,1.74,N),(7.4,12.1,4.4,1.14,N),(9.65,17.93,2.9,1,W),
                     (14,19.4,5.7,.93,N),(23.8,17.95,3.54,1.42,N),(33,18.1,5.32,.84,N),
                     (40.1,18,4.5,1.58,N),(51,16.6,3.6,1.45,N),(63.86,18,3.2,1.44,N),
                     (3,20.65,5.8,1.37,S),(24.1,20.65,4,1.19,S),(62.7,20.65,5,1.73,S),
                     (25,26.36,4.7,1.15,N),(39.8,26.35,5.47,.51,N),(14.78,30.3,2.25,.98,N),
                     (22.75,32.1,5,1.04,N),(25.37,36.4,4.3,1.25,S),(42.81,35.3,4.58,1.12,S),
                     (16.9,41.65,5.3,1.23,N),(11.7,48,3.4,1.27,S),(21,48,6.2,.97,S),
                     (37.3,48,7.4,1.51,S),(48,44.6,2.6,.82,S),(55,44.52,6.5,1.24,W)]:
    drift(x,z,l,d,side)
# S01, S10, S13, S15: snowfield above the street, thin crag silhouettes,
# layers of Japanese fir beyond the last hot-spring inn.
# S01/S10/S13, and T55. A wholly invented long, rounded valley profile,
# instead of a row of identical triangular mountains. Distant walls are
# beyond the playable perimeter, with no passage or climb back into town.
def ridgeline(axis, plane, points, pole=.92, base=3.05):
    for (a,ha),(b,hb) in zip(points,points[1:]):
        assert b > a and min(ha,hb) > base
        region=(a,plane,b,plane+pole) if axis=="x" else (plane,a,plane+pole,b)
        lo, hi = sorted((ha,hb))
        if hi-lo < .035:
            box("ridge",*region,base,hi)
        else:
            box("ridge",*region,base,lo)
            ridge_dir = (E if hb>ha else W) if axis=="x" else (N if hb>ha else S)
            box("ridge",*region,lo,hi,kind="ramp",up=ridge_dir)
        # A thin strip on the crest carries the row of tiny far trees (twigs
        # of yk_crest), so the skyline reads as forest instead of a ruler line.
        at = (lambda p,h,q: (p,h,q)) if axis=="x" else (lambda p,h,q: (q,h,p))
        a, b = a+.01*(a==points[0][0]), b-.01*(b==points[-1][0])
        with m.dressing():
            m.convex("yk_crest",[at(p,h+up,q) for up in (-.02,.05) for q in (plane-.02,plane+pole+.02) for p,h in ((a,ha),(b,hb))],
                     [(0,1,3,2),(4,5,7,6),(0,1,5,4),(2,3,7,6),(0,2,6,4),(1,3,7,5)])

# Different axis/spacing/profiles prevent the blue mass from looking like
# interchangeable peaks. Strings of shallow point-to-point ramps and lower
# near-side brush silhouettes only; finite scene bounds retained.
# Keep the extent snapped to quarter metres: the Nav sampling grid
# is relative to the bounds of the complete scene, including decor.
ridgeline("x",55.8,[
    (-8,7.1),(-1,8.4),(5,10.7),(9.4,11.6),(14.8,11.3),(20,10.5),
    (24.2,11.6),(28.6,13.3),(32,14.5),(35.6,14.9),(39.5,14.3),(44,12.7),
    (49,11.5),(54,12.6),(59.5,14.0),(63.2,14.4),(67,13.7),(72.5,11.7),(76,10.2)])
ridgeline("x",-9.25,[
    (-8,6.1),(-.6,8.1),(6.2,8.9),(12,10.0),(17.1,9.6),(21.3,8.7),
    (26.8,9.2),(31.2,10.8),(35.9,11.5),(40.5,11.2),(46.4,9.9),
    (52,8.0),(57.2,8.9),(64.7,10.3),(70.5,10.1),(76,9.0)])
ridgeline("z",-8.5,[
    (-8,7.1),(-2,8.2),(3.2,10.8),(9.6,12.0),(15.2,11.1),(20.8,9.9),
    (25.0,10.2),(29.7,11.2),(34.0,12.8),(38.3,13.0),(43.3,12.2),
    (47.7,11.4),(52.8,10.3),(56.6,8.2)])
ridgeline("z",73.2,[
    (-8,8.1),(-2.2,9.2),(2,10.8),(6.5,11.2),(11.6,10.5),
    (18.3,8.6),(23.6,9.9),(29.8,11.45),(35.7,12.3),(41.3,11.6),
    (47.2,10.0),(51.5,9.6),(56.6,8.7)])

# A conifer behind the walls: lapped skirts of drooping, snow-laden boughs.
# The needles and the ragged outline come from the twigs of yk_fir.
def fir(x,z,h,scale):
    rng = Random(f"{x} {z}")
    m.cone("yk_sugi",(x,2.43,z),(x,h-1.2*scale,z),.17,.08,7,rng.random()*360)
    low, tall, count = h-3.75*scale, 3.98*scale, 5
    for i in range(count):
        part = i/count
        y = low+tall*part**.94
        r = (1.18*(1-part)**.92*rng.uniform(.92,1.08)+.07)*scale
        high = tall/count*(1.75 if i<count-1 else 1.0)
        dx, dz = (rng.uniform(-.05,.05)*scale*(1-part) for _ in "xz")
        m.cone("yk_fir",(x+dx,y,z+dz),(x+dx*.4,y+high,z+dz*.4),r,r*.2 if i<count-1 else .02,8 if i<4 else 6,rng.random()*360)
for tree in [(9.4,50,10.4,1.73),(14.7,51.7,8.3,1.37),(18,50,10,1.58),
             (32.7,50.2,9.02,1.4),(43.8,51,8.65,1.2),(46.6,50.12,10.37,1.55),
             (49.8,51.3,8.4,1.22),(50,-2,10.8,1.75),(52.94,-2.3,8.1,1.39),
             (10.2,-2.37,10.4,1.61),(25.84,-1.91,8.45,1.35)]:
    fir(*tree)

# Street graphics are separate from repeating plaster, wood and metal.
put("shop",44.5,7,3.74,2.27,1.14,S,.80)
put("poster",12.64,16.1,1.55,.95,1.43,S,.055)
put("site_a",12.8,16.1,2.8,.88,.88,S,.066)
put("site_b",54.4,14.45,1.94,1.12,1.12,E)
for x,z,side in [(28.56,9.53,S),(23.3,6.93,S),(32.4,43.47,N),(41.2,42.07,N)]:
    put("lantern",x,z,2.26,.48,.77,side,.38,"red")

# Flush inlay: indices match both sites. At least 0.50 m between a playable
# boundary and adjacent furniture, including both faces of the front desk.
def trim(a,b,c,d,y,mat):
    for x0,z0,x1,z1 in [(a,b,c,b+.082),(a,d-.082,c,d),
                        (a,b+.082,a+.082,d-.082),(c-.082,b+.082,c,d-.082)]:
        box(mat,x0,z0,x1,z1,y-.016,y+.006)
trim(11.17,31.05,14.98,37.12,.065,"copper")
trim(51.13,31.79,54.94,34.72,.12,"plaster")

# S13-16, T41: individual box lanterns. Fine differences in snow load,
# casing and colour distinguish the three bridges at the same silhouette.
def bridge_lamp(x,z):
    box("copper",x-.16,z-.16,x+.16,z+.16,1.58,1.66)
    box("plaster",x-.143,z-.143,x+.143,z+.143,1.66,1.973)
    for dx,dz in [(-.14,-.14),(.14,.14)]:
        box("sugi",x+dx-.018,z+dz-.018,x+dx+.018,z+dz+.018,1.66,2.06)
    box("sugi",x-.23,z-.23,x+.23,z+.23,2.06,2.14)
    box("snow",x-.215,z-.21,x+.215,z+.21,2.14,2.22)
    lamp(x,2.0,z,.31,.32,10)
for x,z in [(7,20.8),(14,20.8),(29,26.2),(36,26.2),(53,26.2),(60,26.2)]:
    bridge_lamp(x,z)
# Hand-set timber sills, bronze scuppers and continuous tall timber pilasters.
def pipe(x,z,h):
    m.cylinder("yk_copper",(x,.08,z),(x,h,z),.063,8)
    for y in [.39,2.48]:
        m.cylinder("yk_sugi",(x,y,z),(x,y+.084,z),.081,8)
for x,z,h in [(15.21,6.8,3.07),(24.19,7.36,3.34),(37.97,18.19,2.87),
              (5.95,36.64,3.03),(15.53,37.8,2.93),(60.71,27.14,3.79),
              (10.22,38.53,2.98),(54.81,42.03,2.95),(39.22,6.8,2.96)]:
    pipe(x,z,h)
# High clerestory at street ends, pine-coloured louvre inserts at the boiler house.
for x,z,w,side in [(19.44,12.5,3.81,N),(43.05,11.4,3.5,N),(21.06,27.9,3.74,S),
                    (32.4,18.1,3.61,N),(26,36.4,3.02,S),(22.52,36.4,3.02,S)]:
    put("grille",x,z,2.03,w,1.68,side,.113)
# B entry fascia. Narrow copper window ledge, ends under the inn's panels.
box("cedar",46.54,25.84,60.85,26.19,4.39,4.60)
for x in (47.01,50.90,53.24,57.89,60.56):
    box("sugi",x-.107,25.988,x+.107,26.23,.08,4.39)
# Paired lobby beams run into the cross-ties; a fretwork finish and a repair
# panel on the eastern wall flatten the visual boundary with the street.
for x in [49.4,52.7,54.95,58.4]:
    box("cedar",x-.083,26.35,x+.083,39.45,4.23,4.48)
box("copper",46.68,31.19,47.99,33.59,1.66,1.72)
put("screen",48.09,32.37,.86,1.61,1.29,E)
put("screen",46.58,32.37,.86,1.61,1.29,W)
# Snow marks rising up short retaining walls. The triangular sloping
# surfaces stay above the ground plane and below step height.
for x,z,l,d,side in [(27.3,48,4.4,1.67,S),(13.8,41.65,3.4,.77,N),
                     (8.4,26.36,3.2,.9,N),(62,26.36,3.8,1.03,N),
                     (24,10.2,3.09,1.02,E),(39,15.35,2.75,1.35,W),
                     (50,10,2.6,1.2,E),(45.2,18,3.3,1.37,N)]:
    drift(x,z,l,d,side,.135)

# T30–35: small rain-skirts, variegated alleys, the gable of the bath
# showing above the bridge. Keep each alley face nearly flush to its wall.
for x,z,w,side in [(42.02,31,9.08,N),(42.3,35.3,8.6,S),(19.5,12.5,9,N),
                   (44.5,11.4,11,N),(24.25,36.4,8.5,S),(63.45,26.2,5.1,S),
                   (2.85,26,5.7,S),(49,37.37,3.72,E)]:
    put(None,x,z,.33,w,.66,side,.029,"stone")
    put(None,x,z,.683,w,.047,side,.047,"copper")
    put(None,x,z,2.95,w,.19,side,.064,"sugi")
for x,z,side in [(38.1,31,N),(41.09,31,N),(46.21,31,N),(38.36,35.3,S),
                 (43.01,35.3,S),(46.24,35.3,S),(61.32,26.2,S),(65.46,26.2,S),
                 (.36,26,S),(4.99,26,S),(15.33,12.5,N),(23.73,12.5,N),
                 (39.39,11.4,N),(49.73,11.4,N),(27.9,36.4,S),(49,38.87,E)]:
    put(None,x,z,1.765,.137,2.139,side,.046,"cedar")
for mat,x,z,y,w,h,side in [("shade",63.38,26.2,4.63,3.94,1.84,S),
                           ("grille",63.39,26.2,1.73,3.69,1.82,S),
                           ("bathglass",2.7,26,1.8,3.63,1.81,S),
                           ("shoji",2.69,26,4.78,3.82,1.79,S),
                           ("shade",39.59,31,1.78,2.56,1.28,N),
                           ("grille",43.63,31,2.06,3.26,1.38,N),
                           ("screen",44.61,35.3,1.75,1.97,1.61,S),
                           ("shade",15,41.65,1.73,1.32,.72,N)]:
    put(mat,x,z,y,w,h,side,.064)
put("poster",49,37.74,1.83,.94,1.41,E,.047)
put("screen",16.52,12.5,1.76,1.87,1.62,N,.058)
put("screen",48.03,11.4,1.66,2.07,1.74,N,.066)
put(None,2.72,26,5.85,4.05,.12,S,.426,"copper")
lamp(2.73,5.71,25.756,1.7,.22,20)
for x in [1.73,3.62]:
    put(None,x,26,4.81,.072,1.955,S,.095,"sugi")
# Wall-side shoe storage and inspection board at the back of reception.
put("shelf",59.61,38.9,1.68,2.03,1.02,S,.066)
put(None,59.63,38.9,1.12,2.14,.075,S,.14,"sugi")


# S13, T59: the central bridge carries the pass office on a stone
# cantilever. Its western face closes the small gap over the stream.
prop("sugi",25.36,21.12,34.04,22.77,2.46,0,False)
roof(25.36,21.12,34.04,22.77,2.46,.62,.46)
put("screen",27.24,21.12,1.61,1.67,1.39,S,.067)
put("center",30.92,21.12,1.44,2.52,1.40,S,.085)
put("shopglass",31.05,22.77,1.47,2.89,1.31,N,.08)
put(None,31.05,22.77,.784,3.15,.05,N,.145,"cedar")
lamp(30.91,2.366,20.823,.73,.21,20)
lamp(31.15,2.369,23.06,.51,.21,13)
# The pass office's west foot is cantilevered above the brook.
box("stone",25.4,21.13,29.02,22.76,-.41,-.005)
box("cedar",25.73,21.37,26.05,22.53,-1.47,-.41)
for x in [29.36,33.78]:
    put(None,x,21.12,1.195,.115,2.39,S,.092,"cedar")
put("screen",34.04,21.95,1.41,1.29,1.14,E,.052)

# Localised pools of light where the cleared path joins the snowbank.
# These four fixtures sit under small exterior hoods, not floating in space.
for x,z,w in [(1.1,18,1.53),(65.04,18,1.59),(15.18,19.4,1.42)]:
    put(None,x,z,2.934,w,.128,N,.75,"copper")
    put(None,x,z,3.039,w-.05,.082,N,.694,"snow")
    lamp(x,2.783,z+.47,.57,.24,17)
lamp(22.92,2.88,42.97,.55,.29,12)
put(None,34.1,40.76,2.94,1.32,.13,E,.57,"copper")
lamp(34.46,2.782,40.76,.24,.42,14)
# Timber crooks interrupt otherwise broad plaster in the two cul-de-sacs.
put("grille",3.05,18,1.62,3.14,1.55,N,.053)
put("grille",63.91,18,1.71,3.33,1.64,N,.057)
put("poster",.89,18,1.51,.77,1.15,N,.065)
put(None,42.64,31,3.66,4.55,.11,N,.09,"cedar")

data = dict(
    sun=dict(direction=[-.61,.28,.61],color=[2.23,1.47,.89]),
    sky=dict(horizon=[.48,.71,1.25],zenith=[.068,.165,.54],glow=[.84,.52,.29],snow=.7),
    steam=[dict(min=[8.2,1.74,32],max=[10.6,3.8,34.7],haze=.10)],  # 湯槽
    wear=.5,
    areas=[dict(name="valley",min=[-.15,-1.45,-.15],max=[66.15,13,48.15]),
           dict(name="skyline",min=[-9,2.7,-9.6],max=[76.2,18,57])],
    spawns=dict(attack=[dict(at=[x,0,z],yaw=y) for x,z,y in
                        [(33,2.5,53),(30.6,3,-38),(35.4,3,40),(28.7,2,-60),(37.3,2,60)]],
                defend=[dict(at=[x,0,z],yaw=y) for x,z,y in
                        [(34,46,146),(27.9,46,-117),(39.1,45.4,122),(23,44.9,-128),(42.8,44.4,125)]]),
    sites=[dict(name="A",min=[11.17,.04,31.05],max=[14.98,2,37.12]),
           dict(name="B",min=[51.13,.09,31.79],max=[54.94,2.1,34.72])],
    solids=solids)
hand = dict(levels=[dict(floor=floor,cut=cuts,boxes=props)],stairs=steps)
(HERE.parent/"minimaps").mkdir(exist_ok=True)
(HERE.parent/"minimaps/yukibi.json").write_text(json.dumps(hand,indent=2)+"\n")
for key, value in data.items():
    setattr(m,key,value)
m.write()
# Native drafting helper: only include architecture intersecting street level.
m.solids=[s.copy() for s in m.solids if s.get("min",[0,0,0])[1] < 2.5]
for item in m.solids:
    if item["material"] == "yk_sleet" and item["max"][1] == 0:
        item["min"] = [item["min"][0],-.5,item["min"][2]]
m.route("attack", [(28.7,2),(26,4),(12.3,4.5),(12.2,12.9),(8.14,14.2),(8.14,20.4),(8.9,31),(11.8,31.3),(12,33.8)])
m.route("attack", [(35.4,3),(36.51,4.57),(36.46,12.5),(35,14.82),(28.7,14.9),(28.7,19),(30.01,19.73),(34.75,19.77),(34.89,23.72), (33.29,25.66),(31.21,27.39),(27.78,27.4),(27.78,31.45),(26.44,31.53),(26.4,33.7),(12.5,33.7)])
m.route("attack", [(35.4,3),(36.51,4.57),(36.46,12.5),(35,14.82),(28.7,14.9),(28.7,19),(30.01,19.73),(34.75,19.77),(34.89,23.72), (35.08,25.59),(35.04,27.37),(36.51,27.52),(36.52,33.52),(39.21,33.75),(45.55,34.49),(49,34.48),(53.04,33.6)])
m.route("attack", [(37.3,2),(39,1.5),(46,1.5),(52,5.8),(54.3,8.5),(56.2,9.7),(59,14),(59,20),(55.5,25),(55.2,30),(53,33.6)])
m.route("defend", [(23,44.9),(17.6,45.2),(16.9,43.5),(16.9,38.8),(16.61,37.31),(14.8,37.21),(12,34)])
m.route("defend", [(42.8,44.4),(44.6,43.2),(50.5,41.6),(53.48,37.48),(53.48,34)])
for text,x,z in [("共同浴場",10.6,39.6),("川音旅館",50.1,28.8),("湯櫓",34,16.7),("仲見世",19.5,10),("裏坂 +1m",52.2,14.6)]:
    m.note(text,x,z)
(HERE.parents[2]/"docs").mkdir(exist_ok=True)
m.plan([("雪灯  Yukibi  /  路地と三つの橋",0.)],scale=15)
