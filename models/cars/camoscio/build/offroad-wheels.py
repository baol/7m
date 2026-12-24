# Off-road wheels for il Camoscio, the hatchback 4x4: a 12-sided tyre of the same size (radius 0.281, width 0.145: the
# physics' 145/80 R13), with six lugs standing on the outer shoulder and six cut-backs between them that run down to the rim, and
# the plain steel disc. 94 triangles. Runs in the open model (bridge) or in a background Blender; replaces the mesh of
# the four wheel nodes and leaves the nodes where they are.
import bpy, bmesh, math

def offroad_wheel_mesh(name, side, hub="c_A8ABAD", w=.0725, R=.281, rf=.178, c=.040, n=12):
    def mat(nm, rgb):
        m = bpy.data.materials.get(nm)
        if m is None:
            m = bpy.data.materials.new(nm); m.diffuse_color = (*rgb, 1); m.use_nodes = True
            b = m.node_tree.nodes.get("Principled BSDF")
            if b: b.inputs["Base Color"].default_value = (*rgb, 1)
        return m
    me = bpy.data.meshes.new(name); me.materials.append(mat("tyre", (.02, .02, .022))); me.materials.append(mat(hub, (.39, .41, .42)))
    bm = bmesh.new(); P = []
    for i in range(n):
        a = 2 * math.pi * i / n; cs, sn = math.cos(a), math.sin(a)
        P.append([bm.verts.new((side * x, r * cs, r * sn)) for x, r in ((-w, R), (w - c, R), (w, R), (w, rf))])
    co = bm.verts.new((side * (w - .045), 0, 0))
    def face(vs, mi=0):
        f = bm.faces.new(vs); f.material_index = mi; f.smooth = False
    for i in range(n):
        a, b = P[i], P[(i + 1) % n]
        face([a[0], b[0], b[1], a[1]])
        if i % 2 == 0: face([a[1], b[1], b[2], a[2]]); face([a[2], b[2], b[3], a[3]])      # a lug, its side down to the rim
        else: face([a[1], b[1], b[3], a[3]])                                                # the cut-back between two lugs, down to the rim too
        face([a[3], b[3], co], 1); face([a[1], a[2], a[3]])                                 # the disc; the lug's flank
    face([p[0] for p in P[::-1]])                                                            # the inner side: one flat face
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces); bmesh.ops.triangulate(bm, faces=bm.faces)
    bm.to_mesh(me); bm.free(); return me

if __name__ == "__main__" or bpy.data.objects.get("wheel_fl"):
    for side, names in ((1, ("wheel_fl", "wheel_rl")), (-1, ("wheel_fr", "wheel_rr"))):
        for nm in names:
            o = bpy.data.objects.get(nm)
            if o is None: continue
            old = o.data; o.data = offroad_wheel_mesh(nm, side)
            if old.users == 0: bpy.data.meshes.remove(old)
            print("OUT", nm, len(o.data.polygons), "triangles")
