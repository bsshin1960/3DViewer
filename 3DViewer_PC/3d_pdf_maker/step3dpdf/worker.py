"""화면이 멈추지 않도록 STP 읽기와 변환을 맡는 별도 프로세스."""
import traceback

def tree(n): return (n.name, n.part is not None, [tree(c) for c in n.children], n.attrs)

def main(pipe):
    from .model import read_model, mesh_model, diagonal, StepError
    from .poster import Scene
    from . import convert as C
    model = scene = None; path = ""; send = lambda k, *a: pipe.send((k, *a)); prog = lambda f, m: send("progress", f, m)
    while True:
        try: cmd, *a = pipe.recv()
        except (EOFError, OSError): return
        try:
            if cmd == "load":
                path = a[0]; model = scene = None; m = read_model(path, prog); mesh_model(m, max(diagonal(m) / 2500, 1e-4), 25.0, prog); prog(.75, "미리보기를 준비하는 중")
                s = Scene(m); model, scene = m, s; send("loaded", path, scene, tree(m.root), m.stats(), dict(pmi=len(m.pmi), views=len(m.step_views), color=m.has_color(), mesh=m.doc is None, size=[float(v) for v in s.hi - s.lo], **m.info))
            elif cmd == "look" and model:
                c = C.color_function(model, a[0]); v, k = C.view_list(model, a[0], scene.lo, scene.hi); send("look", scene.colors(c), v, k, c.mode)
            elif cmd == "convert" and model: send("done", a[0], C.convert(path, a[0], a[1], prog, model))
        except (StepError, ValueError) as e: send("error", cmd, str(e))
        except Exception as e: send("error", cmd, f"예상하지 못한 오류: {type(e).__name__}: {e}\n{traceback.format_exc(limit=-3)}")
