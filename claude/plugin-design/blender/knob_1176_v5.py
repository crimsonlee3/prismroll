"""1176-style chrome knob, rendered in Blender (bpy). Body is lit and static; the pointer is a separate overlay
so a rotated sprite never carries a rotated highlight. Usage: python3 knob_chrome.py out.png [res]"""
import bpy, bmesh, math, sys
out = sys.argv[1]; RES = int(sys.argv[2]) if len(sys.argv) > 2 else 768
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
sc.render.engine = 'CYCLES'; sc.cycles.device = 'CPU'; sc.cycles.samples = 90
sc.cycles.use_denoising = True
sc.render.resolution_x = sc.render.resolution_y = RES
sc.render.film_transparent = True
sc.view_settings.view_transform = 'Standard'

def mat(name, base=(0.8,0.8,0.82,1), metal=1.0, rough=0.2, aniso=0.0, spec=None):
    m = bpy.data.materials.new(name); m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = base; b.inputs["Metallic"].default_value = metal
    b.inputs["Roughness"].default_value = rough
    if "Anisotropic" in b.inputs: b.inputs["Anisotropic"].default_value = aniso
    if spec is not None:
        for k in ("Specular IOR Level", "Specular"):
            if k in b.inputs: b.inputs[k].default_value = spec
    return m

def add_obj(name, bm):
    me = bpy.data.meshes.new(name); bm.to_mesh(me); bm.free()
    ob = bpy.data.objects.new(name, me); sc.collection.objects.link(ob)
    for p in me.polygons: p.use_smooth = True
    return ob

# --- knurled skirt: toothed profile, extruded, bevelled
bm = bmesh.new()
N, R0, R1 = 110, 0.975, 1.0
pts = []
for i in range(N * 2):
    a = 2 * math.pi * i / (N * 2)
    r = R1 if i % 2 == 0 else R0
    pts.append((math.cos(a) * r, math.sin(a) * r))
vs = [bm.verts.new((x, y, 0)) for x, y in pts]
f = bm.faces.new(vs)
r = bmesh.ops.extrude_face_region(bm, geom=[f])
for v in [e for e in r['geom'] if isinstance(e, bmesh.types.BMVert)]: v.co.z += 0.55
bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
skirt = add_obj("skirt", bm)
bev = skirt.modifiers.new("bev", 'BEVEL'); bev.width = 0.02; bev.segments = 2
skirt.data.materials.append(mat("skirt", (0.004, 0.004, 0.005, 1), 0.0, 0.55, spec=0.08))

# --- polished cap: bevelled disc on top with a turned (concentric) bump
bpy.ops.mesh.primitive_cylinder_add(vertices=128, radius=0.5, depth=0.2, location=(0, 0, 0.55 + 0.1))
cap = bpy.context.object
b2 = cap.modifiers.new("bev", 'BEVEL'); b2.width = 0.05; b2.segments = 4
bpy.ops.object.shade_smooth()
m = mat("turned", (0.86, 0.87, 0.9, 1), 1.0, 0.24, aniso=0.85)
nt = m.node_tree; wave = nt.nodes.new("ShaderNodeTexWave"); wave.wave_type = 'RINGS'; wave.inputs["Scale"].default_value = 60
wave.inputs["Distortion"].default_value = 0.4
tc = nt.nodes.new("ShaderNodeTexCoord"); mp = nt.nodes.new("ShaderNodeMapping")
bump = nt.nodes.new("ShaderNodeBump"); bump.inputs["Strength"].default_value = 0.06
nt.links.new(tc.outputs["Object"], mp.inputs["Vector"]); nt.links.new(mp.outputs["Vector"], wave.inputs["Vector"])
nt.links.new(wave.outputs["Fac"], bump.inputs["Height"]); nt.links.new(bump.outputs["Normal"], nt.nodes["Principled BSDF"].inputs["Normal"])
cap.data.materials.append(m)

# --- world: studio gradient so the chrome has something to reflect
w = bpy.data.worlds.new("w"); sc.world = w; w.use_nodes = True
wn = w.node_tree.nodes; wl = w.node_tree.links
bg = wn["Background"]; tc2 = wn.new("ShaderNodeTexCoord"); gr = wn.new("ShaderNodeTexGradient"); ramp = wn.new("ShaderNodeValToRGB")
sep = wn.new("ShaderNodeSeparateXYZ"); mp2 = wn.new("ShaderNodeMapping")
wl.new(tc2.outputs["Generated"], mp2.inputs["Vector"]); wl.new(mp2.outputs["Vector"], gr.inputs["Vector"])
gr.gradient_type = 'LINEAR'
ramp.color_ramp.elements[0].color = (0.10, 0.105, 0.12, 1); ramp.color_ramp.elements[1].color = (1.0, 1.0, 1.0, 1)
ramp.color_ramp.elements[0].position = 0.25; ramp.color_ramp.elements[1].position = 0.9
wl.new(gr.outputs["Fac"], ramp.inputs["Fac"]); wl.new(ramp.outputs["Color"], bg.inputs["Color"]); bg.inputs["Strength"].default_value = 2.2

def area(loc, size, energy, rot):
    d = bpy.data.lights.new("a", 'AREA'); d.energy = energy; d.size = size[0]; d.size_y = size[1]
    o = bpy.data.objects.new("a", d); sc.collection.objects.link(o); o.location = loc; o.rotation_euler = rot
area((-3.2, 2.8, 4.5), (2.6, 1.2), 2600, (math.radians(35), math.radians(-30), math.radians(-35)))   # top-left softbox
area((3.6, -1.5, 2.4), (0.5, 3.0), 1400, (math.radians(10), math.radians(60), 0))                    # right strip
area((0, -3.5, 2.0), (3.0, 0.6), 160, (math.radians(70), 0, 0))                                       # low fill

cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam")); sc.collection.objects.link(cam); sc.camera = cam
cam.data.type = 'ORTHO'; cam.data.ortho_scale = 2.5
cam.location = (0, -0.35, 6); cam.rotation_euler = (math.radians(3), 0, 0)
sc.render.filepath = out
bpy.ops.render.render(write_still=True)
print("done", out)
