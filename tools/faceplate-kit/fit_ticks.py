#!/usr/bin/env python3
"""Fit a dial from tick/dot positions you read off the ruler view.

usage: fit_ticks.py x1,y1 x2,y2 x3,y3 ...   (in order from the minimum to the maximum)
Prints centre, radius and each tick's angle (0 = up, clockwise +): the first and last are the
knob's sweep; for a notched knob every angle is a notch.
"""
import sys, numpy as np
P=np.array([[float(t) for t in a.split(',')] for a in sys.argv[1:]]); x,y=P[:,0],P[:,1]
c=np.linalg.lstsq(np.c_[2*x,2*y,np.ones(len(x))],x**2+y**2,rcond=None)[0]
print('centre %.1f %.1f  r %.1f'%(c[0],c[1],np.sqrt(c[2]+c[0]**2+c[1]**2)))
print('angles',[round(float(v),1) for v in np.degrees(np.arctan2(x-c[0],-(y-c[1])))])
