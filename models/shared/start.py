# How a car's build opens the file it starts from, and takes parts out of another car's. Read by the build scripts (exec).
import bpy, os, tempfile
def open_start(path):
    """An empty scene with the parts of a .glb in it."""
    bpy.ops.wm.read_factory_settings(use_empty=True); bpy.ops.import_scene.gltf(filepath=path)
def parts_of(path, names):
    """The named objects of a finished car's .glb, linked nowhere yet. Blender takes single parts only out of a .blend, so
    a process of its own writes one into a folder that goes again; the scene that is open stays."""
    import subprocess
    if not os.path.exists(path): raise SystemExit("no %s: build that car first (models/README.md)" % path)
    with tempfile.TemporaryDirectory() as d:
        blend = os.path.join(d, "part.blend")
        subprocess.run([bpy.app.binary_path, "-b", "--factory-startup", "--python-exit-code", "1", "--python-expr",
            "import bpy; bpy.ops.wm.read_factory_settings(use_empty=True); bpy.ops.import_scene.gltf(filepath=%r); bpy.ops.wm.save_as_mainfile(filepath=%r)" % (path, blend)], check=True, stdout=subprocess.DEVNULL)
        with bpy.data.libraries.load(blend) as (src, dst): dst.objects = list(names)
        return dst.objects
