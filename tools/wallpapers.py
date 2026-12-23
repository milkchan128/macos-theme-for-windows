# 배경화면 3장을 직접 계산해 그린다. 사진이나 Apple 원본은 쓰지 않는다.
# 사용법: python tools/wallpapers.py assets/wallpapers  (numpy, pillow 필요)
import sys, numpy as np
from PIL import Image, ImageDraw
W,H=3840,2160; S=2; w,h=W//S,H//S
rng=np.random.default_rng(27)
def lerp(stops,t):
    t=np.clip(t,0,1); p=[s[0] for s in stops]; c=np.array([s[1] for s in stops],float)
    return np.stack([np.interp(t,p,c[:,i]) for i in range(3)],-1)
def hx(s): return tuple(int(s[i:i+2],16) for i in (0,2,4))
yy,xx=np.mgrid[0:h,0:w].astype(np.float32); u=xx/w; v=yy/h
def noise(sx,sy,seed):
    r=np.random.default_rng(seed); a=np.zeros((h,w),np.float32)
    for o in range(5):
        n=r.random((max(2,int(sy*2**o)),max(2,int(sx*2**o)))).astype(np.float32)
        a+=np.asarray(Image.fromarray(n).resize((w,h),Image.BICUBIC))/2**o
    return (a-a.min())/(a.max()-a.min())
