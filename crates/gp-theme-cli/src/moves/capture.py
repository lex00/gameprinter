# Run by Blender for gp (crates/gp-theme-cli/src/moves/capture.rs): a
# motion-capture file's takes listed, or one take drawn as a plain jointed
# figure from the skeleton's joints, straight on, on a grey ground. None
# of the file's own mesh is drawn.
#   blender -b -P capture.py -- list FILE
#   blender -b -P capture.py -- draw FILE TAKE OUT_DIR SIZE
import bpy, sys, os
from mathutils import Vector

a = sys.argv[sys.argv.index("--") + 1:]
mode, src = a[0], a[1]
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
if src.lower().endswith(".bvh"):
    bpy.ops.import_anim.bvh(filepath=src, axis_forward='-Z', axis_up='Y', use_fps_scale=False,
                            update_scene_fps=True, update_scene_duration=True)
else:
    bpy.ops.import_scene.fbx(filepath=src)
arms = [o for o in bpy.data.objects if o.type == 'ARMATURE']
if not arms:
    print("GP\tERROR\tno skeleton in the file"); sys.exit(0)
arm = arms[0]
fps = sc.render.fps / sc.render.fps_base
own = {ac.name.split("|")[1]: ac for ac in bpy.data.actions if ac.name.startswith(arm.name + "|") and "|" in ac.name}
if not own:
    cur = arm.animation_data.action if arm.animation_data else None
    own = {os.path.splitext(os.path.basename(src))[0]: cur} if cur else {}
if mode == "list":
    for n in sorted(own):
        f0, f1 = own[n].frame_range
        print(f"GP\tTAKE\t{n}\t{int(f1 - f0) + 1}\t{fps:g}")
    sys.exit(0)

take, out, size = a[2], a[3], int(a[4])
if take not in own:
    print(f"GP\tERROR\tno take {take}"); sys.exit(0)
ac = own[take]
arm.animation_data.action = ac
if hasattr(arm.animation_data, "action_slot") and getattr(ac, "slots", None):
    arm.animation_data.action_slot = ac.slots[0]
for o in list(bpy.data.objects):
    if o.type == 'MESH': bpy.data.objects.remove(o)

def norm(n):
    n = n.split(":")[-1].lower().replace("bip01", "")
    return "".join(c for c in n if c.isalnum())
by = {}
for b in arm.data.bones: by.setdefault(norm(b.name), b.name)
def find(*names):
    for n in names:
        if n in by: return by[n]
    return None
SIDE = {"l": ("l", "left"), "r": ("r", "right")}
def limb(s, *stems):
    return find(*[p + st for st in stems for p in SIDE[s]])
head = find("head")
pelvis = find("pelvis", "hips", "hip")
need = {"head": head, "pelvis": pelvis}
J = {}
for s in "lr":
    J[s] = {
        "thigh": limb(s, "thigh", "upleg", "upperleg"), "calf": limb(s, "calf", "leg", "lowerleg", "shin"),
        "foot": limb(s, "foot"), "toe": limb(s, "toe0", "toebase", "toe"),
        "upper": limb(s, "upperarm", "arm"), "fore": limb(s, "forearm", "lowerarm"), "hand": limb(s, "hand"),
    }
    for k in ("thigh", "calf", "foot", "upper", "fore", "hand"): need[s + " " + k] = J[s][k]
lack = [k for k, v in need.items() if not v]
if lack:
    print("GP\tERROR\tthe skeleton has no joint gp knows as: " + ", ".join(lack)); sys.exit(0)
# the trunk: the bones from the pelvis up to the head
trunk, b = [], arm.data.bones[head]
while b and b.name != pelvis:
    trunk.append(b.name); b = b.parent
trunk.append(pelvis); trunk.reverse()
necks = [n for n in trunk if norm(n).startswith("neck")]
chest = necks[0] if necks else trunk[-2]

def P(n): return arm.matrix_world @ arm.pose.bones[n].head
f0, f1 = int(ac.frame_range[0]), int(ac.frame_range[1])
step = max(1, round(fps / 30)) if fps > 45 else 1
sc.frame_set(f0)
leg = (P(J["l"]["thigh"]) - P(J["l"]["calf"])).length + (P(J["l"]["calf"]) - P(J["l"]["foot"])).length
back = sum((P(trunk[i + 1]) - P(trunk[i])).length for i in range(len(trunk) - 1))
H = (leg + back) / 0.82

