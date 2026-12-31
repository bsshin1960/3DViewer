"""STP 본문 해석기: PMI(치수·공차·데이텀 표시)와 저장 뷰를 읽는다.
OpenCASCADE의 PMI 연결이 파이썬에서 불안정해 본문을 직접 해석한다."""
import re, math
from dataclasses import dataclass, field
import numpy as np
from .stepattrs import decode

class Ref(str): pass
class Enum(str): pass
_TOK = re.compile(r"\s*(?:/\*.*?\*/\s*)*(?:(#\d+)|'((?:[^']|'')*)'|([-+]?\d+\.?\d*(?:[Ee][-+]?\d+)?)|\.([A-Z0-9_]+)\.|([A-Z_][A-Z0-9_]*)|(\"[0-9A-F]*\")|([(),$*]))", re.S)
_STM = re.compile(r"#(\d+)\s*=\s*((?:[^';]|'(?:[^']|'')*')*);")

def parse(s):
    """'A(1,2)' → [('A',[1,2])], '(A(1)B(2))' → [('A',[1]),('B',[2])]"""
    pos = 0; toks = []
    while True:
        m = _TOK.match(s, pos)
        if not m: break
        pos = m.end(); toks.append((m.lastindex, m[m.lastindex]))
    i = 0
    def args():
        nonlocal i
        out = []                                              # toks[i-1] == '('
        while i < len(toks):
            k, v = toks[i]; i += 1
            if k == 7:
                if v == ")": return out
                if v == "(": out.append(args())
                elif v in "$*": out.append(None)
            elif k == 1: out.append(Ref(v[1:]))
            elif k == 2: out.append(decode(v))
            elif k == 3: out.append(float(v) if any(c in v for c in ".Ee") else int(v))
            elif k == 4: out.append(Enum(v))
            elif k == 5:
                if i < len(toks) and toks[i] == (7, "("): i += 1; out.append((v, args()))
        return out
    if toks and toks[0] == (7, "("): i = 1; return [q for q in args() if isinstance(q, tuple)]
    if len(toks) > 1 and toks[0][0] == 5: i = 2; return [(toks[0][1], args())]
    return []

@dataclass(eq=False)
class Pmi:
    name: str; lines: list = field(default_factory=list); tris: list = field(default_factory=list)   # 폴리라인, (n,3,3) 삼각형
    color: tuple = (0, 0, 0); attrs: dict = field(default_factory=dict); product: str | None = None; ids: set = field(default_factory=set)

@dataclass(eq=False)
class StepView:
    name: str; origin: np.ndarray; x: np.ndarray; y: np.ndarray; z: np.ndarray; box: tuple | None; items: set = field(default_factory=set); pmi: list = field(default_factory=list)

KIND = {"DIMENSIONAL_SIZE": "크기 치수", "DIMENSIONAL_LOCATION": "위치 치수", "DIRECTED_DIMENSIONAL_LOCATION": "위치 치수", "ANGULAR_LOCATION": "각도 치수", "ANGULAR_SIZE": "각도 치수",
        "DIMENSIONAL_SIZE_WITH_DATUM_FEATURE": "크기 치수", "DIMENSIONAL_SIZE_WITH_PATH": "크기 치수", "DATUM": "데이텀", "DATUM_FEATURE": "데이텀", "DATUM_TARGET": "데이텀 표적", "PLACED_DATUM_TARGET_FEATURE": "데이텀 표적",
        "POSITION_TOLERANCE": "위치도", "FLATNESS_TOLERANCE": "평면도", "STRAIGHTNESS_TOLERANCE": "진직도", "ROUNDNESS_TOLERANCE": "진원도", "CYLINDRICITY_TOLERANCE": "원통도", "PERPENDICULARITY_TOLERANCE": "직각도",
        "PARALLELISM_TOLERANCE": "평행도", "ANGULARITY_TOLERANCE": "경사도", "LINE_PROFILE_TOLERANCE": "선의 윤곽도", "SURFACE_PROFILE_TOLERANCE": "면의 윤곽도", "CIRCULAR_RUNOUT_TOLERANCE": "원주 흔들림",
        "TOTAL_RUNOUT_TOLERANCE": "온 흔들림", "CONCENTRICITY_TOLERANCE": "동심도", "COAXIALITY_TOLERANCE": "동축도", "SYMMETRY_TOLERANCE": "대칭도"}
