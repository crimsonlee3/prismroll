#!/usr/bin/env python3
"""Assemble one unit's standalone page: engine.html + units/<unit>.json + images, all inlined.

usage: build.py <unit.json> <out.html> [--assets DIR]
The JSON's plate.src is the cleaned faceplate PNG (absolute, or relative to the JSON file).
Sprites and knob strips are read from --assets (default: ./assets next to this script):
<sprite>.png for every sprite named, strip_<knob>.webp for every knob sprite.
The plate is cropped to its opaque area and every coordinate is shifted with it.
"""
import json, base64, io, sys, os
from PIL import Image
HERE=os.path.dirname(os.path.abspath(__file__))
NEEDLES={'needle_black':{'px':519.5,'py':840,'len':741},'needle_white':{'px':520,'py':831,'len':731}}
def b64(img,q=88):
    buf=io.BytesIO(); img.save(buf,'WEBP',quality=q,method=4); return 'data:image/webp;base64,'+base64.b64encode(buf.getvalue()).decode()
def build(cfg,out,assets,base='.'):
    imgs={}
    src=cfg['plate']['src']; src=src if os.path.isabs(src) else os.path.join(base,src)
    plate=Image.open(src).convert('RGBA')
    bx0,by0,bx1,by1=plate.getchannel('A').point(lambda v:255 if v>10 else 0).getbbox()
    plate=plate.crop((bx0,by0,bx1,by1)); cfg['plate']['w'],cfg['plate']['h']=plate.size
    for c in cfg['controls']: c['x']-=bx0; c['y']-=by0
    for m in cfg.get('meters',[]):
        m['win']=[m['win'][0]-bx0,m['win'][1]-by0,m['win'][2]-bx0,m['win'][3]-by0]; m['px']-=bx0; m['py']-=by0
    for p in cfg.get('print',[]):
        if 'x' in p: p['x']-=bx0; p['y']-=by0
        if 'tick' in p: p['tick'][0]-=bx0; p['tick'][1]-=by0
    imgs['plate']=b64(plate,92)
    used={c[k] for c in cfg['controls'] for k in ('sprite','on','off') if k in c}|{m['needle'] for m in cfg.get('meters',[])}
    for u in used:
        im=Image.open(os.path.join(assets,u+'.png')).convert('RGBA')
        imgs[u]=b64(im.resize((520 if u.startswith('needle') else 360,)*2,Image.LANCZOS))
        if u.startswith('knob'):
            imgs['strip_'+u]='data:image/webp;base64,'+base64.b64encode(open(os.path.join(assets,'strip_'+u+'.webp'),'rb').read()).decode()
    cfg['needles']=cfg.get('needles',NEEDLES)
    html=open(os.path.join(HERE,'engine.html')).read().replace('__TITLE__',cfg['title']).replace('__CONFIG__',json.dumps(cfg)).replace('__IMAGES__',json.dumps(imgs))
    open(out,'w').write(html); return os.path.getsize(out)//1024
if __name__=='__main__':
    a=sys.argv[1:]; assets=os.path.join(HERE,'assets')
    if '--assets' in a: i=a.index('--assets'); assets=a[i+1]; del a[i:i+2]
    print(build(json.load(open(a[0])),a[1],assets,os.path.dirname(os.path.abspath(a[0]))),'KB')
