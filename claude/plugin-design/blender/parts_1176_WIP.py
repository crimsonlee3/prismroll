"""1176 parts rendered in Blender: ratio button (out/in), jewel lamp (off/on). Usage: python3 parts_1176.py outdir"""
import bpy, bmesh, math, sys, os
OUT = sys.argv[1]; os.makedirs(OUT, exist_ok=True)

def setup(res=768, samples=80):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'; sc.cycles.device = 'CPU'; sc.cycles.samples = samples; sc.cycles.use_denoising = True
    sc.render.resolution_x = sc.render.resolution_y = res; sc.render.film_transparent = True
    sc.view_settings.view_transform = 'Standard'
    w = bpy.data.worlds.new("w"); sc.world = w; w.use_nodes = True
    wn = w.node_tree.nodes; wl = w.node_tree.links
    tc = wn.new("ShaderNodeTexCoord"); gr = wn.new("ShaderNodeTexGradient"); ramp = wn.new("ShaderNodeValToRGB")
    wl.new(tc.outputs["Generated"], gr.inputs["Vector"]); wl.new(gr.outputs["Fac"], ramp.inputs["Fac"])
    ramp.color_ramp.elements[0].color = (0.10, 0.105, 0.12, 1); ramp.color_ramp.elements[1].color = (1, 1, 1, 1)
    ramp.color_ramp.elements[0].position = 0.25; ramp.color_ramp.elements[1].position = 0.9
    wl.new(ramp.outputs["Color"], wn["Background"].inputs["Color"]); wn["Background"].inputs["Strength"].default_value = 2.0
    def area(loc, size, e, rot):
        d = bpy.data.lights.new("a", 'AREA'); d.energy = e; d.size = size[0]; d.size_y = size[1]
        o = bpy.data.objects.new("a", d); sc.collection.objects.link(o); o.location = loc; o.rotation_euler = rot
    area((-3.2, 2.8, 4.5), (2.6, 1.2), 2400, (math.radians(35), math.radians(-30), math.radians(-35)))
    area((3.6, -1.5, 2.4), (0.5, 3.0), 1200, (math.radians(10), math.radians(60), 0))
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam")); sc.collection.objects.link(cam); sc.camera = cam
    cam.data.type = 'ORTHO'; cam.location = (0, -0.3, 6); cam.rotation_euler = (math.radians(3), 0, 0)
    return sc, cam

def mat(name, base, metal=0.0, rough=0.3, emit=None, strength=0.0, trans=0.0):
    m = bpy.data.materials.new(name); m.use_nodes = True; b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = base; b.inputs["Metallic"].default_value = metal; b.inputs["Roughness"].default_value = rough
    if emit is not None:
        b.inputs["Emission Color"].default_value = emit; b.inputs["Emission Strength"].default_value = strength
    return m

def render(sc, name):
    sc.render.filepath = os.path.join(OUT, name); bpy.ops.render.render(write_still=True)

def button(pressed):
    sc, cam = setup(); cam.data.ortho_scale = 3.0
    h = 0.30 if not pressed else 0.24
    bpy.ops.mesh.primitive_cube_add(size=1, location=(0, 0, h / 2)); o = bpy.context.object
    o.scale = (1.4, 1.0, h)
    b = o.modifiers.new("b", 'BEVEL'); b.width = 0.07; b.segments = 5
    bpy.ops.object.shade_smooth()
    o.data.materials.append(mat("plastic", (0.55, 0.12, 0.05, 1) if pressed else (0.012, 0.012, 0.015, 1), 0.0, 0.22, emit=(1.0, 0.28, 0.1, 1) if pressed else None, strength=2.2 if pressed else 0.0))
    # recess the button sits in
    bpy.ops.mesh.primitive_cube_add(size=1, location=(0, 0, 0.02)); r = bpy.context.object; r.scale = (1.52, 1.12, 0.04)
    r.data.materials.append(mat("rim", (0.02, 0.02, 0.025, 1), 0.0, 0.7))
    render(sc, "ratio_button_in.png" if pressed else "ratio_button_out.png")

def lamp(on):
    sc, cam = setup(); cam.data.ortho_scale = 2.6
    bpy.ops.mesh.primitive_torus_add(major_radius=0.95, minor_radius=0.2, major_segments=96, minor_segments=24, location=(0, 0, 0.2)); t = bpy.context.object
    bpy.ops.object.shade_smooth(); t.data.materials.append(mat("bezel", (0.95, 0.95, 0.97, 1), 1.0, 0.16))
    bpy.ops.mesh.primitive_uv_sphere_add(radius=0.82, segments=64, ring_count=32, location=(0, 0, 0.12)); s = bpy.context.object
    s.scale = (1, 1, 0.55); bpy.ops.object.shade_smooth()
    s.data.materials.append(mat("lens", (0.9, 0.08, 0.04, 1) if on else (0.28, 0.04, 0.03, 1), 0.0, 0.08,
                                emit=(1.0, 0.18, 0.08, 1) if on else None, strength=5.0 if on else 0.0))
    render(sc, "lamp_on.png" if on else "lamp_off.png")

for p in (False, True): button(p)
for o in (False, True): lamp(o)
print("done")
