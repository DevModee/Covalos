"""Build the editable Luma model and render its desktop poses with Blender 4.3."""
import bpy
import math
import sys
from pathlib import Path
from mathutils import Vector

out = Path(__file__).resolve().parents[1] / "assets" / "identity"
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.render.engine = "CYCLES"
scene.cycles.samples = 18
scene.cycles.use_denoising = True
scene.render.resolution_x = 480
scene.render.resolution_y = 384
scene.render.resolution_percentage = 100
scene.render.image_settings.file_format = "PNG"
scene.render.image_settings.color_mode = "RGBA"
scene.render.image_settings.color_depth = "8"
scene.render.film_transparent = True
scene.view_settings.view_transform = "Standard"
scene.view_settings.look = "None"
scene.world = bpy.data.worlds.new("Twilight")
scene.world.color = (0.16, 0.17, 0.20)

def surface(name, rgb, metallic, rough, glow=0):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    bs = m.node_tree.nodes.get("Principled BSDF").inputs
    bs["Base Color"].default_value = (*rgb, 1)
    bs["Roughness"].default_value = rough
    bs["Metallic"].default_value = metallic
    bs["Coat Weight"].default_value = 0.0
    bs["Coat Roughness"].default_value = 0.14
    bs["Emission Color"].default_value = (*rgb, 1)
    bs["Emission Strength"].default_value = glow
    if name=="Ink":
        shader=m.node_tree.nodes.new("ShaderNodeEmission")
        shader.inputs["Color"].default_value=(0.008,0.009,0.014,1)
        m.node_tree.links.new(shader.outputs[0],m.node_tree.nodes.get("Material Output").inputs[0])
    return m

pearl = surface("Pearl porcelain", (0.96,0.96,1.0), 0,0.70,0.56)
ink = surface("Ink", (0.004,0.005,0.009),0.025,0.28)
body = bpy.data.objects.new("Luma",None)
scene.collection.objects.link(body)

def sphere(name,loc,scale,mat):
    bpy.ops.mesh.primitive_uv_sphere_add(segments=48,ring_count=32,location=loc)
    ob=bpy.context.object
    ob.name=name
    ob.scale=scale
    ob.data.materials.append(mat)
    bpy.ops.object.shade_smooth()
    ob.parent=body
    ob.visible_shadow=False
    return ob

# Use the four cubic arcs from the mobile SVG. Front and back contours
# taper toward the poles, creating one smooth continuous porcelain shell.
verts=[]
faces=[]
N=128
for j in range(65):
    angle=(j-32)*math.pi/64
    scale=math.cos(angle)**0.74
    y=math.copysign(abs(math.sin(angle))**0.74,angle)
    for i in range(N):
        quad=i//32
        t=i%32/32
        if quad in [1,3]: t=1-t
        u=1-t
        x=(3*u*u*t*49+3*u*t*t*72+t**3*72)/60
        z=(u**3*58+3*u*u*t*58+3*u*t*t*43)/60
        verts.append((x*scale*(1 if quad<2 else -1),y*0.91,z*scale*(1 if quad in [0,3] else -1)))
        if j:
            a=(j-1)*N+i
            b=(j-1)*N+(i+1)%N
            faces.append((a,b,b+N,a+N))
mesh=bpy.data.meshes.new("Mobile contour")
mesh.from_pydata(verts,[],faces)
mesh.update()
shell=bpy.data.objects.new("Porcelain",mesh)
scene.collection.objects.link(shell)
shell.parent=body
shell.data.materials.append(pearl)
for face in mesh.polygons: face.use_smooth=True

# Rounded black strokes lie directly on the curved face.
eyes=[]
def draw_eye(x,z,h,lid):
    curve=bpy.data.curves.new("Expression","CURVE")
    curve.dimensions="3D"
    curve.bevel_depth=(2.25 if lid else 6.5)/60
    curve.bevel_resolution=5
    curve.use_fill_caps=True
    line=curve.splines.new("POLY")
    line.points.add(16)
    for i,point in enumerate(line.points):
        t=i/8-1
        xx=(x+(7*t if lid else 0))/60
        zz=(z+(-lid*5.5*(1-t*t) if lid else t*(h-13)/2))/60
        hit,p,normal,_=shell.ray_cast(Vector((xx,-2,zz)),Vector((0,1,0)))
        loc=(xx,p.y+0.018,zz)
        point.co=(*loc,1)
        if i in [0,16]:
            eyes.append(sphere("Cap",loc,(curve.bevel_depth,)*3,ink))
    ob=bpy.data.objects.new("Eye",curve)
    scene.collection.objects.link(ob)
    ob.parent=body
    ob.visible_shadow=False
    curve.materials.append(ink)
    eyes.append(ob)

def aim(ob):
    ob.rotation_euler=(-ob.location).to_track_quat("-Z","Y").to_euler()

bpy.ops.object.camera_add(location=(0,-9,0))
scene.camera=bpy.context.object
scene.camera.data.type="ORTHO"
scene.camera.data.ortho_scale=2.73
aim(scene.camera)
def light(name,loc,power,color,w,h):
    bpy.ops.object.light_add(type="AREA",location=loc)
    ob=bpy.context.object
    ob.name=name
    ob.data.energy=power
    ob.data.shape="RECTANGLE"
    ob.data.size=w
    ob.data.size_y=h
    ob.data.color=color
    aim(ob)
light("Softbox",(-3,-4,5),72,(1,.97,.94),4,2)
light("Rim",(3,2,3),95,(.85,.95,1),2,3.5)
light("Cool edge",(-4,0,1),44,(.56,.8,1),1,3)
light("Bounce",(2,-3,-3),12,(.77,.73,1),3,.9)
light("Strip",(4,-3,1),16,(1,.96,.84),.6,3)
bpy.context.preferences.filepaths.save_version=0
poses={"idle":(0,0,26,0,96),"thinking":(9,-8,23,0,88),"coding":(0,3,20,0,95),"approval":(0,-3,29,0,89),"done":(0,-2,1,-1,80),"sleep":(0,7,1,1,100)}
for pose,(dx,dy,height,lid,_right) in poses.items():
    for ob in eyes: bpy.data.objects.remove(ob,do_unlink=True)
    eyes.clear()
    for sign in [-1,1]: draw_eye(20*sign+dx,3-dy,height,lid)
    if pose=="idle" and "--" in sys.argv:
        bpy.ops.wm.save_as_mainfile(filepath=str(Path(sys.argv[sys.argv.index("--")+1]).resolve()))
    scene.render.filepath=str(out / f"luma-{pose}.png")
    bpy.ops.render.render(write_still=True)
