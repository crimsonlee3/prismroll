#!/usr/bin/env python3
"""A faceplate with a pixel ruler on the edges, for reading positions by eye.
usage: ruler.py <plate.png> <out.png> [x0,y0,x1,y1 crop] [zoom]"""
import cv2, sys, numpy as np
im=np.ascontiguousarray(cv2.imread(sys.argv[1],cv2.IMREAD_UNCHANGED)[...,:3]); ox=oy=0
if len(sys.argv)>3:
    x0,y0,x1,y1=[int(v) for v in sys.argv[3].split(',')]; im=np.ascontiguousarray(im[y0:y1,x0:x1]); ox,oy=x0,y0
z=float(sys.argv[4]) if len(sys.argv)>4 else 1
if z!=1: im=cv2.resize(im,None,fx=z,fy=z,interpolation=cv2.INTER_NEAREST)
step=10 if z>=2 else 50
for v in range(0,int(im.shape[1]/z),step):
    X=int(v*z); cv2.line(im,(X,0),(X,6 if v%(step*2) else 12),(0,255,255),1)
    if v%(step*2)==0: cv2.putText(im,str(v+ox),(X+2,22),0,0.38,(0,255,255),1)
for v in range(0,int(im.shape[0]/z),step):
    Y=int(v*z); cv2.line(im,(0,Y),(6 if v%(step*2) else 12,Y),(0,255,255),1)
    if v%(step*2)==0: cv2.putText(im,str(v+oy),(14,Y+4),0,0.38,(0,255,255),1)
cv2.imwrite(sys.argv[2],im)
