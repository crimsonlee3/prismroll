import cv2, numpy as np
def analyse(fp_bgra, cx, cy, r_knob, r_in=1.02, r_out=1.75, dark_plate=None):
    """Tick marks around a knob: refined centre and the angle of each tick (0 = up, cw +)."""
    cx0,cy0=cx,cy
    bgr=fp_bgra[...,:3].astype(np.float32); a=fp_bgra[...,3]
    L=cv2.cvtColor(fp_bgra[...,:3],cv2.COLOR_BGR2GRAY).astype(np.float32)
    R=int(r_knob*r_out)+6; x0,y0=int(cx-R),int(cy-R)
    x0=max(0,x0); y0=max(0,y0)
    P=L[y0:int(cy+R),x0:int(cx+R)]; A=a[y0:int(cy+R),x0:int(cx+R)]
    bgm=cv2.medianBlur(P.astype(np.uint8),15).astype(np.float32)
    if dark_plate is None: dark_plate=np.median(P)<110
    d=(P-bgm) if dark_plate else (bgm-P)
    mk=((d>18)&(A>200)).astype(np.uint8)
    n,lab,st,cen=cv2.connectedComponentsWithStats(mk)
    pts=[]
    for i in range(1,n):
        x,y,w,h,ar=st[i]
        if ar<2 or ar>120 or max(w,h)>14: continue
        px,py=cen[i][0]+x0,cen[i][1]+y0
        rr=np.hypot(px-cx,py-cy)
        if r_knob*r_in<rr<r_knob*r_out: pts.append((px,py,ar,max(w,h)))
    if len(pts)<3: return None
    P2=np.array(pts); Q=P2
    for it in range(6):
        rr=np.hypot(Q[:,0]-cx,Q[:,1]-cy); med=np.median(rr)
        Q=Q[np.abs(rr-med)<max(4,0.12*med)] if it>0 else Q
        if len(Q)<5: break
        x,y=Q[:,0],Q[:,1]
        c=np.linalg.lstsq(np.c_[2*x,2*y,np.ones(len(x))],x**2+y**2,rcond=None)[0]
        if np.hypot(c[0]-cx0,c[1]-cy0)<r_knob*0.4: cx,cy=c[0],c[1]
        rr=np.hypot(P2[:,0]-cx,P2[:,1]-cy); med=np.median(np.hypot(Q[:,0]-cx,Q[:,1]-cy))
        Q=P2[np.abs(rr-med)<max(4,0.1*med)]
    ang=np.degrees(np.arctan2(Q[:,0]-cx,-(Q[:,1]-cy)))
    rad=np.hypot(Q[:,0]-cx,Q[:,1]-cy)
    o=np.argsort(ang)
    return {'cx':float(cx),'cy':float(cy),'angles':[round(float(v),1) for v in ang[o]],'radius':float(np.median(rad))}
