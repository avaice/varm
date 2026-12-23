"""Rebuild Station 3 signage in this directory. Requires Pillow, Noto CJK JP.
Set STATION_FONTS to a directory with NotoSansCJK-{Regular,Bold}.ttc and
NotoSerifCJK-Bold.ttc. Normal gameplay uses only the supplied PNGs.
"""
from PIL import Image,ImageDraw,ImageFont
from pathlib import Path
from functools import lru_cache
import math,random,json,os
out=Path(__file__).resolve().parent
fonts=Path(os.getenv('STATION_FONTS','/usr/share/fonts/opentype/noto'))
materials=json.loads((out/'materials.json').read_text())
paper='#efeee4'; dark='#202e38'; ink='#18212a'; yellow='#f4bd33'
blue='#186090';orange='#de742f';teal='#137864';silver='#a3a7a8'
Z=4  # draw this many times larger, then shrink; coordinates below stay in the original units
@lru_cache(None)
def font(n,style):
    face=['SansCJK-Regular','SansCJK-Bold','SerifCJK-Bold'][style]
    return ImageFont.truetype(str(fonts/f'Noto{face}.ttc'),n*Z)
def panel(w,h,c=paper):
    global im,d,W,H
    W,H=w,h
    im=Image.new('RGB',(w*Z,h*Z),c)
    d=ImageDraw.Draw(im)
def rect(x,y,r,b,c): d.rectangle((x*Z,y*Z,r*Z+Z-1,b*Z+Z-1),fill=c)
def ring(x,y,r,b,c,w):
    for k in range(w):
        for z in range(Z): d.rectangle(((x+k)*Z+z,(y+k)*Z+z,(r-k)*Z+Z-1-z,(b-k)*Z+Z-1-z),outline=c)
