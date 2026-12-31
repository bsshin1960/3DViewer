"""STP 파일을 읽어 조립품 트리와 부품 메시로 바꾼다. 다른 형식은 meshfile.py가 읽는다."""
from dataclasses import dataclass, field
import math, os
import numpy as np
from OCP.STEPCAFControl import STEPCAFControl_Reader
from OCP.IFSelect import IFSelect_RetDone
from OCP.TDocStd import TDocStd_Document
from OCP.TCollection import TCollection_ExtendedString, TCollection_AsciiString
from OCP.XCAFDoc import XCAFDoc_DocumentTool as DT, XCAFDoc_ShapeTool as ST, XCAFDoc_ColorTool as CT, XCAFDoc_MaterialTool as MT, XCAFDoc_ColorSurf, XCAFDoc_ColorGen, XCAFDoc_ColorCurv
from OCP.TDF import TDF_LabelSequence, TDF_Label, TDF_Tool
from OCP.TDataStd import TDataStd_Name
from OCP.TopTools import TopTools_IndexedMapOfShape
from OCP.Quantity import Quantity_ColorRGBA, Quantity_TOC_sRGB
from OCP.TopExp import TopExp_Explorer
from OCP.TopAbs import TopAbs_FACE, TopAbs_EDGE, TopAbs_REVERSED
from OCP.TopoDS import TopoDS
from OCP.TopLoc import TopLoc_Location
from OCP.BRep import BRep_Tool
from OCP.BRepTools import BRepTools
from OCP.BRepMesh import BRepMesh_IncrementalMesh
from OCP.BRepAdaptor import BRepAdaptor_Curve
from OCP.GCPnts import GCPnts_QuasiUniformDeflection
from OCP.Bnd import Bnd_Box
from OCP.BRepBndLib import BRepBndLib

from .stepattrs import read_attributes
from .stepfile import read_pmi

class StepError(Exception): pass

@dataclass
class Part:
    key: str; name: str; label: object; override: tuple | None = None
    pts: np.ndarray | None = None; tris: np.ndarray | None = None
    counts: list = field(default_factory=list); colors: list = field(default_factory=list)   # 면별 삼각형 수·색(None=색 없음)
    wires: list = field(default_factory=list); lo: np.ndarray | None = None; hi: np.ndarray | None = None
    nrm: tuple | None = None; closed: bool = True                      # 메시 파일(STL·OBJ·GLB)에서 온 부품: 미리 구한 법선, 막힌 형상인지

@dataclass
class Node:
    name: str; part: str | None = None; matrix: np.ndarray | None = None
    children: list = field(default_factory=list); attrs: dict = field(default_factory=dict)
    def walk(self, depth=1, path=()):
        yield self, depth, path
        for i, c in enumerate(self.children): yield from c.walk(depth + 1, path + (i,))

@dataclass
class Model:
    root: Node; parts: dict; path: str; doc: object = None; pmi: list = field(default_factory=list); step_views: list = field(default_factory=list); info: dict = field(default_factory=dict)
    def stats(self):
        a = p = d = 0
        for n, k, _ in self.root.walk(): d = max(d, k); a += bool(n.children); p += n.part is not None
        return dict(assemblies=a, parts=p, unique_parts=len(self.parts), depth=d, triangles=sum(len(q.tris) for q in self.parts.values() if q.tris is not None))
    def placed(self):
        """(부품, 절대 위치 행렬) 목록."""
        out = []
        def rec(n, m):
            m = m if n.matrix is None else m @ n.matrix
            if n.part is not None: out.append((self.parts[n.part], m))
            for c in n.children: rec(c, m)
        rec(self.root, np.eye(4)); return out
    def pmi_places(self):
        """(Pmi, 붙일 노드, 절대 위치 행렬) - 제품 이름이 같은 노드마다 붙이고, 못 찾으면 맨 위에 붙인다."""
        at = {}
        def rec(n, m):
            m = m if n.matrix is None else m @ n.matrix; at.setdefault(n.name, []).append((n, m))
            for c in n.children: rec(c, m)
        rec(self.root, np.eye(4)); top = [(self.root, np.eye(4) if self.root.matrix is None else self.root.matrix)]
        return [(p, n, m) for p in self.pmi for n, m in (at.get(p.product) or top)]
    def bbox(self):
        lo, hi = np.full(3, np.inf), np.full(3, -np.inf)
        for p, m in self.placed():
            if p.lo is None: continue
            c = np.array([[(p.lo, p.hi)[i >> k & 1][k] for k in range(3)] for i in range(8)]) @ m[:3, :3].T + m[:3, 3]
            lo, hi = np.minimum(lo, c.min(0)), np.maximum(hi, c.max(0))
        if not np.isfinite(lo).all(): raise StepError("표시할 형상이 STP 파일에 없습니다.")
        return lo, hi
    def has_color(self):
        return any(c is not None for p in self.parts.values() for c in p.colors)