body = bpy.data.materials.new("body"); body.diffuse_color = (0.86, 0.84, 0.80, 1)
dark = bpy.data.materials.new("joint"); dark.diffuse_color = (0.30, 0.32, 0.36, 1)
def ob(kind, r, m):
    if kind == "cyl": bpy.ops.mesh.primitive_cylinder_add(radius=r, depth=1, vertices=24)
    else: bpy.ops.mesh.primitive_uv_sphere_add(radius=r, segments=24, ring_count=12)
    o = bpy.context.object; o.data.materials.append(m)
    for p in o.data.polygons: p.use_smooth = True
    o.rotation_mode = 'QUATERNION'
    return o
segs, balls = [], []
def seg(x, y, r, joint=False):
    segs.append((x, y, ob("cyl", r * H, body)))
    balls.append((y, ob("sph", r * H, body)))
    balls.append((x, ob("sph", r * H * 1.03, dark if joint else body)))
for i in range(len(trunk) - 1):
    seg(trunk[i], trunk[i + 1], .035 if trunk[i] in necks else .088)
for s in "lr":
    j = J[s]
    seg(pelvis, j["thigh"], .06); seg(j["thigh"], j["calf"], .055, True); seg(j["calf"], j["foot"], .042, True)
    if j["toe"]: seg(j["foot"], j["toe"], .03)
    seg(chest, j["upper"], .045); seg(j["upper"], j["fore"], .036, True); seg(j["fore"], j["hand"], .03, True)
    balls.append((j["hand"], ob("sph", .036 * H, body)))
skull = ob("sph", .07 * H, body); nose = ob("sph", .02 * H, dark)
Z = Vector((0, 0, 1))
def facing():
    d = Z.cross(P(J["r"]["upper"]) - P(J["l"]["upper"])); d.z = 0
    return d.normalized() if d.length > 1e-6 else Vector((0, -1, 0))
def skull_at():
    up = P(head) - P(trunk[-2])
    up = up.normalized() if up.length > 1e-6 else Z
    return P(head) + up * .055 * H
def pose():
    for x, y, o in segs:
        pa, pb = P(x), P(y); d = pb - pa
        o.location = (pa + pb) / 2; o.scale = (1, 1, max(d.length, 1e-4))
        if d.length > 1e-6: o.rotation_quaternion = d.to_track_quat('Z', 'Y')
    for j, o in balls: o.location = P(j)
    skull.location = skull_at()
    nose.location = skull.location + facing() * .07 * H

# where he faces, and the box that holds him through the take
fronts, pts = [], []
every = [n for n in set(trunk) | {v for s in "lr" for v in J[s].values() if v}]
for f in range(f0, f1 + 1, max(step, (f1 - f0) // 60 or 1)):
    sc.frame_set(f)
    fronts.append(facing()); pts.extend(P(n).copy() for n in every); pts.append(skull_at())
front = sum(fronts, Vector()); front.z = 0
front = front.normalized() if front.length > 1e-6 else Vector((0, -1, 0))
right = front.cross(Z)
xs = [p.dot(right) for p in pts]; zs = [p.z for p in pts]; ys = [p.dot(front) for p in pts]
m = .12 * H
# half as wide again: a character driven by it is often wider than the figure
wide, tall = (max(xs) - min(xs)) * 1.5 + 2 * m, max(zs) - min(zs) + 2 * m
span = max(wide, tall, 1.3 * H)
mid = right * ((max(xs) + min(xs)) / 2) + front * ((max(ys) + min(ys)) / 2)
look = Vector((mid.x, mid.y, min(zs) - m + span / 2 if tall >= wide else (max(zs) + min(zs)) / 2))
cam_d = bpy.data.cameras.new("cam"); cam_d.type = 'ORTHO'; cam_d.ortho_scale = span
cam_d.clip_end = 1000 * H
cam = bpy.data.objects.new("cam", cam_d); sc.collection.objects.link(cam); sc.camera = cam
cam.location = look + front * 20 * H
cam.rotation_euler = (look - cam.location).to_track_quat('-Z', 'Y').to_euler()
w = bpy.data.worlds.new("w"); w.color = (0.21, 0.21, 0.21); sc.world = w
sc.render.engine = 'BLENDER_WORKBENCH'
sh = sc.display.shading; sh.light = 'STUDIO'; sh.color_type = 'MATERIAL'; sh.show_cavity = True
sc.render.resolution_x = size; sc.render.resolution_y = size; sc.render.resolution_percentage = 100
sc.render.image_settings.file_format = 'PNG'; sc.view_settings.view_transform = 'Standard'
i = 0
for f in range(f0, f1 + 1, step):
    sc.frame_set(f); pose(); i += 1
    sc.render.filepath = os.path.join(out, f"{i:05d}.png")
    bpy.ops.render.render(write_still=True)
print(f"GP\tDREW\t{i}\t{fps / step:g}")
