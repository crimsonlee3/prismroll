#!/usr/bin/env python3
"""Clean a Gemini faceplate: keep only the plate (drops marks floating in the transparent
surround) and remove the sparkle watermark if it sits on the plate.

usage: clean_plate.py <in.png> <out.png> [--near X,Y]
--near: where you see the sparkle (1x pixels). Without it the lower-right quarter is searched.
ALWAYS look at the result around the sparkle: if the patch copied printing into it, rerun with
--shift DX,DY (the offset to copy clean panel from, e.g. 0,80 = from 80 px above).
"""
import cv2, numpy as np, sys
def astroid(R):
    s=int(R*2+3); y,x=np.mgrid[0:s,0:s]-s//2
    return ((np.abs(x)/R)**(2/3)+(np.abs(y)/R)**(2/3)<=1).astype(np.float32)
a=sys.argv[1:]; near=shift=None
if '--near' in a: i=a.index('--near'); near=tuple(int(v) for v in a[i+1].split(',')); del a[i:i+2]
if '--shift' in a: i=a.index('--shift'); shift=tuple(int(v) for v in a[i+1].split(',')); del a[i:i+2]
im=cv2.imread(a[0],cv2.IMREAD_UNCHANGED); al=im[...,3]; H,W=al.shape
m=(al>10).astype(np.uint8); k,lab,st,_=cv2.connectedComponentsWithStats(m); big=1+np.argmax(st[1:,4])
keep=cv2.morphologyEx((lab==big).astype(np.uint8),cv2.MORPH_CLOSE,np.ones((5,5),np.uint8)); im[...,3]=np.where(keep>0,al,0)
L=cv2.cvtColor(im[...,:3],cv2.COLOR_BGR2GRAY).astype(np.float32); hp=L-cv2.GaussianBlur(L,(0,0),12)
best=None
for R in range(10,40,2):
    t=astroid(R); r=cv2.matchTemplate(hp,t-t.mean(),cv2.TM_CCOEFF_NORMED); h2=t.shape[0]//2
    if near: x0,y0=max(0,near[0]-60-h2),max(0,near[1]-60-h2); sub=r[y0:near[1]+60-h2,x0:near[0]+60-h2]
    else: y0,x0=int(H*0.55),int(W*0.6); sub=r[y0:,x0:]
    if sub.size==0: continue
    _,v,_,loc=cv2.minMaxLoc(sub)
    if best is None or v>best[0]: best=(v,R,loc[0]+x0+h2,loc[1]+y0+h2)
v,R,cx,cy=best; print('sparkle score %.2f at %d,%d R %d'%(v,cx,cy,R))
if v>0.45:
    Rm=R*1.5; yy,xx=np.mgrid[0:H,0:W]; d=(np.abs(xx-cx)/Rm)**(2/3)+(np.abs(yy-cy)/Rm)**(2/3)
    mask=cv2.GaussianBlur(np.clip((1.45-d)/0.35,0,1).astype(np.float32),(0,0),3)
    img=im.astype(np.float32); img[...,3]=np.where((mask>0.05)&(img[...,3]<235),0,img[...,3]); solid=img[...,3]>=235
    cands=[shift] if shift else [(dx*s,dy*s) for dx,dy in [(0,1),(0,-1),(1,0),(-1,0)] for s in (int(Rm*2.3),int(Rm*3),int(Rm*4))]
    bestp=None
    for dx,dy in cands:
        src=cv2.warpAffine(img,np.float32([[1,0,dx],[0,1,dy]]),(W,H))
        need=(mask>0.1)&solid
        if (src[...,3][need]<250).any(): continue
        ring=(mask>0.02)&(mask<0.5)&solid; err=np.abs(src[...,:3]-img[...,:3])[ring].mean()
        if bestp is None or err<bestp[0]: bestp=(err,src,(dx,dy))
    if bestp:
        m3=(mask*solid)[...,None]; img[...,:3]=img[...,:3]*(1-m3)+bestp[1][...,:3]*m3; print('patched from offset',bestp[2])
    im=np.clip(img,0,255).astype(np.uint8)
cv2.imwrite(a[1],im)