def label_name(l):
    if not l.IsAttribute(TDataStd_Name.GetID_s()): return ""      # 없는 속성을 FindAttribute로 찾으면 OCP가 강제 종료됨
    a = TDataStd_Name(); l.FindAttribute(TDataStd_Name.GetID_s(), a); return a.Get().ToExtString().strip()

def entry(l):
    s = TCollection_AsciiString(); TDF_Tool.Entry_s(l, s); return s.ToCString()

def seq(s): return [s.Value(i) for i in range(1, s.Length() + 1)]

def _color(l):
    q = Quantity_ColorRGBA()
    for t in (XCAFDoc_ColorSurf, XCAFDoc_ColorGen):
        if CT.GetColor_s(l, t, q):
            r = q.GetRGB(); v = r.Values(Quantity_TOC_sRGB); return (*[round(float(x), 4) for x in v], round(float(q.Alpha()), 4))
    return None

def attributes(doc, l):
    """STP에 든 레이어·밀도."""
    out = {}; lt = DT.LayerTool_s(doc.Main()); q = lt.GetLayers(l)
    if q is not None and q.Length(): out["레이어"] = ", ".join(q.Value(i).ToExtString() for i in range(1, q.Length() + 1))
    r = MT.GetDensityForShape_s(l)
    if r: out["밀도"] = f"{r:g}"
    return out

def _matrix(loc):
    if loc.IsIdentity(): return None
    t = loc.Transformation()
    m = np.eye(4); m[:3] = [[t.Value(i, j) for j in range(1, 5)] for i in range(1, 4)]
    return None if np.allclose(m, np.eye(4), atol=1e-12) else m

def read_model(path, progress=lambda f, m: None):
    """확장자에 맞는 방법으로 읽는다."""
    from .meshfile import is_mesh, read_mesh
    return read_mesh(path, progress) if is_mesh(path) else read_step(path, progress)