def bridge(color,k=1.0):
    """왼쪽 앞에서 오른쪽 뒤로 멀어지는 현수교 실루엣 (RGBA, 2배 해상도)"""
    im=Image.new('RGBA',(W,H),(0,0,0,0)); d=ImageDraw.Draw(im); c=hx(color)
    # 원근: 교각 (x, 상판 y, 높이, 폭)
    T=[(1010,1440,1120,104),(2790,1335,560,50)]
    deck=lambda x: 1440+(x-1010)*(1335-1440)/(2790-1010)
    th=lambda x: max(7,44-(x/W)*32)
    # 상판
    top=[(x,deck(x)) for x in range(-40,W+60,40)]
    d.polygon(top+[(x,y+th(x)) for x,y in reversed(top)],fill=c)
    for x in range(-40,W,46):   # 상판 트러스
        y=deck(x)+th(x); g=th(x)*1.25; d.line([(x,y),(x+23,y+g),(x+46,deck(x+46)+th(x+46))],fill=c,width=max(2,int(th(x)/7)))
    low=[(x,deck(x)+th(x)*2.25) for x in range(-40,W+60,40)]; d.line(low,fill=c,width=8)
    # 주탑
    for x,y,H0,wd in T:
        t=y-H0
        for s in (-1,1):
            cx=x+s*wd*.86; d.polygon([(cx-wd*.25,t),(cx+wd*.25,t),(cx+wd*.36,y+H0*.62),(cx-wd*.36,y+H0*.62)],fill=c)
        for f,g in ((0,.052),(.2,.045),(.42,.045),(.66,.045)):
            d.rectangle([x-wd*1.12,t+H0*f,x+wd*1.12,t+H0*(f+g)],fill=c)
        d.rectangle([x-wd*1.3,y+H0*.5,x+wd*1.3,y+H0*.64],fill=c)
    # 주 케이블과 행어
    def cable(x0,y0,x1,y1,sag,n,wid):
        pts=[]
        for i in range(161):
            t=i/160; pts.append((x0+(x1-x0)*t, y0+(y1-y0)*t+sag*4*t*(1-t)))
        d.line(pts,fill=c,width=wid,joint='curve')
        for i in range(1,n):
            t=i/n; x=x0+(x1-x0)*t; y=y0+(y1-y0)*t+sag*4*t*(1-t)
            if y<deck(x): d.line([(x,y),(x,deck(x))],fill=c,width=max(2,wid//5))
    a,b=T; ta=a[1]-a[2]; tb=b[1]-b[2]
    cable(a[0],ta+20,b[0],tb+14,430,44,17)
    cable(-900,ta+760,a[0],ta+20,210,40,20)
    cable(b[0],tb+14,W+500,1220,60,34,9)
    return im
def hills(base,amp,seed,freq):
    n=np.random.default_rng(seed); x=np.linspace(0,1,w); y=np.zeros(w)
    for o in range(6): y+=np.sin(x*freq*2**o*2*np.pi+n.random()*6.28)*amp/2**(o*1.05)
    return base+y
def put(img,mask,col,a=1.0): m=(mask*a)[...,None]; return img*(1-m)+np.array(col,float)*m
def scene(name,sky,sun,seacol,hillcols,brcol,fogcol,fogk,stars=0,glow=1.0):
    img=lerp(sky,v/0.70)
    sx,sy,sr,sc=sun; d=np.hypot((u-sx)*w/h,v-sy)
    img+= (np.exp(-(d/.30)**1.3)*.85*glow)[...,None]*np.array(hx(sc))*.55
    cl=noise(3,14,5); band=np.clip((cl-.55)*2.4,0,1)*np.exp(-((v-.42)/.20)**2)
    img=put(img,band,hx(fogcol),.42)
    if stars:
        for _ in range(stars):
            x,y=rng.integers(0,w),int(rng.random()**1.6*h*.5); img[y,x]+=rng.random()*170
    disc=np.clip((sr-d)*h/1.5,0,1); img=put(img,disc,hx(sc),.96)
    hor=.655
    for (b,a,s,f,col,al) in hillcols:
        y=hills(b,a,s,f); m=np.clip((v-y[None,:])*h/1.2,0,1)*(v<hor+.004); img=put(img,m.astype(np.float32),hx(col),al)
    # 바다
    m=v>=hor; t=(v-hor)/(1-hor); sea=lerp(seacol,t)
    rip=noise(26,150,9); refl=np.exp(-((u-sx)/(.035+.17*t))**2)*np.clip((rip-.42)*3.2,0,1)*glow
    sea=sea+(rip-.5)[...,None]*16*(0.4+t)[...,None]+refl[...,None]*np.array(hx(sc))*.62
    img=np.where(m[...,None],sea,img)
    base=Image.fromarray(np.clip(img,0,255).astype(np.uint8)).resize((W,H),Image.LANCZOS).convert('RGBA')
    br=bridge(brcol)
    # 멀어질수록 안개색에 물든다
    A=np.asarray(br).astype(np.float32); gx=np.linspace(0,1,W)[None,:,None]; mix=np.clip(.06+gx*.62,0,.72)
    A[...,:3]=A[...,:3]*(1-mix)+np.array(hx(fogcol))*mix
    # 위에서 받는 빛
    gy=np.linspace(1.16,.70,H)[:,None,None]; A[...,:3]=np.clip(A[...,:3]*gy,0,255)
    br=Image.fromarray(A.astype(np.uint8))
    base.alpha_composite(br)
    out=np.asarray(base.convert('RGB').resize((w,h),Image.LANCZOS)).astype(np.float32); full=np.asarray(base.convert('RGB')).astype(np.float32)
    f=noise(4,9,12)*.75+noise(9,16,13)*.25
    fog=np.clip((f-.40)*2.1,0,1)*(np.exp(-((v-.70)/.085)**2)*1.0+np.exp(-((v-.93)/.16)**2)*.55)*fogk
    F=np.asarray(Image.fromarray(np.clip(fog,0,1).astype(np.float32)).resize((W,H),Image.BICUBIC))[...,None]
    full=full*(1-F)+np.array(hx(fogcol))*F
    full+=rng.normal(0,1.1,(H,W,1))   # 띠 현상을 막는 옅은 알갱이
    Image.fromarray(np.clip(full,0,255).astype(np.uint8)).save(f'{sys.argv[1]}/{name}.jpg',quality=88,subsampling=0)
scene('sunset',[(0,hx('3c4f8c')),(.35,hx('a06a9c')),(.62,hx('f08d72')),(.84,hx('ffc27a')),(1,hx('ffe3a8'))],(.60,.555,-1,'fff0c4'),
  [(0,hx('f3a883')),(.25,hx('b27493')),(1,hx('33406f'))],
  [(.600,.020,3,1.3,'c98a98',.75),(.628,.018,8,1.9,'8c5f86',.85)],'b2402f','ffcfae',.85)
scene('night',[(0,hx('060a1c')),(.45,hx('141f4a')),(.8,hx('35427f')),(1,hx('66629c'))],(.73,.20,.026,'f3efe0'),
  [(0,hx('4a4d85')),(.3,hx('232d5c')),(1,hx('080d22'))],
  [(.604,.020,3,1.3,'2c3568',.9),(.630,.018,8,1.9,'19214a',.95)],'7a3440','6d74b0',.55,stars=1500,glow=.34)
# 추상: 겹친 유리 물결
def abstract():
    img=lerp([(0,hx('1b2f73')),(.4,hx('5a5fc4')),(.7,hx('e98a86')),(1,hx('ffd08f'))],(u*.55+v*.75))
    cols=['ff7a59','ffb36b','f25c7a','7a6cf0','3f7df5','8fd0ff']
    for i,c in enumerate(cols):
        cy=.20+.135*i; y=cy+.115*np.sin(u*(2.4+.35*i)*np.pi+i*1.15)+.05*np.sin(u*5.1+i*2.1)
        d=v-y; body=np.clip(d*h/2,0,1)*np.exp(-np.clip(d,0,None)*(3.4+.3*i))
        img=put(img,body.astype(np.float32),hx(c),.80)
        edge=np.exp(-(np.abs(d-.0015)*h/2.6)**1.3); img+=edge[...,None]*np.array([255,246,236])*.34*(0.45+.55*np.sin(u*3+i))[...,None].clip(.1)
        sh=np.exp(-(np.clip(-d,0,None)*h/42))*(d<0); img*=1-(sh*.17)[...,None]
    a=np.asarray(Image.fromarray(np.clip(img,0,255).astype(np.uint8)).resize((W,H),Image.LANCZOS)).astype(np.float32)+rng.normal(0,1.1,(H,W,1))
    Image.fromarray(np.clip(a,0,255).astype(np.uint8)).save(f'{sys.argv[1]}/strata.jpg',quality=88,subsampling=0)
abstract()
