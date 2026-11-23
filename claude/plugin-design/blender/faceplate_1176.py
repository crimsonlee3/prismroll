"""1176-style faceplate (panel only, no controls, no lettering): brushed black anodized aluminium, bevelled edge,
silver trim lines, rack ears with slots and screws. Our own design. Usage: python3 faceplate_1176.py out.png [res_w]"""
import bpy, math, sys
out = sys.argv[1]; RW = int(sys.argv[2]) if len(sys.argv) > 2 else 2360
PW, PH = 11.8, 5.16
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
sc.render.engine = 'CYCLES'; sc.cycles.device = 'CPU'; sc.cycles.samples = 64; sc.cycles.use_denoising = True
sc.render.resolution_x = RW; sc.render.resolution_y = int(RW * PH / PW); sc.render.film_transparent = False
sc.view_settings.view_transform = 'Standard'

def principled(m): return m.node_tree.nodes["Principled BSDF"]
def mat(name, base, metal, rough, aniso=0.0, spec=None):
    m = bpy.data.materials.new(name); m.use_nodes = True; b = principled(m)
    b.inputs["Base Color"].default_value = base; b.inputs["Metallic"].default_value = metal; b.inputs["Roughness"].default_value = rough
    if "Anisotropic" in b.inputs: b.inputs["Anisotropic"].default_value = aniso
    if spec is not None:
        for k in ("Specular IOR Level", "Specular"):
            if k in b.inputs: b.inputs[k].default_value = spec
    return m

def brushed(m, strength=0.08, streak=260, base_scale=1.0, grain=None):
    nt = m.node_tree; b = principled(m)
    tc = nt.nodes.new("ShaderNodeTexCoord"); mp = nt.nodes.new("ShaderNodeMapping")
    mp.inputs["Scale"].default_value = (base_scale, streak, 1.0)
    nz = nt.nodes.new("ShaderNodeTexNoise"); nz.inputs["Scale"].default_value = 3.0; nz.inputs["Detail"].default_value = 8.0; nz.inputs["Roughness"].default_value = 0.65
    bump = nt.nodes.new("ShaderNodeBump"); bump.inputs["Strength"].default_value = strength
    nt.links.new(tc.outputs["Object"], mp.inputs["Vector"]); nt.links.new(mp.outputs["Vector"], nz.inputs["Vector"])
    nt.links.new(nz.outputs["Fac"], bump.inputs["Height"]); nt.links.new(bump.outputs["Normal"], b.inputs["Normal"])
    if grain:
        cr = nt.nodes.new("ShaderNodeValToRGB"); cr.color_ramp.elements[0].color = grain[0]; cr.color_ramp.elements[1].color = grain[1]
        cr.color_ramp.elements[0].position = 0.35; cr.color_ramp.elements[1].position = 0.65
        nt.links.new(nz.outputs["Fac"], cr.inputs["Fac"]); nt.links.new(cr.outputs["Color"], b.inputs["Base Color"])

def box(name, loc, size, mat_, bevel=0.03, seg=3):
    bpy.ops.mesh.primitive_cube_add(size=1, location=loc); o = bpy.context.object; o.name = name; o.scale = size
    bpy.ops.object.transform_apply(scale=True)
    b = o.modifiers.new("b", 'BEVEL'); b.width = bevel; b.segments = seg; b.limit_method = 'ANGLE'
    bpy.ops.object.shade_smooth(); o.data.materials.append(mat_); return o

EAR = 0.46
panel_m = mat("panel", (0.03, 0.03, 0.034, 1), 0.2, 0.5, aniso=0.0, spec=0.4); brushed(panel_m, 0.5, 520, grain=((0.022,0.022,0.026,1),(0.062,0.062,0.07,1)))
ear_m = mat("ear", (0.03, 0.03, 0.034, 1), 0.25, 0.46, aniso=0.0, spec=0.4); brushed(ear_m, 0.4, 420, grain=((0.02,0.02,0.024,1),(0.055,0.055,0.062,1)))
trim_m = mat("trim", (0.6, 0.61, 0.64, 1), 1.0, 0.3)
screw_m = mat("screw", (0.16, 0.165, 0.18, 1), 1.0, 0.5)
dark_m = mat("dark", (0.004, 0.004, 0.005, 1), 0.0, 0.8, spec=0.05)

# main plate and the two rack ears (ears sit slightly proud with a seam)
box("plate", (0, 0, 0), (PW - 2 * EAR, PH, 0.12), panel_m, 0.025)
for sx in (-1, 1):
    box("ear", (sx * (PW / 2 - EAR / 2), 0, 0.012), (EAR - 0.015, PH, 0.13), ear_m, 0.03)
    # slots (recessed dark rounded slots) and screws
    for sy in (-1, 1):
        box("slot", (sx * (PW / 2 - EAR / 2), sy * (PH / 2 - 0.5), 0.082), (0.2, 0.32, 0.02), dark_m, 0.09, 4)
    for sy in (-1, 1):
        bpy.ops.mesh.primitive_cylinder_add(vertices=48, radius=0.1, depth=0.03, location=(sx * (PW / 2 - EAR / 2), sy * (PH / 2 - 1.25), 0.086))
        s = bpy.context.object; bpy.ops.object.shade_smooth()
        bv = s.modifiers.new("b", 'BEVEL'); bv.width = 0.012; bv.segments = 3; s.data.materials.append(screw_m)
# silver trim lines inset from top and bottom of the plate
for sy in (-1, 1):
    box("trim", (0, sy * (PH / 2 - 0.1), 0.066), (PW - 2 * EAR - 0.5, 0.022, 0.012), trim_m, 0.004, 2)

# lighting: broad soft top-left box, thin right strip, low fill, gradient world
w = bpy.data.worlds.new("w"); sc.world = w; w.use_nodes = True
wn = w.node_tree.nodes; wl = w.node_tree.links
tc = wn.new("ShaderNodeTexCoord"); gr = wn.new("ShaderNodeTexGradient"); rp = wn.new("ShaderNodeValToRGB")
wl.new(tc.outputs["Generated"], gr.inputs["Vector"]); wl.new(gr.outputs["Fac"], rp.inputs["Fac"])
rp.color_ramp.elements[0].color = (0.30, 0.31, 0.34, 1); rp.color_ramp.elements[1].color = (0.42, 0.43, 0.47, 1)
rp.color_ramp.elements[0].position = 0.3; rp.color_ramp.elements[1].position = 0.95
wl.new(rp.outputs["Color"], wn["Background"].inputs["Color"]); wn["Background"].inputs["Strength"].default_value = 0.22
def area(loc, size, e, rot):
    d = bpy.data.lights.new("a", 'AREA'); d.energy = e; d.size = size[0]; d.size_y = size[1]
    o = bpy.data.objects.new("a", d); sc.collection.objects.link(o); o.location = loc; o.rotation_euler = rot
area((-4.0, 4.0, 6.5), (16.0, 6.0), 520, (math.radians(30), math.radians(-35), math.radians(-30)))
area((6.5, -2.0, 3.2), (1.0, 5.0), 60, (math.radians(10), math.radians(60), 0))
area((0, -4.5, 2.6), (8.0, 1.0), 250, (math.radians(65), 0, 0))
cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam")); sc.collection.objects.link(cam); sc.camera = cam
cam.data.type = 'ORTHO'; cam.data.ortho_scale = PW; cam.location = (0, 0, 6); cam.rotation_euler = (0, 0, 0)
sc.render.filepath = out
bpy.ops.render.render(write_still=True); print("done", out)
