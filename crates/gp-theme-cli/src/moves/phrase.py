# Run by Blender for gp (crates/gp-theme-cli/src/moves/phrase.rs): pieces
# of several motion-capture takes joined on a beat and drawn as one plain
# jointed figure, straight on, on a grey ground.
#   blender -b -P phrase.py -- SPEC.json OUT_DIR SIZE
# Each take plays at one steady speed, set from the usual spacing of its
# peaks and shifted so they fall on the beats on average. A take hands
# over to the next half a beat early, between two peaks, with a short
# ease. The phrase comes round: its end runs on into its start.
import bpy, sys, os, json, math
from mathutils import Vector

a = sys.argv[sys.argv.index("--") + 1:]
spec, out, size = json.load(open(a[0])), a[1], int(a[2])
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
Z = Vector((0, 0, 1))
OUT_FPS = spec["fps"]
beat = 60 / spec["bpm"]
ease = spec["ease"]

def fail(why):
    print("GP\tERROR\t" + why); sys.exit(0)

def norm(n):
    n = n.split(":")[-1].lower().replace("bip01", "")
    return "".join(c for c in n if c.isalnum())

SIDE = {"l": ("l", "left"), "r": ("r", "right")}
LIMB = ("thigh", "calf", "foot", "toe", "upper", "fore", "hand")

def rig_of(path):
    """A file's skeleton, its takes and its joints by gp's names."""
    before = set(bpy.data.objects)
    if path.lower().endswith(".bvh"):
        bpy.ops.import_anim.bvh(filepath=path, axis_forward='-Z', axis_up='Y', use_fps_scale=False,
                                update_scene_fps=True, update_scene_duration=True)
    else:
        bpy.ops.import_scene.fbx(filepath=path)
    new = [o for o in bpy.data.objects if o not in before]
    arms = [o for o in new if o.type == 'ARMATURE']
    if not arms: fail(f"no skeleton in {path}")
    arm = arms[0]
    for o in new:
        if o.type == 'MESH': bpy.data.objects.remove(o)
    acts = {ac.name.split("|")[1]: ac for ac in bpy.data.actions if ac.name.startswith(arm.name + "|") and "|" in ac.name}
    if not acts:
        cur = arm.animation_data.action if arm.animation_data else None
        acts = {os.path.splitext(os.path.basename(path))[0]: cur} if cur else {}
    by = {}
    for b in arm.data.bones: by.setdefault(norm(b.name), b.name)
    def find(*names):
        for n in names:
            if n in by: return by[n]
        return None
    def limb(s, *stems):
        return find(*[p + st for st in stems for p in SIDE[s]])
    head, pelvis = find("head"), find("pelvis", "hips", "hip")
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
    if lack: fail(f"the skeleton of {path} has no joint gp knows as: " + ", ".join(lack))
    trunk, b = [], arm.data.bones[head]
    while b and b.name != pelvis:
        trunk.append(b.name); b = b.parent
    trunk.append(pelvis); trunk.reverse()
    necks = [n for n in trunk if norm(n).startswith("neck")]
    chest = necks[0] if necks else trunk[-2]
    return dict(arm=arm, acts=acts, J=J, head=head, trunk=trunk, chest=chest, fps=sc.render.fps / sc.render.fps_base)

RIGS = {}
for p in spec["pieces"]:
    if p["file"] not in RIGS: RIGS[p["file"]] = rig_of(p["file"])

def grab(rig, ac, f):
    """The figure's joints at a frame of a take, by gp's names: the trunk
    as four points from the pelvis to the neck's foot, whatever bones the
    skeleton has there, so two skeletons' poses can be eased together."""
    arm = rig["arm"]
    if arm.animation_data.action != ac:
        arm.animation_data.action = ac
        if hasattr(arm.animation_data, "action_slot") and getattr(ac, "slots", None):
            arm.animation_data.action_slot = ac.slots[0]
    sc.frame_set(int(f), subframe=f - int(f))
    P = lambda n: (arm.matrix_world @ arm.pose.bones[n].head).copy()
    tr = rig["trunk"]; ci = tr.index(rig["chest"])
    line = [P(n) for n in tr[:ci + 1]]
    lens = [(line[i + 1] - line[i]).length for i in range(len(line) - 1)]; whole = sum(lens) or 1e-6
    def along(d):
        for i, l in enumerate(lens):
            if d <= l or i == len(lens) - 1: return line[i].lerp(line[i + 1], min(d / l, 1) if l > 1e-9 else 0)
            d -= l
        return line[-1]
    g = {f"t{k}": along(whole * k / 3) for k in range(4)}
    g["head"] = P(rig["head"])
    g["under"] = P(tr[-2])
    for s in "lr":
        for k in LIMB:
            n = rig["J"][s][k] or rig["J"][s]["foot"]
            g[s + k] = P(n)
    return g