def line(pts,c,w):d.line([(x*Z+Z//2,y*Z+Z//2) for x,y in pts],fill=c,width=w*Z,joint='curve')
def poly(pts,c):d.polygon([(x*Z,y*Z) for x,y in pts],fill=c)
def dot(x,y,r,c):d.ellipse(((x-r)*Z,(y-r)*Z,(x+r)*Z+Z-1,(y+r)*Z+Z-1),fill=c)
def txt(s,x,y,n,c=ink,weight=1,align='l',width=None):
    f=font(n,weight)
    a,b,e,g=f.getbbox(s)
    m=Image.new('L',(e-a+2,g-b+2))
    ImageDraw.Draw(m).text((1-a,1-b),s,font=f,fill=255)
    if width and m.width>width*Z:m=m.resize((width*Z,m.height),Image.Resampling.LANCZOS)
    im.paste(c,(round(x*Z-{'l':0,'m':.5,'r':1}[align]*m.width),round(y*Z-m.height/2)),m)
def arrow(x,y,angle,c,size=1):
    co,si=math.cos(angle),math.sin(angle)
    poly([(x+size*(a*co-b*si),y+size*(a*si+b*co)) for a,b in [(-61,-12),(15,-12),(-8,-35),(10,-53),(63,0),(10,53),(-8,35),(15,12),(-61,12)]],c)
def save(key,frame=9):
    for i,c in enumerate([ink,'#7e8586','#b3b7b5','#495153']):
        k=i*frame//4
        ring(k,k,W-k-1,H-k-1,c,frame//4+1)
    size=materials['sv3_'+key]['size']
    im.resize((size,size),Image.Resampling.LANCZOS).save(out/f'sv3_{key}.png')

for key,jp,en,num,c in [('west','浜松方面','for Hamamatsu','1',orange),('east','沼津方面','for Numazu','2',blue)]:
    panel(1024,256)
    rect(9,9,225,247,c)
    txt(num,117,130,205,ink if num=='1' else paper,1,'m')
    txt(jp,266,92,99)
    txt(en,270,193,42,ink,0)
    rect(825,32,987,221,dark)
    txt('A' if num=='1' else 'B',906,130,121,paper,1,'m')
    save(key);save('one' if num=='1' else 'two')

panel(1024,256)
rect(9,9,217,247,orange);rect(807,9,1015,247,blue)
txt('1',113,126,180,ink,1,'m');txt('2',910,126,180,paper,1,'m')
arrow(296,128,math.pi,ink,.88);arrow(727,128,0,ink,.88)
txt('改札口',512,95,91,ink,1,'m');txt('Ticket Gates',512,188,39,ink,0,'m')
save('way')

for key,jp,en,icon in [('north','北口地下街','North Exit / Shopping Arcade','B1'),('south','南口改札','South Ticket Gates','1F'),('pass','南北自由通路','North–South Passage','pass'),('gate','改札口','Ticket Gates','gate'),('ticketoffice','きっぷうりば','Tickets','¥'),('info','総合案内','Information','?'),('staff','駅事務室','Station Office','i'),('wc','お手洗い','Restrooms','wc'),('lift','エレベーター','Elevator','lift')]:
    exit_sign=key in ('north','pass')
    panel(960,256,yellow if exit_sign else paper)
    rect(18,18,238,238,ink if exit_sign else dark)
    if icon=='pass':
        arrow(128,86,-math.pi/2,paper,.8);arrow(128,170,math.pi/2,paper,.8)
    elif icon=='gate':arrow(128,124,-math.pi/4,paper,1.52)
    elif icon=='wc':
        for x,g in [(83,0),(173,1)]:
            dot(x,68,16,paper)
            rect(x-11,93,x+11,160,paper)
            if g:poly([(x,81),(x-36,166),(x+36,166)],paper)
            else:rect(x-26,91,x+26,140,paper)
            for dx in (-12,12):rect(x+dx-7,143,x+dx+7,203,paper)
    elif icon=='lift':
        ring(61,87,196,202,paper,9)
        for x in (94,128,162):
            dot(x,118,10,paper);rect(x-10,134,x+10,181,paper)
        arrow(102,54,-math.pi/2,paper,.42);arrow(152,54,math.pi/2,paper,.42)
    else:txt(icon,126,125,135,paper,1,'m',182)
    txt(jp,276,93,95,ink,1,'l',635)
    txt(en,278,193,43,ink,0,'l',646)
    save(key)

panel(1000,352)
txt('駿 府',500,92,112,ink,1,'m')
txt('すんぷ    Sunpu',500,187,43,ink,0,'m')
rect(8,225,992,260,teal);rect(445,225,555,260,orange)
arrow(52,298,math.pi,ink,.43);arrow(948,298,0,ink,.43)
txt('安倍川  Abekawa',95,298,37);txt('東静岡  Higashi-Shizuoka',900,298,37,ink,1,'r')
rect(39,40,153,155,teal);txt('SP',96,67,29,paper,1,'m');txt('12',96,116,56,paper,1,'m')
save('name')

panel(1056,496,ink)
rect(15,14,1041,85,dark)
txt('発車ご案内',35,48,42,paper);txt('Departures',320,52,27,paper,0)
for x,s in [(42,'時刻'),(258,'種別'),(490,'行先'),(905,'番線')]:txt(s,x,115,26,paper,0)
for i,(time,kind,jp,en,num) in enumerate([('16:08','普通','浜松','Hamamatsu','1'),('16:15','快速','沼津','Numazu','2'),('16:28','普通','島田','Shimada','1'),('16:36','普通','熱海','Atami','2')]):
    y=179+i*83
    rect(22,y-38,1034,y+38,'#111918')
    txt(time,36,y,58,'#ffb349')
    txt(kind,248,y,45,'#91d295' if kind=='普通' else '#e5875f')
    txt(jp,484,y,51,'#ffb349')
    txt(en,644,y+2,30,'#d6d6a1',0)
    txt(num,930,y,55,paper)
for x in range(24,1034,5):line([(x,141),(x,461)],'#161e1c',1)
save('time')
panel(1024,340)
rect(8,8,1016,76,teal)
txt('駿府駅からの運賃',38,42,41,paper);txt('Fares from Sunpu',966,42,28,paper,0,'r')
rect(52,175,960,191,teal)
for i,(s,v) in enumerate(zip('島田 藤枝 安倍川 駿府 東静岡 清水 富士'.split(),['510','420','190','現在地','160','240','760'])):
    x=82+i*142
    dot(x,183,20,ink);dot(x,183,12,orange if i==3 else paper)
    txt(s,x,126,33,ink,1,'m');txt(v,x,249,37,orange if i==3 else ink,1,'m')
txt('大人片道運賃（円）',971,304,18,ink,0,'r')
save('fare')

for key,name,sub,c,fg in [('flower','花 かおる','FLOWERS & GIFTS','#dbc9bc','#613848'),('kiosk','ハッピーユーティル','CONVENIENCE STORE','#0e6560',paper),('cafe','茶 房  葵','AOI   /   JAPANESE TEA','#304338','#e8e0c2'),('mall','KINGMALL','SUNPU STATION','#303e50',paper),('books','竹取書房','BOOKS   /   STATIONERY','#f0e4c9','#453628'),('bread','麦三昧','BAKERY   /   SINCE 1982','#833f27',paper)]:
    panel(1024,256,c)
    txt(name,512,97,98,fg,2 if key not in ('kiosk','mall') else 1,'m',868)
    txt(sub,512,195,29,fg,0,'m')
    save(key)

# Original illustrated regional posters; a metal surround rather than a route-sign border.
for i,(key,title,tag,top,bottom,sun,mtn) in enumerate([
 ('fuji','富士を仰ぐ。','駿河の旅','#aacdd8','#e2d9bb','#fff1c3','#31516e'),
 ('tea','新茶の季節。','静岡茶の里','#e0ce9d','#fbefd1','#e5653e','#4b7667'),
 ('bay','夕映えの湾。','駿河湾','#9e94ae','#f4b28a','#f4d68a','#415475')]):
    panel(512,768)
    rng=random.Random(37+i)
    for y in range(749):
        q=min(1,y/440)
        c=tuple(round(int(top[z:z+2],16)*(1-q)+int(bottom[z:z+2],16)*q) for z in (1,3,5))
        line([(0,y),(511,y)],c,1)
    dot(376,195,67,sun)
    poly([(8,470),(124,367),(239,220),(282,218),(378,338),(502,411),(502,505),(8,504)],mtn)
    poly([(182,295),(239,220),(282,218),(340,291),(285,262),(270,284),(233,260)],'#f1efdf')
    for j,c in enumerate(('#778d86','#4d6d69','#214d51')):
        points=[(x,round(413+40*j+36*math.sin(x/83+j*1.8)+rng.uniform(-4,4))) for x in range(6,509,5)]
        poly(points+[(505,754),(6,754)],c)
    if i!=1:
        rect(8,516,504,752,'#306379' if i==0 else '#424965')
        for j in range(165):
            x=rng.randint(12,490);y=rng.randrange(520,732)
            line([(x,y),(min(502,x+rng.randint(6,48)),y)],sun if abs(x-360)<37 else '#899ba0',2)
    else:
        for j in range(-6,12):
            x=265+j*18
            poly([(x,508),(x+10,508),(265+j*78+48,754),(265+j*78,754)],'#7ca446' if j%2 else '#628847')
    txt(title,50,82,50,ink,2)
    txt(tag,53,143,23,ink,0)
    rect(28,671,484,738,paper)
    txt('駿府発',45,704,28,teal)
    txt('SHIZUOKA  /  '+('FUJI','TEA FIELDS','SURUGA BAY')[i],464,705,16,ink,1,'r')
    save(key,17)
