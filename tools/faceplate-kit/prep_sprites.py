#!/usr/bin/env python3
"""Clean every control sprite (keep the object, drop stray marks such as a corner sparkle),
measure knob pivots, and render the fixed-light filmstrip for every knob.

usage: prep_sprites.py <controls_dir> <assets_dir>
Writes <assets_dir>/<name>.png, strip_<knob>.webp (120 frames, 3 deg, 320 px) and info.json.
Sprites are expected as square masters (Gemini: 1040 x 1040) pointing straight up.
"""
import numpy as np, cv2, glob, json, subprocess, os, sys
from PIL import Image
src,dst=sys.argv[1],sys.argv[2]; os.makedirs(dst,exist_ok=True); HERE=os.path.dirname(os.path.abspath(__file__))
info={}
for f in sorted(glob.glob(os.path.join(src,'*.png'))):
    n=os.path.basename(f)[:-4]; im=cv2.imread(f,cv2.IMREAD_UNCHANGED); a=im[...,3]
    m=(a>20).astype(np.uint8); k,lab,st,_=cv2.connectedComponentsWithStats(m); keep=np.zeros_like(m)
    if k>1:
        big=1+np.argmax(st[1:,4]); x,y,w,h,_=st[big]
        for i in range(1,k):
            xi,yi,wi,hi,_=st[i]
            if xi<x+w and xi+wi>x and yi<y+h and yi+hi>y: keep[lab==i]=1
    im[...,3]=np.where(cv2.dilate(keep,np.ones((5,5),np.uint8))>0,a,0)
    out=os.path.join(dst,n+'.png'); cv2.imwrite(out,im)
    x,y,w,h=cv2.boundingRect((im[...,3]>128).astype(np.uint8)); info[n]={'bbox':[x,y,w,h],'canvas':im.shape[1]}
    if n.startswith('knob'):
        c=im.shape[1]/2   # Gemini centres knobs on the canvas; check with knob_pivot.py for round knobs
        subprocess.run(['python3',os.path.join(HERE,'relight_knob.py'),out,os.path.join(dst,'strip_'+n+'.png'),'320','-180','177','3',str(c),str(c)],check=True,capture_output=True)
        Image.open(os.path.join(dst,'strip_'+n+'.png')).save(os.path.join(dst,'strip_'+n+'.webp'),quality=86,method=4)
        os.remove(os.path.join(dst,'strip_'+n+'.png'))
    if n.startswith('needle'):
        al=im[...,3]>128; rows=[(al[y].sum(),y) for y in range(al.shape[0]) if y>al.shape[0]*0.55]
        mw=max(rows)[0]; hub=[y for w_,y in rows if w_>=0.8*mw]; top=np.where(al.any(1))[0][0]
        py=(min(hub)+max(hub))/2; info[n].update(pivot=[im.shape[1]/2,py],length=py-top)
    print(n,info[n])
json.dump(info,open(os.path.join(dst,'info.json'),'w'),indent=1)
