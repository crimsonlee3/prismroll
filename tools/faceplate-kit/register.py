#!/usr/bin/env python3
"""Find the faceplate inside Gemini's reference mockup (scale + offset) and list where the
mockup has controls the plate does not (the blobs). Mockup positions -> plate:
plate = (mockup - offset) / scale.

usage: register.py <faceplate.png> <reference_mockup.png> <out_annotated.png>
The mockup is a guide, not the truth: Gemini often moves things between the mockup and the
plate. Use it for rough centres and to see what kind of control sits where.
"""
import cv2, numpy as np, sys
fp=cv2.imread(sys.argv[1],cv2.IMREAD_UNCHANGED); mk=cv2.imread(sys.argv[2])
a=fp[...,3].astype(np.float32)/255; g=cv2.cvtColor(fp[...,:3],cv2.COLOR_BGR2GRAY).astype(np.float32)
mg=cv2.cvtColor(mk,cv2.COLOR_BGR2GRAY).astype(np.float32); H,W=mg.shape; h0,w0=g.shape; best=None
for s in np.linspace(0.55,1.05,101):
    w,h=int(w0*s),int(h0*s)
    if w>W or h>H: continue
    r=cv2.matchTemplate(mg,cv2.resize(g,(w,h),interpolation=cv2.INTER_AREA),cv2.TM_CCORR_NORMED,mask=(cv2.resize(a,(w,h))>0.9).astype(np.float32))
    _,v,_,loc=cv2.minMaxLoc(r)
    if best is None or v>best[0]: best=(v,s,loc)
v,s,(x,y)=best; print('scale %.3f offset %d,%d score %.3f'%(s,x,y,v))
mk2=cv2.warpAffine(mk,np.float32([[1/s,0,-x/s],[0,1/s,-y/s]]),(w0,h0),flags=cv2.INTER_CUBIC)
diff=cv2.absdiff(cv2.GaussianBlur(mk2,(0,0),1.2),cv2.GaussianBlur(fp[...,:3],(0,0),1.2)).max(axis=2)
m=((diff>38)&(fp[...,3]>200)).astype(np.uint8)
m=cv2.morphologyEx(cv2.morphologyEx(m,cv2.MORPH_OPEN,np.ones((3,3),np.uint8)),cv2.MORPH_CLOSE,np.ones((9,9),np.uint8))
n,lab,st,_=cv2.connectedComponentsWithStats(m); k=0
for i in range(1,n):
    bx,by,bw,bh,ar=st[i]
    if ar<150 or bw<12 or bh<12: continue
    print(k,'centre',bx+bw//2,by+bh//2,'size',bw,bh); cv2.rectangle(mk2,(bx,by),(bx+bw,by+bh),(0,255,0),2)
    cv2.putText(mk2,str(k),(bx,by-3),0,0.6,(0,255,255),2); k+=1
cv2.imwrite(sys.argv[3],mk2)
