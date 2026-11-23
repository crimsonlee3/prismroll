"""Reference composite for DeepSeek: shows the target layout using the sprites plus simple code-drawn parts (PIL).
The real plug-in draws the code parts with egui Painter; match this picture."""
import json, math
from PIL import Image, ImageDraw, ImageFont, ImageFilter
M = json.load(open('layout.json')); S = 2
W, H = M['logical_size']
im = Image.open('panel@2x.png').convert('RGBA').resize((W*S, H*S))
knob = Image.open('knob_body@3x.png')
def font(sz):
    for p in ('/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf',):
        try: return ImageFont.truetype(p, int(sz*S))
        except Exception: pass
    return ImageFont.load_default()
d = ImageDraw.Draw(im, 'RGBA')
def text(t, x, y, sz, col=(216,216,216,255)):
    f = font(sz); w = d.textlength(t, font=f); d.text((x*S-w/2, y*S-sz*S/2), t, font=f, fill=col)
vals = {'input':0.62,'output':0.72,'attack':0.35,'release':0.5}
for k in M['knobs']:
    cx, cy = k['center']; sd = k['skirt_diameter']; r = sd/2
    px = int(sd*S*640/612); spr = knob.resize((px, px), Image.LANCZOS)
    im.alpha_composite(spr, (int(cx*S-px/2), int(cy*S-px/2)))
    a = math.radians(-135 + 270*vals[k['id']] - 90)
    p = M['pointer']; r0, r1 = r*p['from_skirt_radius'], r*p['to_skirt_radius']
    d.line([(cx*S+math.cos(a)*r0*S, cy*S+math.sin(a)*r0*S),(cx*S+math.cos(a)*r1*S, cy*S+math.sin(a)*r1*S)], fill=(244,244,242,255), width=max(2,int(sd*p['width_fraction_of_skirt_diameter']*S)))
    for i in range(11):
        t = math.radians(-135 - 90 + 270*i/10); rr = r+7
        d.ellipse([cx*S+math.cos(t)*rr*S-1.5, cy*S+math.sin(t)*rr*S-1.5, cx*S+math.cos(t)*rr*S+1.5, cy*S+math.sin(t)*rr*S+1.5], fill=(200,200,200,255))
for t, x, y in M['silkscreen']['labels']: text(t, x, y, 10)
b = M['ratio_buttons']
for i, lab in enumerate(b['labels']):
    y = b['y_first'] + i*b['pitch']; lit = (i == b['lit_index']); w, h = b['size']
    d.rounded_rectangle([b['x']*S-w*S/2, y*S, b['x']*S+w*S/2, (y+h)*S], radius=3*S, fill=(224,82,45,255) if lit else (16,16,18,255), outline=(60,60,64,255))
    text(lab, b['labels_x'], y+h/2, 10)
x, y, w, h = M['vu']['rect']
d.rounded_rectangle([x*S-6*S, y*S-6*S, (x+w)*S+6*S, (y+h)*S+6*S], radius=6*S, fill=(10,10,11,255))
face = Image.new('RGBA', (w*S, h*S), (0,0,0,0)); fd = ImageDraw.Draw(face)
for yy in range(h*S):
    t = yy/(h*S); c = (int(232-(232-205)*t), int(217-(217-184)*t), int(168-(168-122)*t), 255); fd.line([(0,yy),(w*S,yy)], fill=c)
vu = M['vu']; px, py = w/2, h*1.16
def pt(ang, r): a = math.radians(ang-90); return ((px+math.cos(a)*r*h)*S, (py+math.sin(a)*r*h)*S)
mp = {int(k):v for k,v in vu['db_to_angle_deg_from_vertical'].items()}
fd.arc([ (px-h)*S, (py-h)*S, (px+h)*S, (py+h)*S ], start=-90-45+0, end=-90+36, fill=(40,30,20,255), width=2)
for a0 in range(36, 47):
    fd.line([pt(a0,1.0), pt(a0,0.96)], fill=(184,57,43,255), width=3*S)
ft = font(10)
for db, ang in mp.items():
    fd.line([pt(ang,1.0), pt(ang,0.88)], fill=(40,30,20,255), width=2*S)
    q = pt(ang, 0.76); lab = str(db); tw = fd.textlength(lab, font=ft); fd.text((q[0]-tw/2, q[1]-5*S), lab, font=ft, fill=(40,30,20,255))
ks = sorted(mp)
for i in range(len(ks)-1):
    for f in (1/3, 2/3):
        ang = mp[ks[i]] + (mp[ks[i+1]]-mp[ks[i]])*f; fd.line([pt(ang,1.0), pt(ang,0.94)], fill=(40,30,20,255), width=1*S)
tw = fd.textlength('dB', font=ft); fd.text((px*S-tw/2, h*0.62*S), 'dB', font=ft, fill=(40,30,20,255))
fd.text(((w-34)*S, h*0.2*S), 'VU', font=ft, fill=(40,30,20,255))
fd.line([pt(-22, 0.0)[0]+3*S, pt(-22,0.0)[1]+3*S, pt(-22,1.12)[0]+3*S, pt(-22,1.12)[1]+3*S], fill=(0,0,0,70), width=2*S)
fd.line([pt(-22,0.0), pt(-22,1.12)], fill=(20,16,14,255), width=int(1.5*S))
im.alpha_composite(face, (x*S, y*S))
d = ImageDraw.Draw(im, 'RGBA')
d.ellipse([(x+w/2)*S-4*S, (y+h-14)*S, (x+w/2)*S+4*S, (y+h-6)*S], fill=(60,60,64,255))
im.convert('RGB').save('reference_composite.png'); print('ok')