OCC = ("TESSELLATED_ANNOTATION_OCCURRENCE", "ANNOTATION_CURVE_OCCURRENCE", "ANNOTATION_FILL_AREA_OCCURRENCE", "DRAUGHTING_ANNOTATION_OCCURRENCE", "ANNOTATION_OCCURRENCE", "LEADER_CURVE", "TERMINATOR_SYMBOL")
COLOR = {"red": (1, 0, 0), "green": (0, .6, 0), "blue": (0, 0, 1), "yellow": (1, 1, 0), "magenta": (1, 0, 1), "cyan": (0, 1, 1), "black": (0, 0, 0), "white": (1, 1, 1)}

class Step:
    def __init__(self, text): self.raw = {m[1]: m[2].strip() for m in _STM.finditer(text)}; self.c = {}; self.skipped = {}
    def ent(self, r):
        if r not in self.c: self.c[r] = dict(parse(self.raw.get(r, "")))
        return self.c[r]
    def of(self, *types):
        p = re.compile(r"(?:^|[^A-Z0-9_])(?:" + "|".join(types) + r")\s*\("); return [i for i, s in self.raw.items() if p.search(re.sub(r"'(?:[^']|'')*'", "''", s[:4000]))]
    def name(self, r):
        e = self.ent(r)
        if "REPRESENTATION_ITEM" in e and e["REPRESENTATION_ITEM"]: return e["REPRESENTATION_ITEM"][0] or ""
        a = next(iter(e.values()), []); return a[0] if a and isinstance(a[0], str) and not isinstance(a[0], (Ref, Enum)) else ""
    def refs(self, a):
        for v in a:
            if isinstance(v, Ref): yield v
            elif isinstance(v, tuple): yield from self.refs(v[1])
            elif isinstance(v, list): yield from self.refs(v)
    def pt(self, r):
        e = self.ent(r); return np.array(next(iter(e.values()))[-1], float)
    def axis(self, r):
        a = self.ent(r).get("AXIS2_PLACEMENT_3D") or [None] * 4; o = self.pt(a[1]) if a[1] else np.zeros(3)
        z = self.pt(a[2]) if a[2] else np.array([0, 0, 1.]); z = z / np.linalg.norm(z); x = self.pt(a[3]) if a[3] else np.eye(3)[int(np.argmin(abs(z)))]
        x = x - z * (x @ z); x /= np.linalg.norm(x); return o, x, np.cross(z, x), z
    # ── 단위 ──
    def unit(self, r, depth=0):
        """길이 단위 → mm 배율, 길이 단위가 아니면 None"""
        e = self.ent(r)
        if "LENGTH_UNIT" not in e and "CONVERSION_BASED_UNIT" not in e or "PLANE_ANGLE_UNIT" in e or depth > 4: return None
        if "SI_UNIT" in e: return {"MILLI": 1., "CENTI": 10., "DECI": 100., "KILO": 1e6, "MICRO": 1e-3, None: 1000.}.get(e["SI_UNIT"][0], 1.) if "METRE" in e["SI_UNIT"] else None
        if "CONVERSION_BASED_UNIT" in e:
            q = next(iter(self.ent(e["CONVERSION_BASED_UNIT"][1]).values()), None)
            if q and isinstance(q[0], tuple): return float(q[0][1][0]) * (self.unit(q[1], depth + 1) or 1.)
        return None
    def scale(self, ctx):
        for u in self.refs(self.ent(ctx).get("GLOBAL_UNIT_ASSIGNED_CONTEXT", [])) if ctx else ():
            s = self.unit(u)
            if s: return s
        return None
    # ── 모양 ──
    def coords(self, r): return np.array(self.ent(r)["COORDINATES_LIST"][-1], float).reshape(-1, 3)
    def curve(self, r, defl):
        e = self.ent(r)
        if "POLYLINE" in e: return np.array([self.pt(p) for p in e["POLYLINE"][-1]])
        if "TRIMMED_CURVE" in e:
            _, base, t1, t2, sense, _ = e["TRIMMED_CURVE"]; b = self.ent(base); P = [next((self.pt(q) for q in t if isinstance(q, Ref)), None) for t in (t1, t2)]; U = [next((q[1][0] for q in t if isinstance(q, tuple)), None) for t in (t1, t2)]
            if "LINE" in b:
                if P[0] is None or P[1] is None:
                    o = self.pt(b["LINE"][1]); v = self.ent(b["LINE"][2])["VECTOR"]; d = self.pt(v[1]); d = d / np.linalg.norm(d) * v[2]; P = [o + d * u for u in U]
                return np.array(P)
            if "CIRCLE" in b:
                o, x, y, z = self.axis(b["CIRCLE"][1]); R = b["CIRCLE"][2]
                if P[0] is not None and P[1] is not None: A = [math.atan2((p - o) @ y, (p - o) @ x) for p in P]
                else: k = math.pi / 180 if max(abs(u) for u in U) > 2 * math.pi + 1e-6 else 1.; A = [u * k for u in U]
                a0, a1 = A if sense == "T" else A[::-1]
                if a1 <= a0 + 1e-9: a1 += 2 * math.pi
                t = np.linspace(a0, a1, max(4, int((a1 - a0) / .2) + 2))[:, None]; q = o + R * (np.cos(t) * x + np.sin(t) * y); return q if sense == "T" else q[::-1]
        if "CIRCLE" in e: o, x, y, _ = self.axis(e["CIRCLE"][1]); t = np.linspace(0, 2 * math.pi, 33)[:, None]; return o + e["CIRCLE"][2] * (np.cos(t) * x + np.sin(t) * y)
        if "COMPOSITE_CURVE" in e:
            out = []
            for s in e["COMPOSITE_CURVE"][1]:
                a = self.ent(s)["COMPOSITE_CURVE_SEGMENT"]; q = self.curve(a[2], defl)
                if q is None: return None
                out.append(q if a[1] == "T" else q[::-1])
            return np.concatenate(out)
        return None
    def shape(self, r, p, seen=()):
        """도형 항목 r을 Pmi p에 더한다."""
        if r in seen: return
        e = self.ent(r); n0, m0 = len(p.lines), len(p.tris)
        for k in ("TESSELLATED_GEOMETRIC_SET", "GEOMETRIC_CURVE_SET", "GEOMETRIC_SET", "ANNOTATION_FILL_AREA"):
            if k in e:
                for q in self.refs(e[k]): self.shape(q, p, (*seen, r))
                break
        else:
            if "TESSELLATED_CURVE_SET" in e:
                a = e["TESSELLATED_CURVE_SET"]; c = self.coords(next(self.refs(a))); p.lines += [c[np.array(s) - 1] for s in a[-1] if len(s) > 1]
            elif "COMPLEX_TRIANGULATED_SURFACE_SET" in e or "TRIANGULATED_SURFACE_SET" in e:
                x = "COMPLEX_TRIANGULATED_SURFACE_SET" in e; a = e["COMPLEX_TRIANGULATED_SURFACE_SET" if x else "TRIANGULATED_SURFACE_SET"]; i0 = next(i for i, v in enumerate(a) if isinstance(v, Ref)); c = self.coords(a[i0]); pn = a[i0 + 3]
                if pn: c = c[np.array(pn) - 1]
                if x: T = [(s[i], s[i + 1 + i % 2], s[i + 2 - i % 2]) for s in a[i0 + 4] or () for i in range(len(s) - 2)] + [(s[0], s[i], s[i + 1]) for s in a[i0 + 5] or () for i in range(1, len(s) - 1)]
                else: T = a[i0 + 4]
                if T: p.tris.append(c[np.array(T) - 1])
            elif not any(k in e for k in ("CARTESIAN_POINT", "AXIS2_PLACEMENT_3D", "PLANE")):
                q = self.curve(r, 0.1)
                if q is not None: p.lines.append(q)
                else: k = next(iter(e), "?"); self.skipped[k] = self.skipped.get(k, 0) + 1
        loc = e.get("REPOSITIONED_TESSELLATED_ITEM")
        if loc:
            o, x, y, z = self.axis(next(self.refs(loc))); M = np.stack([x, y, z])
            p.lines[n0:] = [q @ M + o for q in p.lines[n0:]]; p.tris[m0:] = [q @ M + o for q in p.tris[m0:]]
    def color(self, r, depth=0):
        e = self.ent(r)
        if "COLOUR_RGB" in e: return tuple(float(v) for v in e["COLOUR_RGB"][-3:])
        if "DRAUGHTING_PRE_DEFINED_COLOUR" in e: return COLOR.get(str(e["DRAUGHTING_PRE_DEFINED_COLOUR"][0]).lower())
        if depth < 8:
            for a in e.values():
                for q in self.refs(a):
                    c = self.color(q, depth + 1)
                    if c: return c
        return None
    def occ(self, r):
        """표시 항목 → (이름, 스타일 목록, 도형)"""
        e = self.ent(r); a = e.get("STYLED_ITEM") or next((e[k] for k in OCC if e.get(k)), None)
        if not a: return None
        q = [v for v in a if isinstance(v, (list, Ref))]; st = next((v for v in q if isinstance(v, list)), []); it = next((v for v in q if isinstance(v, Ref)), None); return self.name(r), st, it