def read_step(path, progress=lambda f, m: None):
    if not os.path.isfile(path): raise StepError(f"파일이 없습니다: {path}")
    progress(0.02, "STP 파일을 읽는 중")
    doc = TDocStd_Document(TCollection_ExtendedString("step")); r = STEPCAFControl_Reader()
    for m in ("Color", "Name", "Layer", "Props"): getattr(r, f"Set{m}Mode")(True)
    for m in ("GDT", "View", "Meta"): getattr(r, f"Set{m}Mode")(False)      # stepfile·stepattrs에서 직접 읽음
    # 한글 등 유니코드 경로 문제를 피하려고 스트림으로 읽지 않고 UTF-8 이름을 그대로 넘긴다
    if r.ReadFile(str(path)) != IFSelect_RetDone: raise StepError("STP 파일을 읽을 수 없습니다. 파일이 손상되었거나 STP 형식이 아닙니다.")
    progress(0.15, "조립품 구조를 읽는 중")
    if not r.Transfer(doc): raise StepError("STP 형상을 변환하지 못했습니다.")
    st = DT.ShapeTool_s(doc.Main()); parts = {}; fs = TDF_LabelSequence(); st.GetFreeShapes(fs)
    try: extra = read_attributes(path)
    except Exception: extra = {}                             # 속성을 못 읽어도 형상 변환은 계속
    def build(l, inherited, guard):
        ref = TDF_Label(); isref = ST.GetReferredShape_s(l, ref); q = ref if isref else l
        nm = label_name(q) or label_name(l) or "이름 없는 형상"
        ov = (_color(l) if isref else None) or inherited          # 조립품에서 바꾼 색이 부품 색보다 우선
        n = Node(nm, matrix=_matrix(ST.GetLocation_s(l)) if isref else None)
        e = entry(q); n.attrs = {**attributes(doc, q), **extra.get(nm, {})}
        if ST.IsAssembly_s(q):
            if e in guard: raise StepError("조립품이 자기 자신을 포함하고 있습니다.")
            cs = TDF_LabelSequence(); ST.GetComponents_s(q, cs, False)
            n.children = [build(c, ov, guard | {e}) for c in seq(cs)]
        else:
            k = e if ov is None else f"{e}|{ov}"
            if k not in parts: parts[k] = Part(k, nm, q, ov)
            n.part = k
        return n
    tops = [build(l, None, frozenset()) for l in seq(fs)]
    if not tops: raise StepError("표시할 형상이 STP 파일에 없습니다.")
    root = tops[0] if len(tops) == 1 else Node(os.path.splitext(os.path.basename(path))[0], children=tops)
    m = Model(root, parts, str(path), doc)
    try: m.pmi, m.step_views, m.info = read_pmi(path)
    except Exception as e: m.info = dict(error=f"{type(e).__name__}: {e}")
    return m

def _poly(shape, defl):
    out = []; ex = TopExp_Explorer(shape, TopAbs_EDGE); seen = set()
    while ex.More():
        e = TopoDS.Edge_s(ex.Current()); ex.Next()
        if e in seen or BRep_Tool.Degenerated_s(e): continue
        seen.add(e)
        try:
            g = GCPnts_QuasiUniformDeflection(BRepAdaptor_Curve(e), defl)
            if g.IsDone() and g.NbPoints() > 1: out.append(np.array([[g.Value(i).X(), g.Value(i).Y(), g.Value(i).Z()] for i in range(1, g.NbPoints() + 1)]))
        except Exception: continue
    return out

