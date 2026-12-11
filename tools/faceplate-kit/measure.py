#!/usr/bin/env python3
"""Measure knob dials on a faceplate from their printed ticks/dots.

usage: measure.py <plate.png> <out_overlay.png> name:x,y,r [name:x,y,r ...]
x,y = your rough centre, r = rough knob radius (1x pixels). Prints the refined centre and the
angle of every tick found (0 = up, clockwise +); draws them on the overlay. LOOK at the overlay:
dense printed scales and labels can fool it. When it fails, read 5-10 tick/dot positions off a
ruler view (ruler.py) and fit them with fit_ticks.py instead.
"""
import cv2, numpy as np, sys, os
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__))); from dial import analyse
fp=cv2.imread(sys.argv[1],cv2.IMREAD_UNCHANGED); vis=np.ascontiguousarray(fp[...,:3])
for arg in sys.argv[3:]:
    name,v=arg.split(':'); x,y,r=[float(t) for t in v.split(',')]
    a=analyse(fp,x,y,r)
    if a:
        x,y=a['cx'],a['cy']; print(name,'centre %.1f %.1f ring %.0f'%(x,y,a['radius']),'ticks',a['angles'])
        for ang in a['angles']:
            cv2.circle(vis,(int(x+a['radius']*np.sin(np.radians(ang))),int(y-a['radius']*np.cos(np.radians(ang)))),3,(0,0,255),-1)
    else: print(name,'no ring found')
    cv2.circle(vis,(int(x),int(y)),int(r),(0,255,0),1); cv2.putText(vis,name,(int(x-r),int(y-r-3)),0,0.45,(0,255,255),1)
cv2.imwrite(sys.argv[2],vis)