def read_pmi(path):
    """(Pmi 목록, StepView 목록, 읽지 못한 항목 수) - 길이는 모두 mm"""
    with open(path, "rb") as f: b = f.read()
    if b"CAMERA_MODEL_D3" not in b and b"ANNOTATION" not in b: return [], [], {}
    try: t = b.decode("utf-8")
    except UnicodeDecodeError: t = b.decode("cp949", "replace")
    s = Step(t); dms = {i: next((s.ent(i)[k] for k in ("REPRESENTATION", "DRAUGHTING_MODEL", "TESSELLATED_SHAPE_REPRESENTATION") if s.ent(i).get(k)), None) for i in s.of("DRAUGHTING_MODEL")}
    dms = {i: a for i, a in dms.items() if a}; sc = next((q for q in (s.scale(a[-1]) for a in dms.values()) if q), None) or next((q for q in (s.scale(i) for i in s.of("GLOBAL_UNIT_ASSIGNED_CONTEXT")) if q), 1.)
    # 제품 연결: 도면 모델 → 형상 표현 → 제품 이름
    sdr = {}
    for i in s.of("SHAPE_DEFINITION_REPRESENTATION"):
        d, rep = list(s.refs(next(iter(s.ent(i).values()))))[:2]; sdr[rep] = d
    def product(rep):
        try:
            pd = next(s.refs(s.ent(sdr[rep])["PRODUCT_DEFINITION_SHAPE"])); fo = next(s.refs(next(iter(s.ent(pd).values())))); pr = next(s.refs(next(iter(s.ent(fo).values())))); a = s.ent(pr)["PRODUCT"]; return (a[1] or a[0]).strip()
        except (KeyError, StopIteration): return None
    rel = {}
    for i in s.of("MECHANICAL_DESIGN_AND_DRAUGHTING_RELATIONSHIP"):
        q = list(s.refs(next(a for a in s.ent(i).values() if a)))
        if len(q) == 2: rel.setdefault(q[0], q[1])
    srr = {}
    for i in s.of("SHAPE_REPRESENTATION_RELATIONSHIP"):
        q = [v for v in s.refs(next((a for a in s.ent(i).values() if a), []))]
        if len(q) == 2 and "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION" not in s.ent(i): srr.setdefault(q[0], []).append(q[1]); srr.setdefault(q[1], []).append(q[0])
    def owner(d):
        todo, seen = [d], set()
        while todo and len(seen) < 30:
            d = todo.pop(0)
            if d in seen: continue
            seen.add(d); n = product(d)
            if n: return n
            todo += ([rel[d]] if d in rel else []) + srr.get(d, [])
        return None
    out, by = [], {}; used = set(); content = {}
    def add(key, name, members, prod=None):
        p = Pmi(name or "PMI", ids={key, *members}, product=prod); col = None
        for m in members:
            o = s.occ(m)
            if not o or not o[2]: continue
            s.shape(o[2], p); col = col or next((c for c in (s.color(q) for q in o[1] if isinstance(q, Ref)) if c), None); used.add(m)
        if not (p.lines or p.tris): return
        p.color = col or (0, 0, 0); p.lines = [q * sc for q in p.lines]; p.tris = [q * sc for q in p.tris]; out.append(p)
        for k in p.ids: by[k] = p
    owners = {}
    for i, a in dms.items():
        o = owner(i)
        for q in s.refs(a[:-1]): owners.setdefault(q, o)
    for i in s.of("DRAUGHTING_CALLOUT", "DRAUGHTING_ELEMENTS"):
        e = s.ent(i); a = e.get("DRAUGHTING_CALLOUT") or e.get("DRAUGHTING_ELEMENTS") or []; add(i, s.name(i), [q for q in s.refs(a) if s.occ(q)], owners.get(i))
    for i in s.of(*OCC):
        if i not in used and s.occ(i): add(i, s.name(i), [i], owners.get(i))
    # 의미 정보(종류와 값)
    val = {}
    def num(r):
        for k, a in s.ent(r).items():
            for v in a:
                if isinstance(v, tuple) and v[0].endswith("MEASURE") and v[1] and isinstance(v[1][0], (int, float)): return v[1][0], next((q for q in s.refs(a)), None)
        return None
    def show(r):
        q = num(r)
        if not q: return None
        u = s.unit(q[1]) if q[1] else None; return f"{q[0]:.6g}" + (" mm" if u == 1 else " in" if u and abs(u - 25.4) < 1e-6 else "")
    for i in s.of("DIMENSIONAL_CHARACTERISTIC_REPRESENTATION"):
        d, rep = s.ent(i)["DIMENSIONAL_CHARACTERISTIC_REPRESENTATION"]; e = s.ent(rep); a = e.get("SHAPE_DIMENSION_REPRESENTATION") or e.get("REPRESENTATION")
        if a: val[d] = [q for q in (show(r) for r in (a[1] or []) if isinstance(r, Ref)) if q]
    for i in s.of("DRAUGHTING_MODEL_ITEM_ASSOCIATION", "DRAUGHTING_MODEL_ITEM_ASSOCIATION_WITH_PLACEHOLDER"):
        a = next(iter(s.ent(i).values())); r = [v for v in a if isinstance(v, Ref)]
        if len(r) < 3 or r[2] not in by: continue
        e = s.ent(r[0]); k = next((KIND[q] for q in e if q in KIND), None); p = by[r[2]]
        if not k: continue
        p.attrs.setdefault("종류", k)
        if r[0] in val and val[r[0]]: p.attrs.setdefault("값", " / ".join(val[r[0]]))
        g = e.get("GEOMETRIC_TOLERANCE") or (next(iter(e.values())) if k.endswith(("도", "흔들림")) else None)
        if g and len(g) > 2 and isinstance(g[2], Ref) and show(g[2]): p.attrs.setdefault("공차", show(g[2]))
    # 저장 뷰
    views = []
    for i in s.of("CAMERA_MODEL_D3", "CAMERA_MODEL_D3_MULTI_CLIPPING"):
        e = s.ent(i); a = e.get("CAMERA_MODEL_D3") or e.get("CAMERA_MODEL_D3_MULTI_CLIPPING") or []; r = [v for v in s.refs(a)]
        if len(r) < 2: continue
        try:
            o, x, y, z = s.axis(r[0]); vv = s.ent(r[1])["VIEW_VOLUME"]; bx = s.ent(vv[-1]).get("PLANAR_BOX"); box = None
            if bx and bx[1] > 0 and bx[2] > 0:
                q = s.ent(bx[3]); c = np.zeros(2)
                pl = next(iter(q.values()), None)
                if pl and pl[1]: c = s.pt(pl[1])[:2]
                box = (bx[1] * sc, bx[2] * sc, float(c[0]) * sc, float(c[1]) * sc)
        except (KeyError, StopIteration, TypeError, IndexError): continue
        nm = s.name(i); v = StepView(nm, o * sc, x, y, z, box)
        for d, m in dms.items():
            q = set(s.refs(m[:-1]))
            if i in q and len(q) > 1:
                v.name = v.name or str(m[0] or ""); hit = [p for p in out if p.ids & q]; v.pmi += [p for p in hit if p not in v.pmi]
        v.name = v.name or f"저장 뷰 {len(views) + 1}"; views.append(v)
    ph = len(s.of("ANNOTATION_PLACEHOLDER_OCCURRENCE", "ANNOTATION_PLACEHOLDER_OCCURRENCE_WITH_LEADER_LINE"))
    return out, views, dict(skipped=s.skipped, placeholders=ph, scale=sc)