def mesh_part(p, defl, angle):
    shape = ST.GetShape_s(p.label); BRepTools.Clean_s(shape); BRepMesh_IncrementalMesh(shape, defl, False, angle, True)
    base = _color(p.label); fm = TopTools_IndexedMapOfShape(); sub = {}; ss = TDF_LabelSequence(); ST.GetSubShapes_s(p.label, ss)
    for l in seq(ss):
        c = _color(l)
        if c is None: continue
        ex = TopExp_Explorer(ST.GetShape_s(l), TopAbs_FACE)
        while ex.More(): sub[fm.Add(ex.Current())] = c; ex.Next()
    P, T, cnt, col = [], [], [], []; n0 = 0; ex = TopExp_Explorer(shape, TopAbs_FACE); missing = 0
    while ex.More():
        f = TopoDS.Face_s(ex.Current()); ex.Next(); loc = TopLoc_Location(); t = BRep_Tool.Triangulation_s(f, loc)
        if t is None: missing += 1; continue
        a = np.array([(q.X(), q.Y(), q.Z()) for q in (t.Node(i) for i in range(1, t.NbNodes() + 1))])
        b = np.array([t.Triangle(i).Get() for i in range(1, t.NbTriangles() + 1)], dtype=np.int64).reshape(-1, 3) - 1
        m = _matrix(loc); flip = f.Orientation() == TopAbs_REVERSED
        if m is not None: a = a @ m[:3, :3].T + m[:3, 3]; flip ^= np.linalg.det(m[:3, :3]) < 0
        if flip: b = b[:, ::-1]
        P.append(a); T.append(b + n0); n0 += len(a); cnt.append(len(b)); col.append(p.override or sub.get(fm.FindIndex(f)) or base)
    if P:
        a, b = np.concatenate(P), np.concatenate(T)
        g = 2.0 ** math.floor(math.log2(max(defl, 1e-6) / 16))              # 2의 거듭제곱 격자: 정확도는 유지하고 용량은 줄임
        q = np.round(a / g).astype(np.int64); u, inv = np.unique(q, axis=0, return_inverse=True); b = inv.reshape(-1)[b]
        ok = (b[:, 0] != b[:, 1]) & (b[:, 1] != b[:, 2]) & (b[:, 0] != b[:, 2]); fid = np.repeat(np.arange(len(cnt)), cnt)[ok]
        c = np.bincount(fid, minlength=len(cnt)); keep = c > 0
        p.pts, p.tris, p.counts, p.colors = u * g, b[ok], c[keep].tolist(), [x for x, k in zip(col, keep) if k]
    if p.tris is None or not len(p.tris):
        p.tris = np.zeros((0, 3), np.int64); p.counts = []; p.colors = []; p.wires = _poly(shape, defl)
        a = np.concatenate(p.wires) if p.wires else None
    else: a = p.pts
    if a is not None: p.lo, p.hi = a.min(0), a.max(0)
    return missing

def normals(p, crease=.5):
    """면 안에서는 부드럽고 면 경계에서는 각이 서는 꼭짓점 법선. (법선 목록, 삼각형별 법선 번호)"""
    if p.nrm is not None: return p.nrm
    t = p.pts[p.tris]; e = t[:, [1, 2, 0]] - t; n = np.cross(e[:, 0], -e[:, 2]); n /= np.maximum(np.linalg.norm(n, axis=1), 1e-300)[:, None]
    u = e / np.maximum(np.linalg.norm(e, axis=2), 1e-300)[..., None]; ang = np.arccos(np.clip(-(u * u[:, [2, 0, 1]]).sum(2), -1, 1))
    key = np.repeat(np.arange(len(p.counts)), p.counts)[:, None] * len(p.pts) + p.tris; _, inv = np.unique(key, return_inverse=True); inv = inv.reshape(-1)
    acc = np.stack([np.bincount(inv, (n[:, None, k] * ang).reshape(-1)) for k in range(3)], 1); acc /= np.maximum(np.linalg.norm(acc, axis=1), 1e-300)[:, None]
    c = acc[inv]; f = np.repeat(n, 3, axis=0); c = np.where(((c * f).sum(1) < crease)[:, None], f, c)   # 한 면 안의 꺾인 곳은 삼각형 법선 사용
    q, i = np.unique(np.round(c * 512).astype(np.int64), axis=0, return_inverse=True); return q / 512.0, i.reshape(-1)

def diagonal(model):
    if model.doc is None: lo, hi = model.bbox(); return max(float(np.linalg.norm(hi - lo)), 1e-9)
    b = Bnd_Box(); fs = TDF_LabelSequence(); DT.ShapeTool_s(model.doc.Main()).GetFreeShapes(fs)
    for l in seq(fs): BRepBndLib.Add_s(ST.GetShape_s(l), b)
    return math.sqrt(b.SquareExtent()) if not b.IsVoid() else 1.0

def mesh_model(model, defl, angle_deg=20.0, progress=lambda f, m: None):
    if model.doc is None: return 0                           # 메시 파일은 이미 삼각형이다
    miss = 0; n = len(model.parts)
    for i, p in enumerate(model.parts.values()):
        miss += mesh_part(p, defl, math.radians(angle_deg))
        if i % 20 == 0: progress(0.2 + 0.5 * i / n, f"메시 변환 중 ({i + 1}/{n})")
    return miss
