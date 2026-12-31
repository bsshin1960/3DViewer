"""prcwriter.dll(PRC 작성기) 연결."""
import ctypes as C, os, sys
import numpy as np

def _dll():
    base = getattr(sys, "_MEIPASS", None)
    p = os.path.join(base, "step3dpdf", "prcwriter.dll") if base else os.path.join(os.path.dirname(os.path.abspath(__file__)), "prcwriter.dll")
    d = C.CDLL(p); V, I, U, D, S = C.c_void_p, C.c_int, C.c_uint, C.c_double, C.c_char_p
    for n, r, a in (("prc_new", V, [C.c_wchar_p, D]), ("prc_free", None, [V]), ("prc_style", I, [V, D, D, D, D, D]),
                    ("prc_line_style", I, [V, D, D, D, D]), ("prc_part", I, [V, S, V]),
                    ("prc_mesh", I, [V, I, S, U, V, U, V, U, V, V, U, V, V, D, I]), ("prc_wire", I, [V, I, S, U, V, U, V, I]),
                    ("prc_occ", I, [V, S, I, U, V, V, U, V, V]), ("prc_unique", I, [V, I, V, I]), ("prc_finish", C.c_longlong, [V, I]), ("prc_raster", I, [I, I, U, V, V, V, V, I, V])):
        f = getattr(d, n); f.restype, f.argtypes = r, a
    return d

_D = None

def _a(x, t):
    return np.ascontiguousarray(x, dtype=t)

def raster(W, H, tri, rgb, nor, bg, outline, out):
    global _D
    _D = _D or _dll(); t, n = _a(tri, np.float32), _a(nor, np.float32)
    _D.prc_raster(W, H, len(t), t.ctypes.data, rgb.ctypes.data, n.ctypes.data, bg.ctypes.data, int(outline), out.ctypes.data)

class PrcFile:
    def __init__(self, path, unit_mm=1.0):
        global _D
        _D = _D or _dll()
        self.h = _D.prc_new(str(path), unit_mm)
        if not self.h: raise OSError(f"PRC 파일을 만들 수 없습니다: {path}")
        self._st = {}
    def style(self, rgba, glow=0.0):
        k = (*(round(float(v), 4) for v in rgba), glow)
        if k not in self._st: self._st[k] = _D.prc_style(self.h, *k)
        return self._st[k]
    def line_style(self, rgb, w):
        k = ("L", *rgb, w)
        if k not in self._st: self._st[k] = _D.prc_line_style(self.h, *rgb, w)
        return self._st[k]
    def part(self, name, lo, hi):
        b = _a([*lo, *hi], np.float64); return _D.prc_part(self.h, name.encode(), b.ctypes.data)
    def mesh(self, part, name, pts, tris, counts, styles, normals=None, nidx=None, crease=25.0, closed=True):
        p, t, c, s = _a(pts, np.float64), _a(tris, np.uint32), _a(counts, np.uint32), _a(styles, np.int32)
        assert int(c.sum()) == len(t) and len(c) == len(s) and (len(t) == 0 or int(t.max()) < len(p))
        n, q = (_a(normals, np.float64), _a(nidx, np.uint32)) if normals is not None else (np.zeros((0, 3)), t)
        return _D.prc_mesh(self.h, part, name.encode(), len(p), p.ctypes.data, len(t), t.ctypes.data, len(n), n.ctypes.data, q.ctypes.data, len(c), c.ctypes.data, s.ctypes.data, crease, int(closed))
    def wire(self, part, name, polylines, style):
        pts = np.concatenate(polylines); idx = []; k = 0
        for q in polylines: idx.append(len(q)); idx.extend(range(k, k + len(q))); k += len(q)
        p, i = _a(pts, np.float64), _a(idx, np.uint32)
        return _D.prc_wire(self.h, part, name.encode(), len(p), p.ctypes.data, len(i), i.ctypes.data, style)
    def occ(self, name, part=-1, sons=(), matrix=None, attrs=None):
        s = _a(list(sons) or [0], np.int32); m = None if matrix is None else _a(matrix, np.float64); at = list((attrs or {}).items())
        K = (C.c_char_p * max(1, len(at)))(*[str(a).encode() for a, _ in at]); W = (C.c_char_p * max(1, len(at)))(*[str(b).encode() for _, b in at])
        return _D.prc_occ(self.h, name.encode(), part, len(sons), s.ctypes.data, None if m is None else m.ctypes.data, len(at), K, W)
    def unique(self, occ):
        """PDF 뷰가 노드를 가리킬 때 쓰는 고유 이름"""
        b = C.create_string_buffer(65536); n = _D.prc_unique(self.h, occ, b, 65536); return b.raw[:n].decode("utf-8", "replace").split("\x01")      # 부품 자신, 그 안의 도형들
    def finish(self, root):
        n = _D.prc_finish(self.h, root); self.close()
        if n <= 0: raise OSError("PRC 파일을 저장하지 못했습니다.")
        return n
    def close(self):
        if self.h: _D.prc_free(self.h); self.h = None
