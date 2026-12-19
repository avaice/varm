#!/usr/bin/env python3
"""雪灯 / Generate all original PNGs. Dependencies: numpy, scipy, Pillow,
Noto Serif CJK + Noto Sans CJK (JP index 0; use NOTO_CJK_DIR to locate
the .ttc files when not in /usr/share/fonts/opentype/noto). The master
materials.json is not rewritten. Use --manifest to print the yk_* entries.
"""
import os
from pathlib import Path
from tempfile import TemporaryDirectory
import shutil, sys, json
from PIL import Image

def stone_and_timber(D):
    from pathlib import Path
    import numpy as np
    from scipy.ndimage import gaussian_filter
    from PIL import Image
    import json


    rng=np.random.default_rng(381291)
    res=Y=X=None
    mat={}
    def field(size):
        nonlocal res,Y,X
        res=size
        Y,X=np.mgrid[:size,:size]/size
    def noise(n,k=None):
        m=gaussian_filter(rng.normal(size=(res,res)),[n,k if k!=None else n],mode="wrap")
        return (m-m.mean())/m.std()
    def rgb(col,g):
        return np.array(col)+g[...,None]
    def save(tag,meters,bump,p):
        tag='yk_'+tag
        mat[tag]=dict(size=res,meters=meters,bump=bump)
        Image.fromarray(np.uint8(np.clip(p,0,255))).save(D/(tag+'.png'),compress_level=7)

    field(512)
    # S35, S46, T30–35. Wet slabs: mixed lengths, crushed aggregate, new mortar and small beads of melt.
    def masonry(tag,n,m,colors,scale,shade):
        dx = X + noise(6)*.0011 + noise(1)*.0006
        dy = Y + noise(9)*.001 + noise(0)*.00042
        a,b=dx*m+np.floor(dy*n)*.5,dy*n
        seam=np.minimum(np.abs((a+.5)%1-.5)/m,np.abs((b+.5)%1-.5)/n)
        gr=rng.uniform(-1,1,size=(n,m))[np.floor(b).astype(int)%n,np.floor(a).astype(int)%m]
        patina=np.clip(noise(17)+noise(2)*.2-.45,0,1)
        l=gr*10+noise(0)*5+noise(2)*3+noise(9)*4-patina*11
        l+= np.where(seam<.0026,-shade,np.where(seam<.005,13,0))
        p=rgb(colors,l)+patina[...,None]*[-1,6,10]
        save(tag,scale,1.35,p)
    # Nominal 400 × 800 mm; match neighbouring courses across the wrap.
    masonry('pave',12,6,[113,119,125],4.8,29)
    masonry('stone',8,4,[99,103,109],3.5,35)
    masonry('bathstone',8,8,[137,151,148],3.2,21)
    s=noise(13)*6+noise(3)*3+noise(.7)*3+noise(0)*3
    save('snow',3.6,1.15,rgb([220,231,240],s)-np.maximum(-noise(44),0)[...,None]*[11,6,3])
    surf=noise(1.5,13)*4+noise(4,30)*7+noise(23)*5
    glint=np.maximum(noise(1.5,8)-1.1,0)*42
    save('stream',4.5,.75,rgb([56,99,119],surf+glint))
    # S35 S46 T58: melt residue. Compound period of two running-bond courses
    # of blocks. Individual grains gather first along damp mortar, then collect
    # in a wind-shaped fringe; the darkest part of the melt halo is at its edge.
    field(1024)
    rng_state=rng.bit_generator.state
    rng=np.random.default_rng(76743)
    slabs = np.tile(np.asarray(Image.open(D/"yk_pave.png"), dtype=float),(2,2,1))
    sleet = noise(40,24)*.75 + noise(9,15)*.26 + noise(3)*.17 + noise(.42)*.14
    wet = np.minimum(1,np.maximum(0,(sleet-.12)*1.14))
    ice = np.minimum(1,np.maximum(0,(sleet-.72)*2.17))
    cold = np.minimum(1,np.maximum(0,(sleet-.43)*1.68))
    slabs = slabs * (1 - wet[...,None]*np.array([.22,.18,.11]))
    slabs = slabs + cold[...,None]*np.array([18.,24.,31.])
    fine=rgb([200.,218.,229.],noise(1.2)*4+noise(.1)*6)
    slabs = slabs*(1-ice[...,None]) + fine*ice[...,None]
    save("sleet",9.6,1.08,slabs)
    mat.pop("yk_pave")   # build-only substrate; sleet is the level material.
    rng.bit_generator.state=rng_state

    # T53–60. Tight vertical grain. Individual latewood bands distort round pin knots;
    # each plank has its own hue and radial cut. T55–60. Never transpose the
    # joint lines without transposing the grain as well.
    field(512)
    def wnoise(transverse,along,horizontal):
        return noise(transverse,along) if horizontal else noise(along,transverse)

    def timber(tag,color,scale,m,horz):
        a,b=(Y,X) if horz else (X,Y)
        plank=np.floor(a*m).astype(int)%m
        cross=a*m%1
        density=rng.uniform(-7.5,7.5,m)[plank]
        tint=rng.uniform(-1.,1.,m)[plank]
        # Saw marks, narrow pitch pockets and half-buried knots.
        distortion=wnoise(5,40,horz)*.022
        dark=np.zeros((res,res))
        for i in rng.choice(m,size=(m//3 if m>1 else 0),replace=False):
            dx=(((a-(i+rng.uniform(.33,.67))/m+.5)%1)-.5)*m
            dy=(((b-rng.uniform(.05,.95)+.5)%1)-.5)*m
            rr=dx**2+(.47*dy)**2
            distortion-=dx*.96*np.exp(-rr*14)
            dark+=np.exp(-rr*190)*(30+7*np.sin(rr*470))
            dark+=np.exp(-rr*30)*5*np.cos(120*rr)
        fibre=cross+distortion+wnoise(.83,17,horz)*.012
        figure=np.sin(2*np.pi*(fibre*4+np.sin(fibre*6)*.38+wnoise(3,45,horz)*.05))
        l=density*.91 + figure*3.4 + wnoise(.67,35,horz)*4.5 + noise(.3)*2.8 - dark
        if m>1:
            groove=cross+wnoise(2,14,horz)*.002
            l+=np.where(groove<.032,-30,np.where(groove<.067,9,0))
            l-=np.maximum(0,wnoise(1.5,18,horz)-1.85)*11
        base=rgb(color,l)+tint[...,None]*[2.5,-1.,-3.]
        if tag=="red":
            # The edge of the vermilion finish has raised and dulled with use.
            oxidised=np.maximum(0,wnoise(15,36,False)*.86+wnoise(2,16,False)*.57+noise(.5)*.28-1.58)
            base+=np.minimum(1,oxidised[...,None])*[-47,15,16]
        save(tag,scale,1.23,base)
    for tag,color,scale,m,horz in [('cedar',[115,73,52],2.2,12,False),
                                   ('sugi',[78,63,55],2.8,16,True),
                                   ('deck',[136,99,74],2.2,12,True),
                                   ('red',[156,55,36],2,1,False)]:
        timber(tag,color,scale,m,horz)

    # Lime render. Trowelled edges and isolated aggregate, with a long,
    # vertically streaked thaw stain rather than uniform cloud noise.
    slip=noise(4,16)*.7+noise(18)*.9+noise(1.3)*.21
    drip=noise(56,2)*.38+noise(34,13)*.84+noise(8)*.1+noise(.4)*.13
    lime=noise(.31)*4+noise(3)*2.8+noise(48)*5.8+slip*1.88
    lime-=np.clip((slip-1.45)*19,0,1)*5.2
    lime-=np.clip((noise(.65)-2.57)*2,0,1)*35
    stain=np.clip((drip-.98)*.88,0,1)
    save('plaster',3.25,1,rgb([197,184,159],lime)-stain[...,None]*[25,20,15])

    # Eaves: intermittent pale green blooms around oxidised seams.
    tier=(np.minimum(X,1-X)<.006)
    bloom=np.minimum(1,np.maximum(0,noise(11)*.63+noise(33)*.56+noise(1)*.19-.47))
    save('copper',1.5,.92,rgb([57,68,72],noise(.3)*3+noise(3)*4+noise(15)*4-tier*16)+bloom[...,None]*[1,21,20])
    field(256)
    save('fir',2.1,1,rgb([49,76,75],noise(.4)*5+noise(3)*6+noise(11)*8))
    save('ridge',5.6,.9,rgb([91,115,143],noise(1)*3+noise(6)*5+noise(21)*3))
    # S35, S46, T36. Ploughed road snow differs from roof snow: a slushy,
    # pebbled crust and grit deposited while sweeping out the last of the lane.
    field(512)
    melt=noise(22,30)*.77+noise(11,19)*.34+noise(1.8)*.25+noise(.43)*.34
    gravel=np.clip((noise(.56)-2.16)*.77,0,1)*np.clip(melt+.5,0,1)
    ice=rgb([198,212,225],noise(1.5)*5.3+noise(12)*6+noise(.25)*5)
    ice-=np.clip((melt-.15)*.64,0,1)[...,None]*[42.,44.,49.]
    ice-=gravel[...,None]*[96.,98.,101.]
    save('crust',3.25,1.36,ice)
    (D/'tiles.json').write_text(json.dumps(mat,indent=2)+'\n')


def signs_and_windows(DIR):
    from PIL import Image, ImageDraw, ImageFont, ImageFilter
    import numpy as np, math, random, json
    from pathlib import Path

    rng=np.random.default_rng(7613)
    random.seed(7613)
    fonts=Path(os.environ.get('NOTO_CJK_DIR','/usr/share/fonts/opentype/noto'))
    def F(sz,kind='serif',weight='Regular'):
     return ImageFont.truetype(str(fonts/f'Noto{kind.title()}CJK-{weight}.ttc'), int(sz),index=0)
    out={}
    def canvas(w,h,col,kind='paper'):
     y,x=np.mgrid[0:h,0:w]
     a=rng.normal(0,.8,(h,w))
     if kind=='wood':
      a+=np.sin((x+2*np.sin(y/67))*.13)*3+np.sin((x+3*np.sin(y/38))*.47)*2+rng.normal(0,2,(1,w))
     elif kind=='horizontalwood':
      a+=np.sin((y+2*np.sin(x/67))*.13)*3+np.sin((y+3*np.sin(x/38))*.47)*2+rng.normal(0,2,(h,1))
     elif kind=='cloth':
      a+=1.75*np.sin(x*math.pi/2)+1.55*np.sin(y*math.pi/2)
     elif kind=='lamp':
      a+=24*np.cos((x/(w-1)-.5)*math.pi*.87)-11*(y/h-.45)**2+1.1*np.cos(y*math.pi/4)
     a+=2*np.cos((x/w-.5)*math.pi)+2*np.cos((y/h-.5)*math.pi)
     return Image.fromarray(np.uint8(np.clip(np.array(col)[None,None,:]+a[:,:,None],0,255)))
    def text(dr,p,s,size,c,kind='serif',bold=False,anch='mm',stroke=0):
     dr.text(p,s,font=F(size,kind,'Bold' if bold else 'Regular'),anchor=anch,fill=c,stroke_width=stroke)
    def vert(dr,x,y,s,size,step,c,kind='serif',bold=False):
     for i,k in enumerate(s): text(dr,(x,y+step*i),k,size,c,kind,bold)
    def emit(k,img,sz=256):
     img.resize((sz,sz),Image.Resampling.LANCZOS).save(DIR/f'{k}.png', optimize=True)
     out[k]={'size':sz,'bump':0.0}
    def logo(d,x,y,r,color,stroke):
     for j in [-1,0,1]:
      pts=[(x+j*r*.32+math.sin(t*2.95)*r*.095,y-r*.63+t*r*.77) for t in np.linspace(0,1,24)]
      d.line(pts,fill=color,width=stroke)
     d.arc((x-r*.65,y-r*.12,x+r*.65,y+r*.55),0,180,fill=color,width=stroke)
    ivory=(227,217,189)
    ink=(59,45,35)
    # Reference IDs correspond to maps/yukibi-refs.md. Photos informed the
    # fabrication and weathering only, not art, business names, signs or layout.
    def hardware(d, x, y, r=4, brass=False):
     d.ellipse((x-r,y-r,x+r,y+r),fill=(76,61,45) if brass else (74,78,75))
     d.arc((x-r,y-r,x+r,y+r),190,330,fill=(180,149,101) if brass else (173,173,155),width=1)
     d.line((x-r+1,y+1,x+r-1,y-1),fill=(36,34,32),width=1)
    def worn(a, kind):
     # Rust/grit is local to the bottom edge, fixings and exposed corners,
     # never a shading/lighting gradient. Fork the seed per asset colour.
     arr=np.asarray(a).astype(np.float32).copy()
     h,w=arr.shape[:2]
     y,x=np.mgrid[0:h,0:w]
     rng2=np.random.default_rng(h*7+w*13+int(arr[0,0,0])*31)
     noise=rng2.random((h,w))
     edge=np.minimum.reduce((x,y,w-1-x,h-1-y))
     chips=((noise<.09) & (edge<=2)) | ((noise<.023) & (edge<=5))
     arr[chips]*=0.78
     if kind=='ceramic':
      dam=(noise<.09)&((y>h-14)|(x<4)|(x>w-4))
      arr[dam]*=0.91
     elif kind=='metal':
      color=np.array([95,57,40])
      drips=(np.exp(-((x-17)/1.3)**2)+np.exp(-((x-(w-18))/1.1)**2))*np.exp(-abs(y-h*.85)/26)
      mix=.37*drips*(.35+noise*.65)
      arr=arr*(1-mix[:,:,None])+mix[:,:,None]*color
     elif kind=='wood':
      for xx,yy,sx,sy in [(int(w*.22),int(h*.28),4.0,19.0),(int(w*.72),int(h*.70),2.9,12.0)]:
       r=np.sqrt(((x-xx)/sx)**2+((y-yy)/sy)**2)
       arr*=1-(.13*np.exp(-r*r*.7)+.029*np.cos(16*r)*np.exp(-r*r*.15))[:,:,None]
     return Image.fromarray(np.uint8(np.clip(arr,0,255)))
    # T19, T20, T24: vertical dark engraved cedar and gold cut lettering.
    a=canvas(192,576,(72,44,28),'wood'); d=ImageDraw.Draw(a)
    d.rectangle((0,0,7,575),fill=(51,32,24)); d.rectangle((184,0,191,575),fill=(53,36,27))
    for x in [17,177]: d.line((x,6,x,570),fill=(98,63,37),width=1)
    hardware(d,96,19,4,True);hardware(d,96,554,4,True)
    vert(d,96,111,'川音旅館',73,112,(42,28,22),'serif',True)
    vert(d,95,109,'川音旅館',73,112,(215,174,107),'serif',True)
    d.rectangle((129,496,158,524),outline=(157,84,55),width=2)
    text(d,(143,510),'川',15,(184,92,60),'serif')
    emit('yk_inn',worn(a,'wood'),512)
    # T17, T22: big dark painted 湯名 directly on pale timber; smaller service label.
    a=canvas(600,200,(179,146,105),'horizontalwood');d=ImageDraw.Draw(a)
    for y in (3,197): d.line((0,y,599,y),fill=(95,65,41),width=4)
    for x in (19,580):
     for y in (17,183): hardware(d,x,y,5,True)
    text(d,(52,53),'共同浴場',28,(72,47,32),'serif',True,'lm')
    text(d,(52,117),'雪灯の湯',83,(53,35,28),'serif',True,'lm')
    vert(d,521,64,'日帰り入浴',20,23,(76,53,37),'serif')
    emit('yk_bath',worn(a,'wood'),512)
    # T01, T05, T10: a single dye-resist ゆ, softened folds and edge stitches.
    a=canvas(512,256,(46,65,78),'cloth');d=ImageDraw.Draw(a)
    text(d,(259,128),'ゆ',177,(218,211,183),'serif',True)
    for x in [171,342]:
     d.line((x,18,x-3,254),fill=(27,42,55),width=4)
     d.line((x+3,22,x,252),fill=(74,88,95),width=1)
    d.line((7,11,505,11),fill=(88,100,108),width=1)
    d.line((7,246,505,249),fill=(94,104,110),width=1)
    emit('yk_noren',worn(a,'cloth'),512)
    # VARM objective markers: distinct real fabricated panels, no misleading
    # pretend public pictogram. Metal maintenance plate at A, painted timber at B.
    for label,base in [('a',(58,88,101)),('b',(91,55,38))]:
     a=canvas(256,256,base,'wood' if label=='b' else 'paper');d=ImageDraw.Draw(a)
     d.line((0,3,255,3),fill=(107,116,112) if label=='a' else (114,78,53),width=2)
     d.line((0,250,255,250),fill=(42,46,45) if label=='a' else (51,33,28),width=3)
     for x in (17,238):
      for y in (17,238): hardware(d,x,y,4,label=='b')
     if label=='a':
      text(d,(127,115),'A',149,ivory,'sans',True)
      text(d,(36,218),'浴場　管理区画',18,ivory,'sans',False,'lm')
     else:
      text(d,(128,123),'B',148,(216,178,115),'serif',True)
      text(d,(211,208),' 川音旅館 ',18,(229,197,147),'serif',False,'rm')
     emit('yk_site_'+label,worn(a,'metal' if label=='a' else 'wood'))
    # T04, T25, T26: hand-painted lettering on separate cream-painted boards.
    a=canvas(512,256,(203,189,151),'horizontalwood');d=ImageDraw.Draw(a)
    for y in (4,78,164,248):
     d.line((0,y,511,y),fill=(113,91,60),width=2)
     d.line((0,y+2,511,y+2),fill=(224,209,175),width=1)
    for x in (19,495):
     for y in (26,233): hardware(d,x,y,4,True)
    text(d,(41,44),'おみやげ処',28,(114,61,41),'serif',True,'lm')
    text(d,(39,126),'こまくさ商店',66,(57,48,36),'serif',True,'lm')
    text(d,(42,209),'名物　温泉まんじゅう',24,(99,64,47),'serif',False,'lm')
    emit('yk_shop',worn(a,'wood'),512)
    # Temporary community notice; torn laminate and top-corner fixing tape.
    a=canvas(256,384,(224,214,190));d=ImageDraw.Draw(a)
    d.line((18,29,235,28),fill=(91,80,64),width=1)
    text(d,(22,61),'足湯をご利用の方へ',23,(47,53,49),'sans',True,'lm')
    d.line((22,91,230,90),fill=(91,80,64),width=1)
    for y,s,k in [(119,'雪かきのため',16),(147,'朝９時から開放します。',17),(199,'ご利用時間',16),(230,'９：００〜２０：００',18),(284,'凍結で滑りやすいため',15),(309,'足元にご注意ください。',15),(356,'雪灯温泉管理組合',13)]:
     text(d,(23,y),s,k,(58,59,52),'sans',False,'lm')
    for x,y in [(2,1),(207,3)]:d.polygon([(x,y+8),(x+46,y),(x+49,y+13),(x+4,y+21)],fill=(192,176,129))
    emit('yk_poster',worn(a,'paper'),512)
    # T41, T52: ribbed opaque paper eave lantern in a dark timber frame.
    a=canvas(192,310,(211,144,80),'lamp');d=ImageDraw.Draw(a)
    for y in list(range(25,286,13)):
     d.line((4,y,188,y),fill=(216,155,96),width=1)
    for y in [0,17,283,301]:
     d.rectangle((0,y,192,y+8),fill=(82,51,34))
    vert(d,95,122,'雪灯',66,74,(72,42,32),'serif',True)
    emit('yk_lantern',a)
    # Shoji: soft warmth and asymmetric transmission through paper, wooden mortise joinery.
    for k, warm in [('yk_shoji',True),('yk_shade',False)]:
     w,h=512,256; y,x=np.mgrid[0:h,0:w]
     vals=np.sin(x/81)*.04+.16*np.exp(-((x-353)/180)**2-((y-196)/124)**2)+rng.normal(0,.008,(h,w))
     col=np.array((222,164,100) if warm else (113,117,109))
     a=Image.fromarray(np.uint8(np.clip(col+vals[:,:,None]*np.array((95,81,65)),0,255)))
     d=ImageDraw.Draw(a)
     main=(64,44,30) if warm else (53,47,40)
     lite=(123,82,47) if warm else (78,69,54)
     for xx in [0,18,118,211,252,260,301,394,494,504]:
      thick=12 if xx in [0,18,252,260,494,504] else 5
      d.rectangle((xx,0,xx+thick,h),fill=main)
      d.line((xx+1,0,xx+1,h),fill=lite,width=1)
     for yy in [0,11,72,132,193,241,248]:
      q=12 if yy in [0,11,241,248] else 5
      d.rectangle((0,yy,w,yy+q),fill=main)
      d.line((0,yy+1,w,yy+1),fill=lite,width=1)
     emit(k,a,512)
    # Entry sliding doors: upper rails with vertical closely-spaced cedar lattice, opaque lower boards.
    a=canvas(420,504,(91,64,43),'wood');d=ImageDraw.Draw(a)
    d.rectangle((21,20,399,337),fill=(40,40,37))
    for x in list(range(25,399,20)):
     d.rectangle((x,22,x+6,335),fill=(117,79,49))
     d.line((x+1,23,x+1,333),fill=(152,101,65),width=1)
    for y in [9,152,327,475,493]:
     d.rectangle((13,y,407,y+13),fill=(108,72,48))
     d.line((16,y+1,404,y+1),fill=(156,107,70),width=2)
    for x in [12,202,389]: d.rectangle((x,10,x+16,494),fill=(118,80,53))
    for x in [183,223]: d.rounded_rectangle((x,352,x+11,397),3,fill=(39,38,34),outline=(157,132,91),width=2)
    emit('yk_door',a,512)
    # T31–T35, T38–T40: warmer wood is limited to the joinery, while
    # glass and plaster remain cooler. Neither insert reuses the shoji's grid.
    a=canvas(512,256,(63,58,51),'wood'); d=ImageDraw.Draw(a)
    for x,y,r,s in [(15,18,246,231),(267,18,495,231)]:
     d.rectangle((x,y,r,s),fill=(68,81,82))
     d.rectangle((x+5,y+6,r-5,s-5),outline=(96,108,101),width=2)
     d.line((x,s-12,r,s-12),fill=(93,100,88),width=2)
    d.rectangle((269,122,490,226),fill=(91,110,107))
    for z in [283,355,427]:
     for t in [146,184]:
      d.rectangle((z,t,z+27,t+35),fill=(79,96,93),outline=(121,137,129),width=1)
    d.rectangle((38,39,147,160),fill=(210,198,167))
    text(d,(52,64),'売店',24,(66,53,41),'serif',True,'lm')
    d.line((49,89,139,89),fill=(110,92,66),width=1)
    text(d,(52,114),'営業時間',14,(70,63,52),'sans',False,'lm')
    text(d,(52,139),'10:00–18:00',12,(71,64,52),'sans',False,'lm')
    for x in (0,246,497):d.rectangle((x,0,x+15,255),fill=(81,57,42))
    for y in (0,235):d.rectangle((0,y,511,y+19),fill=(86,65,51))
    emit('yk_shopglass',worn(a,'wood'),512)
    a=canvas(512,256,(114,127,124));d=ImageDraw.Draw(a)
    for y in range(10,249,58):
     for x in range(12,510,80):
      d.rectangle((x,y,min(x+70,505),min(y+49,245)),outline=(77,93,92),width=2)
      d.line((x+3,y+3,min(x+65,502),y+3),fill=(159,167,153),width=1)
      for yy in range(y+6,min(y+48,244),3):
       d.line((x+4,yy,min(x+65,502),yy),fill=(123+(yy%4),139+(yy%4),134+(yy%4)),width=1)
    d.rectangle((0,0,511,255),outline=(72,72,66),width=11);d.rectangle((7,8,503,247),outline=(96,104,95),width=3)
    emit('yk_bathglass',worn(a,'ceramic'),512)
    # Closed stall (T38, T40): recessed narrow vertical laths with pegs and wear.
    a=canvas(512,256,(61,45,35),'wood');d=ImageDraw.Draw(a)
    for x in list(range(14,510,13)):
     d.rectangle((x,7,x+6,250),fill=(119+(x%16),82+(x%11),56+(x%7)))
     d.line((x+1,14,x+1,242),fill=(149,107,69),width=1)
    for y in (12,239):
     d.rectangle((5,y,507,y+10),fill=(104,73,47))
     for xx in (34,124,385,473):hardware(d,xx,y+6,3)
    for x in (4,244,258,495):d.rectangle((x,0,x+13,255),fill=(108,74,50))
    emit('yk_grille',worn(a,'wood'),512)
    # T38–T40, T60: the narrow square screen has fewer real laths than the long stall.
    a=canvas(288,256,(62,45,35),'wood');d=ImageDraw.Draw(a)
    for x in range(20,275,14):
     d.rectangle((x,14,x+6,240),fill=(119+x%14,82+x%9,52+x%6))
     d.line((x+1,17,x+1,237),fill=(145,101,63),width=1)
    for y in (6,242):
     d.rectangle((0,y,287,y+10),fill=(100,68,45))
     for x in (22,135,266):hardware(d,x,y+5,3)
    for x in (0,275):d.rectangle((x,1,x+12,255),fill=(105,71,45))
    emit('yk_screen',worn(a,'wood'))
    # A narrow shop display (T25–T27, T33) with folded towels, soap,
    # and wooden wash basins; frost clings to the lower and outer glass.
    a=canvas(512,256,(64,64,55),'wood');d=ImageDraw.Draw(a)
    for y in (26,134,223):
     d.rectangle((9,y,503,y+9),fill=(144,102,63))
     d.line((9,y,503,y),fill=(178,135,85),width=2)
    for k,x in enumerate((38,120,186,286,364,453)):
     for j in range(4 if k%2 else 3):
      y=112-j*9
      palette=((176,155,117),(156,160,146),(184,173,143),(138,158,150))
      c=palette[(j+k)%len(palette)]
      u=x+j*.5
      d.rounded_rectangle((u-16,y-2,u+24+(k%3)*2,y+6),3,fill=c)
      d.line((u-10,y+5,u+22,y+5),fill=tuple(v-19 for v in c),width=1)
    for k,x in enumerate((55,154,261,391,451)):
     y=174+(k%3)*7
     d.polygon([(x-27,y),(x+27,y),(x+17,y+34),(x-16,y+34)],fill=(150,108,64))
     d.ellipse((x-27,y-5,x+27,y+8),fill=(169,134,86),outline=(202,160,115),width=2)
     d.line((x-19,y+22,x+19,y+22),fill=(92,72,53),width=2)
    for k,x in enumerate((94,218,340,423)):
     d.rectangle((x-11,100,x+11,117),fill=(208,188,140))
     text(d,(x,106),'石鹸',7,(75,60,45),'serif',True)
    a0=np.asarray(a).astype(np.float32)
    y,x=np.mgrid[0:256,0:512]
    f=np.maximum(0,(y-195)/72)*.16+np.exp(-np.minimum(x,511-x)/25)*.22
    f=np.clip(f*rng.uniform(.41,1.42,(256,512)),0,.41)[:,:,None]
    a=Image.fromarray(np.uint8(a0*(1-f)+np.array([162,180,176])*f))
    d=ImageDraw.Draw(a)
    for x in (0,246,496):d.rectangle((x,0,x+15,255),fill=(77,59,45))
    for y in (0,240):d.rectangle((0,y,511,y+15),fill=(79,62,48))
    emit('yk_shelf',worn(a,'wood'),512)
    # Front of the inn reception (T19–T20 carpentry, T31 dark joinery):
    # darker kickboard, flush ash centers and raised vertical muntins.
    a=canvas(384,384,(123,83,51),'wood');d=ImageDraw.Draw(a)
    for x in (8,134,260):
     d.rectangle((x+6,39,x+111,326),fill=(105,69,42),outline=(69,44,30),width=3)
     for xx in range(x+12,x+105,9):
      d.line((xx,45,xx,319),fill=(124+xx%13,81+xx%7,47),width=2)
     d.line((x+10,43,x+105,43),fill=(154,106,64),width=2)
    for x in (0,123,249,371):d.rectangle((x,18,x+13,360),fill=(120,79,50))
    for y,t in [(0,22),(332,22),(366,18)]:d.rectangle((0,y,383,y+t),fill=(75,51,37))
    emit('yk_register',worn(a,'wood'),512)
    # Printed panorama on the public bath's wall, not a real location photo.
    # A cold twilight landscape using abstract irregular ridgelines (A references
    # of low valley ridges/snow light), subtly broken by glazed square wall tiles.
    w,h=768,256
    a=canvas(w,h,(154,179,181)); d=ImageDraw.Draw(a)
    pr=random.Random(89251)
    def ridge(base, wave, coarse, col):
     step=24
     pts=[]
     for x in range(-step,w+step,step):
      val=base+wave*math.sin(x*.011+coarse)+wave*.53*math.cos(x*.027-2*coarse)+pr.uniform(-.4,.4)*wave
      pts.append((x,int(val)))
     d.polygon(pts+[(w,h),(0,h)],fill=col)
     return pts
    ridge(109,33,.7,(116,146,152))
    pts=ridge(140,38,2.4,(96,129,139))
    d.line(pts,fill=(190,200,191),width=3)
    ridge(167,22,1.3,(76,111,119))
    ridge(203,21,1.8,(66,95,106))
    for x in range(0,768,64):d.line((x,0,x,255),fill=(146,157,150),width=1)
    for y in range(0,256,64):d.line((0,y,767,y),fill=(146,157,150),width=1)
    emit('yk_mural',worn(a,'ceramic'),512)
    # S02, T55–57. Mineral staining on just the public bath's stone cistern
    # face. Longer basalt courses near the top and pale calcite tracks beneath
    # the overflow; no lettering, highlight or static water reflection.
    def basin_face():
     from scipy.ndimage import gaussian_filter
     w,h=512,288
     u,v=np.meshgrid(np.linspace(0,1,w),np.linspace(0,1,h))
     local=np.random.default_rng(29902)
     def field(sy,sx):
      n=gaussian_filter(local.normal(size=(h,w)),[sy,sx],mode='reflect')
      return (n-n.mean())/max(n.std(),1e-5)
     d=field(.5,.6)*2.5+field(2,2)*3.5+field(10,16)*3.7
     r=(v+.003*field(2,7))*3
     phase=(u+field(5,1)*.001)*2.15+np.floor(r)*.41
     gx,gy=np.abs((phase+.5)%1-.5),np.abs((r+.5)%1-.5)
     joint=np.minimum(gx/2.15,gy/3)
     d+=np.where(joint<.004,-12,np.where(joint<.009,6,0))+np.floor(r)*-.8
     c=np.array([91.,94.,91.])
     pool=(.20+.72*np.exp(-((u-.55)*2.5)**2))*np.exp(-v*2.9)
     drip=pool*np.maximum(0.,field(35,1)*.45+field(12,3)*.30)
     patina=np.clip(drip,0.,.9)[:,:,None]*[35,27,18]
     mineral=np.maximum(0.,(field(13,2)-1.3)*.5)*np.exp(-((u-.56)*3.7)**2-v*1.7)
     outp=c+d[:,:,None]+patina+mineral[:,:,None]*[41,35,24]
     emit('yk_basin',Image.fromarray(np.uint8(np.clip(outp,0,255))),512)
    basin_face()
    # T17/T22/T48: simple board over the fictional bridge-side pass kiosk.
    # Ebony-stained horizontal cedar, pin holes and two generations of paint.
    a=canvas(432,240,(65,50,37),'horizontalwood');d=ImageDraw.Draw(a)
    d.line((6,8,425,8),fill=(109,82,59),width=2)
    d.line((6,229,425,229),fill=(45,37,30),width=4)
    for x in (16,415):
     for y in (19,214):hardware(d,x,y,4,True)
    text(d,(36,64),'橋詰案内所',28,(208,182,137),'serif',True,'lm')
    text(d,(36,142),'湯めぐり券',67,(228,212,171),'serif',True,'lm')
    d.rectangle((353,176,396,205),outline=(166,88,65),width=2)
    text(d,(375,190),'雪灯',13,(177,97,70),'serif')
    emit('yk_center',worn(a,'wood'),512)
    (DIR/'add.json').write_text(json.dumps(out,indent=2,ensure_ascii=False)+'\n')


# Finish pass: surface observations S03, S08, S13, S16, S35, S46,
# T01, T05, T10, T31–35 and T53–60 (see maps/yukibi-refs.md).
def finish_pass(dest):
    """Japanese winter material finish; all layers generated from scratch or original swatches."""
    import numpy as np
    from scipy.ndimage import gaussian_filter
    from PIL import Image, ImageDraw, ImageFont
    import os
    rng = np.random.default_rng(628125)

    def coords(w, h):
        yy, xx = np.mgrid[:h,:w]
        return xx, yy

    def field(shape, sigma):
        a = gaussian_filter(rng.normal(0, 1, shape), sigma, mode='wrap')
        return a/a.std()

    def old(k):
        return np.array(Image.open(dest/f'yk_{k}.png'), dtype=np.float32)

    def save(k, a, resize=None):
        a = Image.fromarray(np.uint8(np.clip(a+.5, 0, 255))) if not isinstance(a, Image.Image) else a
        if resize is not None:
            a = a.resize(resize, Image.Resampling.LANCZOS)
        a.save(dest/f'yk_{k}.png', optimize=True)

    # A wet road is a mix of struck joints, speckled stone, submerged ice
    # and actual white granules, not a monochrome cloud painted on the slabs.
    orig = old('sleet')
    y, x = np.mgrid[:1024,:1024]/1024
    ss = (1024,1024)
    lum = orig @ [0.30,0.55,0.15]
    snow = np.clip((lum-114)/88,0,1)
    wet = (1-snow)*np.clip(field(ss,(34,65))*.45+.48,0,1)
    stone = (1-snow*.88)*(field(ss,.42)*2 + field(ss,3.7)*2.5)
    gr = np.clip((field(ss,.54)-1.18)*1.30,0,1)
    fringe = np.sin(np.pi*snow)**2
    junction = np.clip((137-lum)/52,0,1)*(1-snow)
    floor = orig + stone[...,None]
    floor += (wet*junction)[...,None]*[-5,-3,1.5]
    floor += (gr*fringe)[...,None]*[9,10,10]
    floor += (snow*(1-snow)*field(ss,7))[...,None]*[4.5,4.7,5]
    floor -= (np.clip(field(ss,.72)-1.5,0,1)*fringe)[...,None]*[7,6,6]
    save('sleet',floor)

    # Uneven and shallow settling on roofs. Larger wind-driven sheets over
    # small compacted crystals, especially on the smoother roof planes.
    snow_orig = old('snow')
    ss=(512,512)
    slopes = np.clip(field(ss,(28,72))*.5+.4,0,1)
    drifts = field(ss,(5,31))*.49 + field(ss,(18,95))*.78
    snowbursts = field(ss,.55)*2.8 + field(ss,2.3)*2
    crust = (snow_orig-[220,231,240])*.47+np.array([220,231,240])
    crust += (drifts*(3.5+3*slopes) + snowbursts)[...,None]
    crust += slopes[...,None]*[1,1.5,2]
    save('snow',crust)

    water_surfaces(dest)

    # Bridge boards: staggered, softly eased ends, pre-bored iron pins and
    # grain that bridges the slab without affecting collision or footprint.
    # Deck grain is horizontal in the original material and stays so.
    deck=old('deck')
    xx,yy=coords(512,512)
    u,v=xx/512,yy/512
    plank=np.floor(v*12).astype(int)
    across=v*12%1
    seam_u=(u+(plank%4)*.246)%1
    cut_dist=np.minimum(seam_u,1-seam_u)
    end=(cut_dist<.0045)&(across>.052)&(across<.96)
    shoulder=(cut_dist>=.0045)&(cut_dist<.0081)&(across>.052)&(across<.96)
    deck-=end[...,None]*np.array([24,19,15])
    deck+=shoulder[...,None]*np.array([7,5,2])
    p=np.minimum(abs((seam_u-.031+.5)%1-.5),abs((seam_u-.958+.5)%1-.5))*512
    q=np.minimum(abs(across-.22),abs(across-.76))*512/12
    pin=np.sqrt(p*p+q*q)
    deck-=np.exp(-pin**2/.96)[...,None]*np.array([32,25,19])
    deck+=np.exp(-((pin-1.65)**2)/.25)[...,None]*np.array([4,4,3])
    sheen=np.clip(.42*field((512,512),(5,28))+.58*field((512,512),(18,62))-.42,0,1)
    deck+=sheen[...,None]*np.array([-10,-5,2])
    save('deck',deck)

    # Rails are painted wood, not fresh red plastic: reduce chroma where wet
    # hands polished the surface, leave the deep paint color in recesses.
    red=old('red')
    sheen=np.clip(field((512,512),(33,12))*.57+field((512,512),(14,2))*.45-.13,0,1)
    red+=sheen[...,None]*[-26,-1,3]
    flecks=np.clip((field((512,512),(7,1))-1.6)*.37,0,1)
    red+=flecks[...,None]*[12,9,4]
    save('red',red)

    # Narrow textured bathroom glazing. Pattern glass over a dark interior
    # and cool condensation at the lower rail, not a tiled opaque wall.
    w,h=768,384
    xx,yy=coords(w,h)
    shape=(h,w)
    uneven=field(shape,(14,27))*2.5+field(shape,(23,3))*1.25
    condensation=np.clip((yy/h-.59)*1.8+.11*field(shape,(13,22)),0,1)
    pressed=(np.cos(xx*.75+.5*np.sin(yy*.24))*.50*np.cos(yy*.60)
             +.37*np.sin(xx*.50+yy*.46))*.9
    glazed=np.zeros((h,w,3))+[89,107,110]
    glazed+=(uneven+pressed+field(shape,.37)*1.1)[...,None]
    glazed+=condensation[...,None]*[17,16,15]
    glazed+=np.exp(-((yy/h-.32)/.21)**2)[...,None]*[10,11,10]
    a=Image.fromarray(np.uint8(np.clip(glazed,0,255)))
    d=ImageDraw.Draw(a)
    d.rectangle((0,0,w-1,h-1),outline=(53,48,43),width=12)
    d.rectangle((11,11,w-12,h-12),outline=(91,83,71),width=3)
    d.rectangle((15,15,w-16,h-16),outline=(67,73,69),width=3)
    for x in (196,384,572):
        width=14 if x==384 else 9
        d.rectangle((x-width//2,11,x+width//2,h-12),fill=(64,62,54))
        d.line((x-width//2+1,15,x-width//2+1,h-17),fill=(101,101,88),width=2)
        d.line((x+width//2,15,x+width//2,h-17),fill=(46,46,42),width=1)
    for y in (113,359):
        d.rectangle((12,y,w-13,y+8),fill=(62,62,54))
        d.line((15,y+1,w-16,y+1),fill=(107,106,93),width=2)
    d.line((19,371,w-20,371),fill=(113,101,83),width=2)
    for x in (65,320,453,704):
        d.line((x,373,x+9,373),fill=(48,43,36),width=2)
    save('bathglass',a,(512,512))

    # Cloth construction: two unconnected leaves hang from a sleeve. The
    # dye-resist name sits across both leaves, separate from fine sewing.
    w,h=768,384
    xx,yy=coords(w,h)
    U,V=xx/w,yy/h
    fold=np.cos((U*2%1-.50)*2*np.pi)*4.2 + np.cos(6*np.pi*U+.68*V)*3
    weave=np.cos(xx*np.pi*.50)*1.4+np.cos(yy*np.pi*.50)*1.1
    hem = 370+np.cos(2*np.pi*(U*2%1+.02))*3 + 2*np.sin(3*np.pi*U)
    clothn = fold + weave + field((h,w),(5,1))*1.22
    cloth = np.zeros((h,w,3))+[39,57,71]+clothn[...,None]
    window = (xx > 6)&(xx < 761)&(yy < hem)&((yy < 36)|(abs(xx-384)>3.3+2.1*V))
    fontdir = os.environ.get('NOTO_CJK_DIR','/usr/share/fonts/opentype/noto')
    logo=Image.new('L',(w,h))
    p=ImageDraw.Draw(logo)
    f=ImageFont.truetype(fontdir+'/NotoSerifCJK-Bold.ttc',264,index=0)
    p.text((385,191),'ゆ',font=f,fill=255,anchor='mm')
    dye=np.asarray(logo)/255
    cloth=cloth*(1-dye[...,None])+([211,199,174]+clothn[...,None]*.82)*dye[...,None]
    cloth+=(np.exp(-((yy-16)/1.3)**2)*6-np.exp(-((yy-25)/2.1)**2)*9)[...,None]
    tail=hem-yy
    stitch=(abs(tail-12)<.86)&(xx%7<3)
    cloth+=stitch[...,None]*[8,10,12]
    cloth-=((tail>0)&(tail<2))[...,None]*[8,8,8]
    bg=np.zeros_like(cloth)+[29,25,24]
    panel=Image.fromarray(np.uint8(np.clip(np.where(window[...,None],cloth,bg),0,255)))
    for i in range(2):
        cut=panel.crop((i*w//2,0,(i+1)*w//2,h))
        save(f'noren_{i}',cut,(256,256))

    # Mineral scale on the exposed end wall of the bath's catch basin:
    # cold dark splash zones behind warm, bone-coloured calcium deposits.
    basin=old("basin")
    w=h=512
    xx,yy=coords(w,h)
    U,V=xx/w,yy/h
    channels = np.zeros((h,w))
    damp = np.zeros((h,w))
    for center,width,strength in [(0.19,.015,.42),(.50,.022,.77),(.77,.012,.47),(.58,.007,.39)]:
        skew=center+np.sin(V*4.3+center*8.7)*.017+np.sin(V*20)*.003
        reach=np.clip((.77-V)*1.20,0,1)
        damp+=np.exp(-((U-skew)/(.066+width*V))**2)*reach*strength
        channels+=np.exp(-((U-skew)/(width*(.8+1.4*V)))**2)*reach*strength
    joint=np.clip((field((h,w),(4,4))+.56)*.8,.07,1)
    basin-=np.clip(damp,0,.70)[...,None]*[25,24,20]
    basin+=(channels*joint)[...,None]*[82,71,51]
    basin+=np.exp(-((V-.051)/.027)**2)[...,None]*[15,14,10]
    # Weathering only: no brass ownership plaque on the public basin.
    save("basin",basin)

    roof_surface(dest, dest)

    # Lye-washed lime at eye level, with trowel bite and mineral specks.
    plaster=old('plaster')
    v=field(ss,(12,35)); p=field(ss,(40,5))
    scrape=np.clip(.67*v+.3*field(ss,(2,9))-.35,0,1)
    mottling = (v*2.4 + field(ss,.5)*1.55 + field(ss,2.1)*1.25)
    damp=np.clip(.76*p+.36*field(ss,(35,2))-.55,0,1)
    subtle=np.clip(field(ss,.37)-1.15,0,1)*scrape
    plaster+=mottling[...,None]
    plaster-=damp[...,None]*[11,9,7]
    plaster+=scrape[...,None]*[4,4,3]
    plaster-=subtle[...,None]*[5,4,3]
    save('plaster',plaster)
    # Ryokan doorway: separately sewn dark kaki-dyed leaves and a hand-made
    # river crest. The bath's indigo ゆ is not repeated at a different venue.
    ww,hh=768,384
    xx,yy=coords(ww,hh)
    U,V=xx/ww,yy/hh
    weave = np.cos(xx*np.pi*.50)*1.4 + np.cos(yy*np.pi*.50)*1.15
    fold=np.cos((U*2%1-.5)*2*np.pi)*4.6+np.cos(6*np.pi*U+.55*V)*2.8
    hem=366+np.cos((U*2%1+.03)*2*np.pi)*2.8+2*np.sin(4*np.pi*U)
    grain=fold+weave+field((hh,ww),(4,1))*1.35
    fab=np.zeros((hh,ww,3))+[82,49,43]+grain[...,None]
    logo=Image.new('L',(ww,hh))
    d=ImageDraw.Draw(logo)
    # Two parallel bends of the stream, in an open ring.
    d.arc((321,66,447,192),15,344,fill=251,width=7)
    for offset in (-18,2,20):
        d.line([(x,round(129+offset+8*np.sin((x-339)/13))) for x in range(338,430)],
               fill=248,width=6)
    f=ImageFont.truetype(fontdir+'/NotoSerifCJK-Bold.ttc',57,index=0)
    d.text((380,256),'川 音 旅 館',font=f,fill=255,anchor='mm')
    dye=np.asarray(logo)/255
    fab=fab*(1-dye[...,None])+([215,203,174]+grain[...,None]*.74)*dye[...,None]
    fab+=(np.exp(-((yy-17)/1.5)**2)*7-np.exp(-((yy-27)/2.2)**2)*7)[...,None]
    fab+=(((abs(hem-yy-11)<.83)&(xx%7<3))*5)[...,None]
    dark=np.zeros_like(fab)+[36,27,26]
    mask=(xx>5)&(xx<762)&(yy<hem)&((yy<31)|(abs(xx-384)>3.1+2.3*V))
    ryokan=Image.fromarray(np.uint8(np.clip(np.where(mask[...,None],fab,dark),0,255)))
    for i in range(2):
        save(f'inn_noren_{i}',ryokan.crop((i*384,0,(i+1)*384,384)),(256,256))

    # Split-face granite on the bank; occasional cross-grain cleavage,
    # coarse grains in cut faces and subtly recessed pointing.
    sc=old('stone')
    ss=(512,512)
    xx,yy=coords(512,512)
    U,V=xx/512,yy/512
    luma=sc @ [.3,.55,.15]
    face=np.clip((luma-74)/21,0,1)
    fine=field(ss,.48)*2.1+np.clip(field(ss,.5)-1.33,0,1)*5.4
    vein=field(ss,(3,23))*.8 + field(ss,(18,8))*.5
    peel=np.clip(field(ss,(.9,5.1))-1.55,0,1)
    gr=face*(fine+vein*1.9-peel*3.6)
    damp=(face*np.clip(field(ss,(26,31))*.60+.15,0,1))
    save('stone',sc+gr[...,None]+damp[...,None]*[-3,1,2])
    return {
        "yk_roofthaw": {"size":512, "meters":3.6, "bump":1.15},
        "yk_inn_noren_0": {"size":256, "bump":0.0},
        "yk_inn_noren_1": {"size":256, "bump":0.0},
    }


def wayfinding(dest):
    from pathlib import Path
    import json, math, os, random, sys
    from PIL import Image, ImageDraw, ImageFont, ImageFilter

    DEF=Path('/usr/share/fonts/opentype/noto')
    FONTDIR=Path(os.environ.get("NOTO_CJK_DIR",str(DEF)))
    NORMAL="NotoSansCJK-Regular.ttc"
    BOLD="NotoSansCJK-Bold.ttc"
    rng=random.Random(3016)
    assets={}
    def font(sz, bold=False):
        return ImageFont.truetype(str(FONTDIR/(BOLD if bold else NORMAL)),sz,index=0)
    def text(d, pos, txt, sz, color, bold=False, anch='mm'):
        d.text(pos,txt,font=font(sz,bold),fill=color,anchor=anch)
    def arrow(d, pixel, size, direction, color):
        x,y=pixel; s=size
        p=[(-.5,-.085),(.14,-.085),(.14,-.29),(.5,0),(.14,.29),(.14,.085),(-.5,.085)]
        d.polygon([(round(x+s*a*direction),round(y+s*b)) for a,b in p],fill=color)
    def paper(w,h,base,scale=1.7):
        arr=[]
        for y in range(h):
            for x in range(w):
                ed=min(x,y,w-1-x,h-1-y)
                v=rng.gauss(0,scale) + 2.0*math.sin(x*.040) + .3*math.sin(y*.013+x*1.3)
                if ed<5 and rng.random()<.22: v-=rng.uniform(3,14)
                arr.append(tuple(round(min(255,max(0,q+v))) for q in base))
        im=Image.new('RGB',(w,h)); im.putdata(arr)
        return im
    def pins(d,p,r=7, light=(159,150,130), dark=(62,59,50)):
        x,y=p
        d.ellipse((x-r,y-r,x+r,y+r),fill=dark)
        d.arc((x-r+1,y-r+1,x+r-1,y+r-1),160,318,fill=light,width=2)
        d.line((x-r*.52,y+r*.35,x+r*.45,y-r*.4),fill=(46,42,36),width=2)
    def save(im,name):
        assets[name]={"size":256,"bump":0.0}
        im.resize((256,256),Image.Resampling.LANCZOS).save(dest/(name+".png"),optimize=True)

    # A pale enamel locality notice in the original vertical plate's dimensions.
    # Keep the largest contrast for the direction and letter, not the title or rules.
    blue=(50,85,99)
    umber=(118,75,49)
    ink=(39,40,41)
    cream=(225,220,195)
    im=paper(400,598,(197,192,168))
    d=ImageDraw.Draw(im)
    d.rectangle((9,9,390,588),outline=(90,94,82),width=3)
    d.rectangle((17,17,383,580),outline=(158,158,133),width=1)
    for x in [26,374]:
        for y in [26,572]: pins(d,(x,y),5)
    text(d,(200,75),"雪灯温泉街",40,ink,True)
    text(d,(200,119),"湯めぐり案内",25,(86,90,79))
    d.line((47,150,353,150),fill=(111,116,104),width=2)
    text(d,(287,224),"A",107,blue,True)
    arrow(d,(107,218),106,-1,blue)
    text(d,(200,305),"共同浴場",40,ink,True)
    d.line((57,350,343,350),fill=(111,116,104),width=2)
    text(d,(107,428),"B",105,umber,True)
    arrow(d,(293,419),106,1,umber)
    text(d,(200,506),"川音旅館",40,ink,True)
    text(d,(200,552),"橋詰案内所",18,(100,99,82))
    save(im,"yk_start_guide")

    # Same physical horizontal grille, unchanged outside the central plaque.
    # Slats retain the base art; a short painted cedar destination strip is
    # part of the new facing material, never an extra prop or a second collider.
    im=Image.open(dest/'yk_grille.png').convert('RGB').resize((768,380),Image.Resampling.LANCZOS)
    d=ImageDraw.Draw(im)
    d.rectangle((110,91,670,276),fill=(65,44,30))
    board=paper(552,171,(138,109,71),2.1)
    b=ImageDraw.Draw(board)
    b.line((3,4,547,4),fill=(171,135,87),width=3)
    b.line((3,168,547,168),fill=(81,55,38),width=4)
    b.rectangle((11,11,540,159),outline=(109,78,51),width=2)
    pins(b,(22,17),4)
    pins(b,(531,17),4)
    b.line((276,16,276,143),fill=(91,69,45),width=2)
    text(b,(173,72),"A",82,cream,True)
    text(b,(378,72),"B",82,cream,True)
    arrow(b,(86,71),80,-1,cream)
    arrow(b,(468,71),80,1,cream)
    text(b,(159,129),"共同浴場",30,(231,213,171),True)
    text(b,(394,129),"川音旅館",30,(231,213,171),True)
    im.paste(board,(114,97))
    save(im,"yk_bridge_guide")
    return assets



def storefront(dest):
    """Komakusa's particular shopfront; design and packaging are fictional."""
    import os
    from pathlib import Path
    import numpy as np
    from PIL import Image, ImageDraw, ImageFont, ImageFilter
    from scipy.ndimage import gaussian_filter
    w,h=832,416
    y,x=np.mgrid[:h,:w]
    rng=np.random.default_rng(13247)
    n=rng.normal(0,1,(h,w))
    long=gaussian_filter(n,(35,2))
    local=gaussian_filter(n,(6,2.0))
    val=(.95*n+2.3*long/long.std()+.65*local/local.std())
    cedar=Image.fromarray(np.uint8(np.clip([94,69,50]+val[...,None],0,255)))
    glasscanvas=Image.new('RGB',(w,h))
    d=ImageDraw.Draw(glasscanvas)
    d.rectangle((12,10,w-10,h-14),fill=(45,50,48))
    d.rectangle((19,21,w-18,351),fill=(61,60,48))
    d.rectangle((26,232,w-23,321),fill=(91,74,54))
    d.rectangle((20,316,w-14,370),fill=(58,46,36))
    d.polygon([(35,243),(818,243),(819,273),(34,270)],fill=(84,63,43))
    d.line((21,249,812,249),fill=(130,102,63),width=3)
    d.rectangle((48,171,354,182),fill=(84,63,43))
    d.line((48,172,353,172),fill=(137,101,61),width=2)
    fs=Path(os.environ.get('NOTO_CJK_DIR','/usr/share/fonts/opentype/noto'))
    def font(sz,bold=False):
        return ImageFont.truetype(str(fs/f'NotoSerifCJK-{"Bold" if bold else "Regular"}.ttc'),sz,index=0)
    def parcel(cx,cy,ww,hh,col,category):
        d.polygon([(cx-ww//2,cy-hh),(cx+ww//2-3,cy-hh-1),(cx+ww//2,cy),(cx-ww//2+1,cy)],fill=col)
        d.line((cx-ww//2+1,cy-hh,cx+ww//2-3,cy-hh-1),fill=tuple(min(255,k+20) for k in col))
        d.line((cx-ww//2+2,cy-3,cx+ww//2-3,cy-3),fill=tuple(max(0,k-11) for k in col))
        d.polygon([(cx-10,cy-hh),(cx+8,cy-hh),(cx+9,cy),(cx-9,cy)],fill=(140,120,84))
        if category==1:
            d.text((cx,cy-hh//2),'湯',fill=(91,60,41),font=font(13),anchor='mm')
    for cx,cy,ww,hh,col,cat in [(73,170,36,32,(150,124,81),1),(113,170,44,37,(118,93,64),0),
          (159,171,41,30,(154,126,83),1),(208,171,50,32,(130,94,68),0),
          (264,171,49,28,(150,123,84),1),(315,171,41,35,(124,103,71),0),
          (459,253,64,35,(136,111,80),1),(531,254,69,40,(125,96,69),0),
          (604,253,66,35,(146,116,81),1),(674,254,64,32,(125,96,67),0)]:
        parcel(cx,cy,ww,hh,col,cat)
    # Lower shelf: shallow black tray and two groups of small steamed buns.
    d.rounded_rectangle((77,267,364,333),4,fill=(49,42,34),outline=(69,55,41),width=3)
    for k,base in enumerate((101,225)):
        for j in range(4):
            cx=base+j*30+int(rng.integers(-1,2)); cy=304+int(rng.integers(-3,3))
            d.ellipse((cx-12,cy-10,cx+13,cy+10),fill=(97+k*10,63+k*14,46+k*9))
            d.ellipse((cx-11,cy-12,cx+12,cy+5),fill=(155+k*9,109+k*8,68+k*9))
            d.arc((cx-9,cy-11,cx+12,cy+4),194,302,fill=(188,142,94),width=1)
    # Glass colour belongs to the whole opening. Condensation occupies the
    # foot of the panes and the cold margins, not white marks on each object.
    glazed=np.array(glasscanvas.filter(ImageFilter.GaussianBlur(.91)),dtype=float)
    condensation=np.clip((y/h-.66)*.86+.089*(local/local.std())+.031*np.cos(x*.028),0,.42)
    reflection=np.exp(-((y-53-.090*x)/53)**2)*.19
    balance=np.clip(condensation+reflection+.07,0,.56)
    glazed=glazed*(1-balance[...,None])+[120,136,134]*balance[...,None]
    glazed+=n[...,None]*.92
    im=Image.fromarray(np.uint8(np.clip(glazed,0,255)))
    d=ImageDraw.Draw(im)
    # Narrow shop paper fixed to the dry side of the glass, away from the
    # merchandise. Main shop title is on the real building sign, not here.
    d.polygon([(432,85),(527,81),(530,208),(435,210)],fill=(178,159,121))
    d.polygon([(432,85),(451,84),(450,92),(431,93)],fill=(154,131,85))
    d.polygon([(510,81),(527,80),(529,88),(511,89)],fill=(155,130,85))
    d.text((480,107),'蒸したて',font=font(17),fill=(75,57,43),anchor='mm')
    d.line((450,122,513,121),fill=(106,73,49),width=1)
    d.text((480,142),'温泉',font=font(20,True),fill=(69,47,35),anchor='mm')
    d.text((480,173),'まんじゅう',font=font(16,True),fill=(69,47,35),anchor='mm')
    d.text((481,194),'こまくさ',font=font(11),fill=(99,75,56),anchor='mm')
    # Frame construction always visible in front of the glass. The right sash
    # sits against the stop; the center line is thicker than the other rails.
    for l,r in ((0,19),(399,423),(813,832)):
        im.paste(cedar.crop((l,0,r,h)),(l,0))
        d=ImageDraw.Draw(im)
        d.line((l+2,4,l+2,h-6),fill=(116,87,61),width=2)
        d.line((r-2,4,r-2,h-6),fill=(52,38,28),width=1)
    for t,b in ((0,18),(361,382),(398,416)):
        im.paste(cedar.crop((0,t,w,b)),(0,t))
        d=ImageDraw.Draw(im)
        d.line((2,t+1,w-4,t+1),fill=(109,83,58),width=2)
        d.line((5,b-3,w-7,b-3),fill=(51,40,29),width=2)
    # The display bay is narrower on the garden-wall side. Crop the excess
    # rather than squeezing stock or lettering, and reinstate the west jamb.
    crop=180
    narrowed=im.crop((crop,0,w,h))
    narrowed.paste(im.crop((0,0,19,h)),(0,0))
    # Return the original frame separately for the untouched neighbouring sash.
    full_frame=im.resize((512,512),Image.Resampling.LANCZOS)
    narrowed.resize((512,512),Image.Resampling.LANCZOS).save(dest/'yk_komakusa_glass.png',optimize=True)
    return {"yk_komakusa_glass":{"size":512,"bump":0.0}}, full_frame



def water_surfaces(dest):
    """Broad cold colour and half-broken glints across the flow. No photo insert."""
    import numpy as np
    from scipy.ndimage import gaussian_filter
    from PIL import Image
    n=512
    yy,xx=np.mgrid[:n,:n]
    u,v=xx/n,yy/n
    r=np.random.default_rng(87262)
    def pulse(sf):
        a=gaussian_filter(r.normal(0,1,(n,n)),sf,mode='wrap')
        return a/a.std()
    tau=2*np.pi
    broad=pulse((32,67))
    wash=pulse((13,38))
    cross=pulse((9,3))
    w1=np.sin(tau*(u*23+v*4)+.7*broad+.64*np.sin(tau*(u+v*3)))
    w2=np.sin(tau*(v*21-u*11)+.75*wash+.52*np.sin(tau*(u*4-v*2)))
    w3=np.sin(tau*(u*40-v*6)+.55*w1+.2*cross)
    minor=pulse((1.0,4.2))
    base=np.zeros((n,n,3))+[51.,87.,107.]
    base+=(3.5*broad+2.3*wash+2.5*w1+1.9*w2+minor*1.40)[...,None]
    # Residual reflections remain along the old flow; the new wave breaks
    # them into gentle transverse glints, rather than laying a grid on top.
    thin=np.clip((w1*.66+w3*.19+.47*cross-.62)*1.02,0,1)
    woven=np.clip(w2*.36+wash*.28+.4,0,1)
    gleam=np.clip((minor-1.55)*.50,0,1)
    base+=(thin*woven)[...,None]*[46,66,79]
    base+=gleam[...,None]*[10,13,16]
    base+=np.clip((.4*broad+.6*w2)-.40,0,1)[...,None]*[-3,4,7]
    target=dest/'yk_stream.png'
    before=np.asarray(Image.open(target),dtype=float)
    Image.fromarray(np.uint8(np.clip(.67*before+.33*base+.5,0,255))).save(target,optimize=True)


def roof_surface(dest, texture_dir):
    """A thinner snow skin with the dark metal kept to coherent shallow seams."""
    from PIL import Image
    import numpy as np
    from scipy.ndimage import gaussian_filter
    n=512
    yy,xx=np.mgrid[:n,:n]
    U,V=xx/n,yy/n
    r=np.random.default_rng(128628)
    def field(s):
        a=gaussian_filter(r.normal(0,1,(n,n)),s,mode='wrap')
        return a/a.std()
    snow=np.asarray(Image.open(texture_dir/'yk_snow.png'),dtype=float)
    seam=np.minimum((U*7)%1,1-(U*7)%1)
    ridge_atten=1.0 - np.clip(seam*4,0,1)
    mass=.68*field((69,27))+.30*field((15,7))+.08*field((2,1))
    mid=np.clip(.43*field((44,69))+.43,0,1)
    above=np.clip((mass-.18)*.44+mid*.10,0,1)
    thin=above*np.power(ridge_atten,1.51)*.45+np.clip((mass-.28)*.23,0,.40)
    metal=(np.zeros((n,n,3))+[120,136,149]+field((89,8))[...,None]*4.2)
    metal+=np.exp(-((seam-.043)/.038)**2)[...,None]*13.2
    metal-=np.exp(-((seam-.087)/.039)**2)[...,None]*5.8
    off=np.clip(.57*mass+.12*field((27,9)),0,1)
    snow=snow+off[...,None]*[-3,-1,1.2]
    out=snow*(1-thin[...,None])+metal*thin[...,None]
    Image.fromarray(np.uint8(np.clip(out+.5,0,255))).save(dest/'yk_roofthaw.png',optimize=True)


def shoji_surfaces(dest):
    """Paper fibres, narrow kumiko and rails for quiet, frosty window light."""
    from PIL import Image, ImageDraw
    from scipy.ndimage import gaussian_filter
    import numpy as np
    w,h=768,384
    y,x=np.mgrid[:h,:w]
    U,V=x/w,y/h
    for warm in (True,False):
        rng=np.random.default_rng(40977 if warm else 49977)
        white=rng.normal(0,1,(h,w))
        def field(sz):
            a=gaussian_filter(rng.normal(0,1,(h,w)),sz,mode='reflect')
            return a/a.std()
        # No painted silhouette on the glass. Transmitted light softens both
        # near the sash and in a few patched-fibre zones on actual paper.
        soft=np.exp(-((U-.67)/.38)**2-((V-.52)/.44)**2)
        string=np.clip(field((.66,6.2))-1.10,0,1)*.9
        pulp=field((4,7))*.80+field((16,18))*1.10+white*.69+string
        b=np.zeros((h,w,3))+([218,166,105] if warm else [112,115,112])
        b+=(soft*(10 if warm else 5.1)+pulp)[...,None]
        b+=np.clip(field((12,9))-.77,0,1)[...,None]*[-1.8,-2.7,-3.1]
        shadow=np.zeros((h,w))
        sashes=[(10,13),(29,5),(124,5),(210,5),(294,5),(374,11),(389,7),(480,5),(566,5),(650,5),(736,5),(748,12)]
        horizontals=[(6,10),(23,6),(88,5),(161,5),(236,5),(309,5),(349,8),(369,10)]
        for cx,half in sashes:
            shadow+=np.exp(-((x-cx)/(half+7))**2)*(1.9 if half>=7 else 1.40)
        for cy,half in horizontals:
            shadow+=np.exp(-((y-cy)/(half+7))**2)*(2.2 if cy>340 else 1.61)
        b-=shadow[...,None]*([7.,6.,4.] if warm else [4.4,4.8,5.1])
        a=Image.fromarray(np.uint8(np.clip(b,0,255)))
        d=ImageDraw.Draw(a)
        low=(61,42,31) if warm else (47,43,38)
        mid=(102,67,42) if warm else (66,59,48)
        high=(138,92,51) if warm else (90,78,61)
        sat=(133,89,52) if warm else (80,71,58)
        for cx,half in sashes:
            c=mid if half>=7 else sat
            d.rectangle((cx-half,0,cx+half,h),fill=low)
            d.rectangle((cx-half+2,0,cx+half-3,h),fill=c)
            d.line((cx-half+2,1,cx-half+2,h-2),fill=high,width=1)
        for cy,half in horizontals:
            c=mid if half>=7 else sat
            d.rectangle((0,cy-half,w,cy+half),fill=low)
            d.rectangle((0,cy-half+2,w,cy+half-2),fill=c)
            d.line((1,cy-half+2,w-2,cy-half+2),fill=high,width=1)
            for cx,half2 in sashes:
                if half2<7:
                    d.line((cx+half2,cy-half+2,cx+half2,cy+half-2),fill=low,width=1)
        for cx in (18,374,390,744):
            for cy in (25,349):
                d.rounded_rectangle((cx-2,cy-3,cx+3,cy+2),radius=1,fill=low)
                d.point((cx-1,cy-1),fill=high)
        # A wooden finger recess is low on each outer door leaf, out of the
        # dominant view. Its small dark silhouette is on the stile, not the paper.
        for cx in (365,397):
            d.rounded_rectangle((cx-3,267,cx+3,300),radius=2,fill=(42,32,27))
            d.line((cx-3,270,cx-3,298),fill=high,width=1)
        a.resize((512,512),Image.Resampling.LANCZOS).save(dest/('yk_shoji.png' if warm else 'yk_shade.png'),optimize=True)


def storefront_back(dest, full_frame):
    """Second sash, viewed further from the shop counter: no repeated notice or stock."""
    import numpy as np
    from PIL import Image, ImageDraw
    from scipy.ndimage import gaussian_filter
    n=768
    h=384
    y,x=np.mgrid[:h,:n]
    rng=np.random.default_rng(40222)
    def field(s):
        a=gaussian_filter(rng.normal(0,1,(h,n)),s,mode='reflect')
        return a/a.std()
    hazed=np.clip((y/h-.52)*1.3+.11*field((12,20)),0,.58)
    broad=np.exp(-((y-80-x*.09)/93)**2)*.14
    value=field((18,34))*1.46+field(.50)*1.09
    b=np.zeros((h,n,3))+[59,57,52]+value[...,None]
    b=(b*(1-broad[...,None])+[87,106,107]*broad[...,None])
    a=Image.fromarray(np.uint8(np.clip(b,0,255)))
    d=ImageDraw.Draw(a)
    d.polygon([(30,16),(230,16),(230,226),(202,230),(31,228)],fill=(116,98,72))
    # A folded piece of plain woven canvas blocks part of the empty glazing.
    for t in range(34,221,8):
        d.line((t,20,t+1,221+((t*41)%8)),fill=(122+t%4,104+t%3,79),width=1)
    d.line((35,226,226,227),fill=(147,122,93),width=2)
    d.rectangle((262,274,734,304),fill=(78,63,48))
    d.line((263,274,733,274),fill=(116,93,68),width=2)
    # Dark hinged parcel box at one end, irregular papers rather than an
    # identical array of goods mirrored from the other sash.
    d.polygon([(537,231),(682,227),(704,243),(702,273),(534,274)],fill=(106,77,55))
    d.polygon([(531,231),(685,226),(704,240),(553,246)],fill=(126,96,65))
    d.rectangle((672,247,682,255),fill=(120,99,67))
    d.polygon([(480,268),(522,261),(527,268),(483,273)],fill=(132,114,90))
    pane=np.asarray(a,dtype=float)
    pane=pane*(1-hazed[...,None])+[112,129,131]*hazed[...,None]
    a=Image.fromarray(np.uint8(np.clip(pane,0,255)))
    # Preserve the main storefront's matching frame thickness and joints.
    e=full_frame.resize((n,h),Image.Resampling.LANCZOS)
    for l,r in ((0,19),(368,392),(751,768)):
        a.paste(e.crop((l,0,r,h)),(l,0))
    for t,b in ((0,16),(333,351),(368,384)):
        a.paste(e.crop((0,t,n,b)),(0,t))
    a.resize((512,512),Image.Resampling.LANCZOS).save(dest/'yk_komakusa_back.png',optimize=True)
    return {"yk_komakusa_back":{"size":512,"bump":0.0}}



def bath_wordmark(destination):
    """One inked name on an aged cedar board. The bath's name is original."""
    import os
    from pathlib import Path
    import numpy as np
    from PIL import Image, ImageDraw, ImageFont, ImageFilter
    from scipy.ndimage import gaussian_filter, map_coordinates
    w,h=960,316
    rng=np.random.default_rng(418907)
    yy,xx=np.mgrid[:h,:w]
    u,v=xx/w,yy/h
    def field(k):
        a=gaussian_filter(rng.normal(0,1,(h,w)),k,mode='reflect')
        return a/a.std()
    # Colour variation follows the growth rings; knots bend them instead of
    # sitting on the surface like painted dots. Slightly darker end grain.
    grain_y=yy+.95*np.sin(xx/84)+4.0*np.sin(xx/218)+2.8*np.sin(u*8+v*2)*(v-.42)
    knotshade=np.zeros((h,w))
    for cx,cy,rx,ry in ((119,246,58,13),(853,255,53,18),(879,69,42,10)):
        dx,dy=(xx-cx)/rx,(yy-cy)/ry
        s=dx*dx+dy*dy
        grain_y+=11*(.8+.3*dx)*dy*np.exp(-s*.66)
        knotshade+=np.exp(-s*3.2)*30+np.exp(-s*.82)*4.1*np.cos(s*10)
    grain=(1.65*np.sin(grain_y*.54+.50*np.sin(u*6.5))+
          1.4*np.sin(grain_y*1.08+.28*np.sin(u*8.7))+2.4*field((.8,25))+
          3.3*field((4,80))+2.2*field((12,150))+rng.normal(0,.82,(h,w)))
    ends=np.exp(-(xx/53)**1.7)+np.exp(-((w-1-xx)/41)**1.7)
    lip=np.exp(-((h-1-yy)/3.8)**2)+.58*np.exp(-(yy/2.7)**2)
    wood=np.zeros((h,w,3))+[171,135,95]+(grain-knotshade)[...,None]
    wood-=ends[...,None]*[14,13,9]+lip[...,None]*[37,28,19]
    wood+=np.exp(-((yy-5)/1.6)**2)[...,None]*[12,9,6]

    # Set the four original characters individually, with the variable size
    # and baseline of a single line of sign writing. Not a website heading
    # with a second label, caption, button or ruled columns.
    fonts=Path(os.environ.get('NOTO_CJK_DIR','/usr/share/fonts/opentype/noto'))
    ink=Image.new('L',(w,h),0)
    for glyph,cx,cy,size,tilt,stroke in [('雪',192,151,211,-1.8,2),('灯',398,157,200,.8,3),('の',559,166,159,-2.9,2),('湯',746,152,216,1.05,2)]:
        stamp=Image.new('L',(270,274),0)
        font=ImageFont.truetype(str(fonts/'NotoSerifCJK-Bold.ttc'),size,index=0)
        draw=ImageDraw.Draw(stamp)
        draw.text((135,135),glyph,font=font,fill=255,stroke_width=stroke,anchor='mm')
        stamp=stamp.rotate(tilt,resample=Image.Resampling.BICUBIC,expand=False)
        ink.paste(255,(round(cx-135),round(cy-137),round(cx+135),round(cy+137)),stamp)
    a=np.asarray(ink,dtype=np.float32)/255
    jitter=field((9,11))*.80+field((2.8,7.4))*.47
    y_jitter=(.75*np.sin(xx/61)+.40*field((7,7)))
    a=map_coordinates(a,[yy+y_jitter,xx+jitter],order=1,mode='nearest')
    bleed=gaussian_filter(a,.78)
    grain_reveal=np.clip((field((.65,13))-1.31)*.043,0,.118)
    density=np.clip(.955*a+.067*bleed,0,1)*(1-grain_reveal)
    c=np.zeros((h,w,3))+[38,28,22]+(grain*0.25)[...,None]
    wood=wood*(1-density[...,None])+c*density[...,None]
    im=Image.fromarray(np.uint8(np.clip(wood,0,255)))
    draw=ImageDraw.Draw(im)
    for cx,cy in ((38,150),(922,162)):
        draw.ellipse((cx-4,cy-4,cx+5,cy+5),fill=(69,51,37))
        draw.arc((cx-3,cy-3,cx+4,cy+4),190,350,fill=(119,96,62),width=1)
        draw.line((cx-2,cy,cx+3,cy+1),fill=(43,35,29),width=1)
    for i in range(3):
        im.crop((i*w//3,0,(i+1)*w//3,h)).resize((256,256),Image.Resampling.LANCZOS).save(destination/f'yk_bath_{i}.png',optimize=True)



def generate(destination):
    registry = {}
    with TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        stone_and_timber(tmp)
        signs_and_windows(tmp)
        for src in (tmp/'tiles.json', tmp/'add.json'):
            for tag, attrs in json.loads(src.read_text()).items():
                pic = tmp/(tag+'.png')
                count = {'yk_shop': 2, 'yk_bath': 3, 'yk_noren': 2, 'yk_mural': 3}.get(tag)
                if not count:
                    shutil.copy(pic,destination)
                    registry[tag] = attrs
                    continue
                with Image.open(pic) as im:
                    for i in range(count):
                        key = f'{tag}_{i}'
                        span = round(i*im.width/count), 0, round((i+1)*im.width/count), im.height
                        im.crop(span).resize((256,256), Image.Resampling.LANCZOS).save(destination/(key+'.png'))
                        registry[key] = {'size':256, 'bump':attrs['bump']}
    registry.update(finish_pass(destination))
    shoji_surfaces(destination)
    registry.update(wayfinding(destination))
    storefront_manifest, full_frame = storefront(destination)
    registry.update(storefront_manifest)
    registry.update(storefront_back(destination, full_frame))
    bath_wordmark(destination)
    return registry


if __name__ == '__main__':
    registry = generate(Path(__file__).resolve().parent)
    if '--manifest' in sys.argv:
        print(json.dumps(registry, indent=2))