def height(g):
    leg = (g["lthigh"] - g["lcalf"]).length + (g["lcalf"] - g["lfoot"]).length
    back = sum((g[f"t{k + 1}"] - g[f"t{k}"]).length for k in range(3)) + (g["head"] - g["t3"]).length
    return (leg + back) / 0.82

H = None
pieces, t0 = [], 0.0
for p in spec["pieces"]:
    rig = RIGS[p["file"]]
    if p["take"] not in rig["acts"]: fail(f"{p['file']} has no take {p['take']}")
    ac = rig["acts"][p["take"]]; FPS = rig["fps"]
    f0, f1 = ac.frame_range
    S = [grab(rig, ac, f0 + (f1 - f0) * k / 10) for k in range(11)]
    hh = height(S[0])
    if H is None: H = hh
    # where this take stands and faces
    c = sum((s["t0"] for s in S), Vector()) / 11
    fr = sum((Z.cross(s["rupper"] - s["lupper"]) for s in S), Vector()); fr.z = 0
    fr = fr.normalized() if fr.length > 1e-6 else Vector((0, -1, 0))
    right = fr.cross(Z); floor = min(min(s["ltoe"].z, s["rtoe"].z) for s in S)
    F = list(range(int(f0), int(f1) + 1)); G = [grab(rig, ac, f) for f in F]
    def ext(g):
        e = 0.0
        for sd in "lr":
            arm_ = (g[sd + "upper"] - g[sd + "fore"]).length + (g[sd + "fore"] - g[sd + "hand"]).length
            e += (g[sd + "hand"] - (g[sd + "upper"] - Vector((0, 0, arm_)))).length   # the hand from hanging at the side
            under = Vector((g[sd + "thigh"].x, g[sd + "thigh"].y, floor))
            e += (g[sd + "foot"] - under).length                                       # the foot from under the hip
        return e
    def bend(g):   # how far the knees are bent: the legs' length less the hip's height over each foot
        return sum((g[sd + "thigh"] - g[sd + "calf"]).length + (g[sd + "calf"] - g[sd + "foot"]).length
                   - (g[sd + "thigh"] - g[sd + "foot"]).length for sd in "lr")
    def found(kind):
        """A kind of peak's frames in the take, and how evenly they are spaced: 1 when every one would fall
        on its beat at one steady speed, near 0 when they keep no time."""
        if kind == "hands": sig = [(g["lhand"].z + g["rhand"].z) / 2 for g in G]
        elif kind == "knees": sig = [bend(g) for g in G]
        elif kind == "feet":   # a foot furthest from under its hip
            sig = [sum((g[sd + "foot"] - Vector((g[sd + "thigh"].x, g[sd + "thigh"].y, floor))).length for sd in "lr") for g in G]
        elif kind == "step":   # a foot coming down fastest: it lands a moment later
            sig = [0.0] + [sum(max(0.0, G[i - 1][sd + "foot"].z - G[i][sd + "foot"].z) for sd in "lr") for i in range(1, len(G))]
        elif kind == "low": sig = [-g["t0"].z for g in G]
        elif kind == "high": sig = [g["t0"].z for g in G]
        else: sig = [ext(g) for g in G]
        n = len(sig); sm = [sum(sig[(i + d) % n] for d in (-2, -1, 0, 1, 2)) / 5 for i in range(n)]
        mu = sum(sm) / n; z = [x - mu for x in sm]
        def acf(L): return sum(z[i] * z[(i + L) % n] for i in range(n))
        lo, hi = int(FPS * 0.3), max(int(FPS * 0.3) + 2, min(n // 2, int(FPS * 4)))
        per = max(range(lo, hi), key=acf) if n > 2 * lo else n
        gap = max(2, int(per * 0.6)); pk = []
        thr = mu + 0.25 * (max(sm) - mu)
        for i in sorted(range(n), key=lambda i: -sm[i]):
            if sm[i] < thr: break
            if all(min(abs(i - j), n - abs(i - j)) >= gap for j in pk): pk.append(i)
        pk = sorted(pk) or [0]
        Pm = n / len(pk)
        ang = [2 * math.pi * ((q - i * Pm) % Pm) / Pm for i, q in enumerate(pk)]
        even = math.hypot(sum(map(math.sin, ang)), sum(map(math.cos, ang))) / len(ang)
        return pk, ang, even
    kind = p["peak"]
    all_ = {k: found(k) for k in ("feet", "knees", "step", "low", "extend")}
    def best(ks):
        ks = [k for k in ks if len(all_[k][0]) >= 3] or list(ks)
        return max(ks, key=lambda k: all_[k][2])
    # how evenly the legs keep time, whatever kind of peak the piece is timed by: a take timed by its arms
    # whose legs keep other time drifts off the beat to the eye
    legs = all_[best(("feet", "knees", "step"))][2]
    if kind == "auto":
        # the legs keep a dance's time: the kind of them whose peaks are most evenly spaced, of three peaks
        # or more; when none of them is even, the most even of every kind
        kind = best(("feet", "knees", "step"))
        if all_[kind][2] < 0.85: kind = best(all_)
    pk, ang, even = found(kind)
    n = len(G)
    own = n / len(pk) / FPS                       # seconds between its peaks at its own speed
    every = p.get("every") or min((0.5, 1.0, 2.0, 4.0), key=lambda r: abs(math.log(own / (r * beat))))
    Pm = n / len(pk)
    ph0 = (math.atan2(sum(map(math.sin, ang)), sum(map(math.cos, ang))) % (2 * math.pi)) / (2 * math.pi) * Pm
    speed = own / (every * beat)
    print(f"GP\tPIECE\t{p['take']}\t{len(pk)}\t{own:.3f}\t{every:g}\t{speed:.3f}\t{even:.2f}\t{kind}\t{legs:.2f}")
    pieces.append(dict(rig=rig, ac=ac, f0=f0, f1=f1, fps=FPS, ph0=ph0, spd=speed, t0=t0, t1=t0 + p["beats"] * beat,
                       T=every * beat, hold=p.get("hold") or 0.0,
                       c=c, fr=fr, right=right, floor=floor, k=H / hh))
    t0 += p["beats"] * beat
total = t0
if spec.get("measure"):
    sys.exit(0)

def pose_of(pc, t):
    span = pc["f1"] - pc["f0"] + 1
    # hold: he lingers at each peak and moves faster between two, by this share; the peaks stay on the beats
    u = t - pc["t0"]; u -= pc["hold"] * pc["T"] / (2 * math.pi) * math.sin(2 * math.pi * u / pc["T"])
    g = grab(pc["rig"], pc["ac"], pc["f0"] + (pc["ph0"] + u * pc["spd"] * pc["fps"]) % (span - 1))
    return {n: Vector(((v - pc["c"]).dot(pc["right"]), (v - pc["c"]).dot(pc["fr"]), v.z - pc["floor"])) * pc["k"] for n, v in g.items()}

def pose_at(t):
    sh = ease if spec.get("lands") else beat / 2
    u = (t + sh) % total
    i = next(k for k, pc in enumerate(pieces) if u < pc["t1"] or k == len(pieces) - 1)
    A = pose_of(pieces[i], t - total if u < sh and t > total / 2 else t)
    since = u - pieces[i]["t0"]
    # the take before eases into this one; a phrase of one take eases into itself where it comes round
    if since < ease:
        w = since / ease; w = w * w * (3 - 2 * w)
        # past the phrase's end the last take runs on, over the first frames of the next round too
        B = pose_of(pieces[i - 1], t + total if i == 0 and t < total / 2 else t)
        A = {n: B[n].lerp(A[n], w) for n in A}
    return A

frames = int(round(total * OUT_FPS))
poses = [pose_at(i / OUT_FPS) for i in range(frames)]

# The figure's build against a person's: a character of another build is driven by a figure of its own, so
# the video model copies the figure and makes up less.
B = spec.get("build") or {}
bl = lambda k: B.get(k) or 1.0
LEGS, ARMS, TRUNK, HEAD, WIDE, LIMBS, TAIL = bl("legs"), bl("arms"), bl("trunk"), bl("head"), bl("width"), bl("limbs"), B.get("tail") or 0.0
TAIL_N, TAIL_LAG = 5, 0.05   # the tail's joints past its root, and how late each follows the one before, in seconds

def built(g):
    """A pose in the build: each limb as long as the build says from where it joins the trunk. The hips drop
    with shorter legs and travel as much less, so the feet still meet the floor and don't slide."""
    n = {"t0": g["t0"] * LEGS}
    for k in range(1, 4): n[f"t{k}"] = n[f"t{k - 1}"] + (g[f"t{k}"] - g[f"t{k - 1}"]) * TRUNK
    for k in ("under", "head"): n[k] = n["t3"] + (g[k] - g["t3"]) * TRUNK
    for s in "lr":
        off = g[s + "thigh"] - g["t0"]
        n[s + "thigh"] = n["t0"] + Vector((off.x * WIDE, off.y * WIDE, off.z * LEGS))
        for a, b in (("thigh", "calf"), ("calf", "foot"), ("foot", "toe")):
            n[s + b] = n[s + a] + (g[s + b] - g[s + a]) * LEGS
        n[s + "upper"] = n["t3"] + (g[s + "upper"] - g["t3"]) * WIDE
        for a, b in (("upper", "fore"), ("fore", "hand")):
            n[s + b] = n[s + a] + (g[s + b] - g[s + a]) * ARMS
    return n

if B:
    poses = [built(g) for g in poses]
if TAIL:
    # The tail hangs out to the figure's left (its right when the build's tail is under 0), low and a little behind, its tip turned up. Each joint is
    # where it would hang from the hips of a moment before, so it swings after them and comes round.
    lag = max(1, int(round(TAIL_LAG * OUT_FPS)))
    for i, g in enumerate(poses):
        f = Z.cross(g["rupper"] - g["lupper"]); f.z = 0
        f = f.normalized() if f.length > 1e-6 else Vector((0, 1, 0))
        side = Z.cross(f)
        g["tail0"] = g["t0"] - f * .06 * H * WIDE
        for k in range(1, TAIL_N + 1):
            u = k / TAIL_N; was = poses[(i - k * lag) % frames]["t0"]
            rest = (side * .75 * u * (1 if TAIL > 0 else -1) - f * .3 * u + Z * (.55 * u * u - .35 * u)) * abs(TAIL) * H
            g[f"tail{k}"] = g["tail0"] + rest + (was - g["t0"]) * u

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
for k in range(3): seg(f"t{k}", f"t{k + 1}", .088 * WIDE)
seg("t3", "head", .035 * WIDE)
for s in "lr":
    seg("t0", s + "thigh", .06 * LIMBS); seg(s + "thigh", s + "calf", .055 * LIMBS, True); seg(s + "calf", s + "foot", .042 * LIMBS, True)
    seg(s + "foot", s + "toe", .03 * LIMBS)
    seg("t3", s + "upper", .045 * LIMBS); seg(s + "upper", s + "fore", .036 * LIMBS, True); seg(s + "fore", s + "hand", .03 * LIMBS, True)
    balls.append((s + "hand", ob("sph", .036 * H * LIMBS, body)))
if TAIL:
    for k in range(TAIL_N): seg(f"tail{k}", f"tail{k + 1}", .03 - .003 * k)
skull = ob("sph", .07 * H * HEAD, body); nose = ob("sph", .02 * H * HEAD, dark)
def skull_at(g):
    up = g["head"] - g["under"]
    up = up.normalized() if up.length > 1e-6 else Z
    return g["head"] + up * .055 * H * HEAD

# the box that holds him through the phrase; he faces +y, seen from there
pts = [v for g in poses for v in list(g.values()) + [skull_at(g)]]
xs = [p.x for p in pts]; zs = [p.z for p in pts]
m = .12 * H * max(1.0, HEAD, WIDE)
# half as wide again: a character driven by it is often wider than the figure
wide, tall = (max(xs) - min(xs)) * 1.5 + 2 * m, max(zs) - min(zs) + 2 * m
span = max(wide, tall, 1.3 * H)
look = Vector(((max(xs) + min(xs)) / 2, 0, min(zs) - m + span / 2 if tall >= wide else (max(zs) + min(zs)) / 2))
cam_d = bpy.data.cameras.new("cam"); cam_d.type = 'ORTHO'; cam_d.ortho_scale = span
cam_d.clip_end = 1000 * H
cam = bpy.data.objects.new("cam", cam_d); sc.collection.objects.link(cam); sc.camera = cam
cam.location = look + Vector((0, 20 * H, 0))
cam.rotation_euler = (look - cam.location).to_track_quat('-Z', 'Y').to_euler()
w = bpy.data.worlds.new("w"); w.color = (0.21, 0.21, 0.21); sc.world = w
sc.render.engine = 'BLENDER_WORKBENCH'
sh = sc.display.shading; sh.light = 'STUDIO'; sh.color_type = 'MATERIAL'; sh.show_cavity = True
sc.render.resolution_x = size; sc.render.resolution_y = size; sc.render.resolution_percentage = 100
sc.render.image_settings.file_format = 'PNG'; sc.view_settings.view_transform = 'Standard'
for i, g in enumerate(poses):
    for x, y, o in segs:
        pa, pb = g[x], g[y]; d = pb - pa
        o.location = (pa + pb) / 2; o.scale = (1, 1, max(d.length, 1e-4))
        if d.length > 1e-6: o.rotation_quaternion = d.to_track_quat('Z', 'Y')
    for j, o in balls: o.location = g[j]
    skull.location = skull_at(g)
    f = Z.cross(g["rupper"] - g["lupper"]); f.z = 0
    nose.location = skull.location + (f.normalized() if f.length > 1e-6 else Vector((0, 1, 0))) * .07 * H * HEAD
    sc.render.filepath = os.path.join(out, f"{i + 1:05d}.png")
    bpy.ops.render.render(write_still=True)
print(f"GP\tDREW\t{frames}\t{OUT_FPS:g}")
