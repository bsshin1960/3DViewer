"""STL·OBJ·GLB(glTF) 파일을 읽어 조립품 트리와 부품 메시로 바꾼다. 길이는 mm, 위쪽은 Z로 맞춘다."""
import base64, io, json, math, os, struct
import numpy as np

EXTS = (".stl", ".obj", ".glb", ".gltf"); GRAYS = np.array([1., 1, 1, 1]); PLAIN = "형상"
class MeshError(ValueError): pass

def is_mesh(path): return os.path.splitext(path)[1].lower() in EXTS

def srgb(c): c = np.clip(np.asarray(c, float), 0, 1); return np.where(c <= .0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - .055)

def reduce_colors(c):
    """삼각형 색이 너무 여러 가지면 가까운 색끼리 묶는다."""
    for k in (255, 31, 15, 7):
        q = np.round(c * k) / k; u, i = np.unique(q, axis=0, return_inverse=True)
        if len(u) <= 400 or k == 7: return u, i.reshape(-1)

def make_part(key, name, T, col=None, nor=None):
    """T: 삼각형 꼭짓점 (n,3,3), col: 삼각형 색 (n,4) 또는 None, nor: 꼭짓점 법선 (n,3,3) 또는 None"""
    from .model import Part, normals
    T = np.asarray(T, float).reshape(-1, 3, 3); ok = np.isfinite(T).all((1, 2)); lo = T[ok].reshape(-1, 3).min(0) if ok.any() else None
    if lo is None: return None
    hi = T[ok].reshape(-1, 3).max(0); g = 2.0 ** math.floor(math.log2(max(float(np.linalg.norm(hi - lo)), 1e-9) / 4e6)); T = np.where(ok[:, None, None], T, 0)
    u, i = np.unique(np.round(T.reshape(-1, 3) / g).astype(np.int64), axis=0, return_inverse=True); t = i.reshape(-1, 3)
    ok &= (t[:, 0] != t[:, 1]) & (t[:, 1] != t[:, 2]) & (t[:, 0] != t[:, 2])
    if not ok.any(): return None
    t = t[ok]; c, ci = (None, np.zeros(len(t), int)) if col is None else reduce_colors(np.asarray(col, float)[ok]); o = np.argsort(ci, kind="stable"); t = t[o]
    p = Part(key, name, None); p.pts, p.tris = u * g, t; p.counts = np.bincount(ci).tolist(); p.colors = [None] if c is None else [tuple(float(v) for v in q) for q in c]; p.lo, p.hi = lo, hi
    n = None
    if nor is not None:
        n = np.asarray(nor, float)[ok][o].reshape(-1, 3); L = np.linalg.norm(n, axis=1)
        if not np.isfinite(L).all() or (L < 1e-6).any(): n = None
        else: n = n / L[:, None]
    if n is None: keep = p.counts; p.counts = [len(t)]; p.nrm = normals(p, .866); p.counts = keep     # 색 경계에서 각이 지지 않게 부품 전체로 계산(30도)
    else: q, j = np.unique(np.round(n * 512).astype(np.int64), axis=0, return_inverse=True); p.nrm = (q / 512.0, j.reshape(-1))
    e = np.sort(np.concatenate([t[:, [0, 1]], t[:, [1, 2]], t[:, [2, 0]]]), axis=1); _, k = np.unique(e, axis=0, return_counts=True); p.closed = bool((k == 2).all()); return p

def build(path, items, info=None):
    """(이름, 부품) 목록으로 모델을 만든다."""
    from .model import Model, Node
    items = [(n, p) for n, p in items if p is not None]
    if not items: raise MeshError("파일에 표시할 형상이 없습니다.")
    base = os.path.splitext(os.path.basename(path))[0]; parts = {p.key: p for _, p in items}; kids = [Node(n, part=p.key) for n, p in items]
    if len(kids) == 1: kids[0].name = parts[kids[0].part].name = base if kids[0].name == PLAIN else kids[0].name; root = kids[0]
    else: root = Node(base, children=kids)
    return Model(root, parts, str(path), None, info=info or {})

def read_stl(path, d):
    n = struct.unpack("<I", d[80:84])[0] if len(d) >= 84 else 0
    if n and 0 <= len(d) - 84 - n * 50 < 4096:
        r = np.frombuffer(d, np.dtype([("n", "<3f4"), ("v", "<(3,3)f4"), ("a", "<u2")]), n, 84); return build(path, [(PLAIN, make_part("0", PLAIN, r["v"]))])
    if not d.lstrip()[:5].lower() == b"solid" or b"facet" not in d[:65536]: raise MeshError("STL 파일이 잘렸거나 손상되었습니다.")
    out, name, v, T = [], PLAIN, [], []
    def end():
        if T: out.append((name, make_part(str(len(out)), name, np.array(T)))); T.clear()
    for l in d.decode("utf8", "replace").splitlines():
        l = l.strip(); k = l[:8].lower()
        if k.startswith("vertex"):
            try: v.append([float(x) for x in l.split()[1:4]])
            except ValueError: v.append([math.nan] * 3)
        elif k.startswith("endloop"): T.extend([v[0], v[i], v[i + 1]] for i in range(1, len(v) - 1)); v = []
        elif k.startswith("solid"): end(); name = l[5:].strip() or PLAIN
    end(); return build(path, out)

def fan(q):
    """다각형 → 삼각형 번호. 오목하면 귀를 하나씩 잘라 낸다."""
    n = len(q); f = [(0, i, i + 1) for i in range(1, n - 1)]
    if n == 3: return f
    nn = np.cross(q - q[0], np.roll(q, -1, 0) - q[0]).sum(0); L = np.linalg.norm(nn)
    if L == 0: return f
    nn = nn / L; e = np.roll(q, -1, 0) - q
    if (np.cross(e, np.roll(e, -1, 0)) @ nn >= -1e-12).all(): return f
    a = np.eye(3)[np.argmin(abs(nn))]; u = np.cross(nn, a); u /= np.linalg.norm(u); w = np.cross(nn, u); P = np.stack([q @ u, q @ w], 1); ix = list(range(n)); out = []
    cr = lambda a, b, c: (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    while len(ix) > 3:
        for k in range(len(ix)):
            i, j, m = ix[k - 1], ix[k], ix[(k + 1) % len(ix)]; A, B, C = P[i], P[j], P[m]
            if cr(A, B, C) <= 0 or any(cr(A, B, P[x]) >= 0 and cr(B, C, P[x]) >= 0 and cr(C, A, P[x]) >= 0 for x in ix if x not in (i, j, m)): continue
            out.append((i, j, m)); del ix[k]; break
        else: return f
    return out + [tuple(ix)]

def read_mtl(path, name, out):
    p = os.path.join(os.path.dirname(os.path.abspath(path)), os.path.basename(name.replace("\\", "/")))
    if not os.path.isfile(p): return False
    cur = None
    for l in open(p, encoding="utf8", errors="replace"):
        k, _, r = l.strip().partition(" "); r = r.strip()
        try:
            if k == "newmtl": cur = out[r] = [.75, .75, .78, 1.]
            elif cur is None: continue
            elif k == "Kd": cur[:3] = [min(1, max(0, float(x))) for x in r.split()[:3]]
            elif k == "d": cur[3] = min(1, max(.02, float(r.split()[-1])))
            elif k == "Tr": cur[3] = min(1, max(.02, 1 - float(r)))
        except (ValueError, IndexError): continue
    return True

def read_obj(path, d, progress):
    V, N, C, mats, out, info = [], [], [], {}, [], {}; F, FN, FC = [], [], []; name = PLAIN; cur = None; named = False; bad = 0; far = [math.nan] * 3
    def end():
        nonlocal F, FN, FC
        if F: out.append((name, F, FN, FC)); F, FN, FC = [], [], []
    def ix(s, n): i = int(s); i = n + i if i < 0 else i - 1; return i if 0 <= i < n else None
    ls = d.decode("utf8", "replace").replace("\\\r\n", " ").replace("\\\n", " ").splitlines()
    for a, l in enumerate(ls):
        if a % 200000 == 0: progress(.02 + .13 * a / len(ls), "OBJ 파일을 읽는 중")
        w = l.split()
        if not w: continue
        k = w[0]
        if k == "v":
            try: x = [float(q) for q in w[1:]]
            except ValueError: x = far
            V.append(x[:3] if len(x) >= 3 else far); C.append(x[3:6] if len(x) >= 6 else None)
        elif k == "vn":
            try: N.append([float(q) for q in w[1:4]] if len(w) >= 4 else [0, 0, 0])
            except ValueError: N.append([0, 0, 0])
        elif k == "f":
            try: q = [s.split("/") for s in w[1:] if not s.startswith("#")]; vi = [ix(s[0], len(V)) for s in q]; ni = [ix(s[2], len(N)) if len(s) > 2 and s[2] else None for s in q]
            except ValueError: vi = [None]
            if len(vi) < 3 or None in vi: bad += 1; continue
            for t in ([(0, 1, 2)] if len(vi) == 3 else fan(np.array([V[i] for i in vi]))): F.append([vi[i] for i in t]); FN.append([-1 if ni[i] is None else ni[i] for i in t]); FC.append(cur)
        elif k in "og":
            if k == "o": named = True
            elif named: continue
            n = " ".join(w[1:]); n = PLAIN if n in ("", "default") else n
            if k == "o" or n != name: end(); name = n
        elif k == "usemtl": cur = " ".join(w[1:])
        elif k == "mtllib":
            if not read_mtl(path, l.strip()[6:].strip(), mats): info["note"] = "색이 든 .mtl 파일이 옆에 없어 색 없이 읽었습니다."
    end()
    if not out: raise MeshError("OBJ 파일에 형상이 없습니다.")
    V = np.array(V, float); N = np.array(N, float).reshape(-1, 3); vc = np.array([c or (1, 1, 1) for c in C], float) if any(c for c in C) else None; items = []
    for i, (nm, f, fn, fc) in enumerate(out):
        f = np.array(f); fn = np.array(fn); col = None
        if vc is not None: col = np.concatenate([np.clip(vc[f].mean(1), 0, 1), np.ones((len(f), 1))], 1)
        elif any(c in mats for c in set(fc)): col = np.array([mats.get(c, (.75, .75, .78, 1.)) for c in fc])
        items.append((nm, make_part(str(i), nm, V[f], col, N[fn] if len(N) and (fn >= 0).all() else None)))
    if bad: info["bad"] = bad
    return build(path, items, info)

TYPES = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT2": 4, "MAT3": 9, "MAT4": 16}; CT = {5120: "<i1", 5121: "<u1", 5122: "<i2", 5123: "<u2", 5125: "<u4", 5126: "<f4"}
class Gltf:
    def __init__(self, path, d):
        bad = MeshError("GLB 파일이 잘렸거나 손상되었습니다."); self.bad = bad; js, bn = d, None
        if d[:4] == b"glTF":
            if len(d) < 20: raise bad
            v = struct.unpack("<I", d[4:8])[0]
            if v != 2: raise MeshError(f"GLB {v} 버전은 지원하지 않습니다. 2.0으로 저장해 주세요.")
            o = 12; js = b""
            while o + 8 <= len(d):
                l, t = struct.unpack("<I4s", d[o:o + 8]); b = d[o + 8:o + 8 + l]
                if len(b) != l: raise bad
                if t == b"JSON": js = b
                elif t == b"BIN\0" and bn is None: bn = b
                o += 8 + l
        try: self.j = json.loads(js.decode("utf-8-sig"))
        except ValueError: raise bad from None
        if not isinstance(self.j, dict): raise bad
        if {"KHR_draco_mesh_compression", "EXT_meshopt_compression", "KHR_meshopt_compression"} & set(self.j.get("extensionsRequired", [])): raise MeshError("압축된 GLB(Draco, Meshopt)는 지원하지 않습니다. 압축하지 않고 다시 저장해 주세요.")
        self.bufs = []; self.dir = os.path.dirname(os.path.abspath(path))
        for i, b in enumerate(self.j.get("buffers", [])): self.bufs.append(self.uri(b["uri"]) if "uri" in b else bn if i == 0 and bn is not None else b"")
    def uri(self, u):
        if u.startswith("data:"): return base64.b64decode(u.split(",", 1)[1])
        from urllib.parse import unquote
        p = os.path.join(self.dir, os.path.basename(unquote(u)))        # 같은 폴더의 파일만 읽는다
        if not os.path.isfile(p): raise MeshError(f"함께 있어야 할 파일이 없습니다: {os.path.basename(p)}")
        return open(p, "rb").read()
    def view(self, i):
        v = self.j["bufferViews"][i]; o = v.get("byteOffset", 0); b = self.bufs[v["buffer"]][o:o + v["byteLength"]]
        if len(b) != v["byteLength"]: raise self.bad
        return b, v.get("byteStride", 0)
    def arr(self, d, off, st, ct, n, cnt, nz):
        t = np.dtype(CT[ct]); st = st or t.itemsize * n
        if cnt == 0: return np.zeros((0, n))
        if off + (cnt - 1) * st + t.itemsize * n > len(d): raise self.bad
        a = np.ndarray((cnt, n), t, d, off, (st, t.itemsize)); a = a.astype(float) if ct != 5125 else a.astype(np.int64)
        return np.maximum(a / np.iinfo(t).max, -1) if nz and t.kind != "f" else a
    def acc(self, i):
        a = self.j["accessors"][i]; n = TYPES[a["type"]]; c = a["count"]; ct = a["componentType"]; nz = a.get("normalized", False)
        if c * n > 4e8: raise self.bad
        o = np.zeros((c, n)) if "bufferView" not in a else self.arr(*(lambda v: (v[0], a.get("byteOffset", 0), v[1]))(self.view(a["bufferView"])), ct, n, c, nz)
        if "sparse" in a:
            s = a["sparse"]; x, y = s["indices"], s["values"]; k = self.arr(self.view(x["bufferView"])[0], x.get("byteOffset", 0), 0, x["componentType"], 1, s["count"], False).astype(int)[:, 0]; o = o.copy(); o[k] = self.arr(self.view(y["bufferView"])[0], y.get("byteOffset", 0), 0, ct, n, s["count"], nz)
        return o
    def image(self, t):
        from PIL import Image
        try: x = self.j["textures"][t]; i = self.j["images"][x["source"] if "source" in x else x["extensions"]["EXT_texture_webp"]["source"]]; return np.asarray(Image.open(io.BytesIO(self.uri(i["uri"]) if "uri" in i else self.view(i["bufferView"])[0])).convert("RGB"), float) / 255
        except Exception: return None

def local(n):
    if "matrix" in n: m = np.array(n["matrix"], float).reshape(4, 4).T
    else:
        x, y, z, w = np.array(n.get("rotation", (0, 0, 0, 1)), float) / (np.linalg.norm(n.get("rotation", (0, 0, 0, 1))) or 1); m = np.eye(4)
        m[:3, :3] = np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)], [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)], [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]]) * np.array(n.get("scale", (1, 1, 1)), float); m[:3, 3] = n.get("translation", (0, 0, 0))
    return m if np.isfinite(m).all() else np.eye(4)

def read_glb(path, d, progress):
    from .model import Model, Node
    g = Gltf(path, d); j = g.j; info = {}; img = {}; nodes = j.get("nodes", []); N = len(nodes); L = [local(n) for n in nodes]; par = {}
    for i, n in enumerate(nodes):
        for c in n.get("children", []): c != i and 0 <= c < N and par.setdefault(c, i)
    def world(i):
        m = L[i]; k = 0
        while i in par and k <= N: i = par[i]; m = L[i] @ m; k += 1
        return m
    S = np.array([[1000., 0, 0, 0], [0, 0, -1000, 0], [0, 1000, 0, 0], [0, 0, 0, 1]]); SI = np.linalg.inv(S)      # m → mm, Y 위쪽 → Z 위쪽
    rigid = all(np.allclose(m[:3, :3] @ m[:3, :3].T, np.eye(3), atol=1e-5) and np.linalg.det(m[:3, :3]) > 0 for m in L)
    def tris(mesh, skin):
        T, NO, CO = [], [], []; plain = True
        for q in mesh.get("primitives", []):
            a = q["attributes"]; mode = q.get("mode", 4)
            if mode < 4 or "POSITION" not in a: info["lines"] = info.get("lines", 0) + 1; continue
            P = g.acc(a["POSITION"]); nr = g.acc(a["NORMAL"]) if "NORMAL" in a else None; mt = j["materials"][q["material"]] if "material" in q else {}; pb = mt.get("pbrMetallicRoughness", {}); sg = mt.get("extensions", {}).get("KHR_materials_pbrSpecularGlossiness", {})
            for t, w in zip(q.get("targets", []), mesh.get("weights", [])):
                if w and "POSITION" in t: P = P + g.acc(t["POSITION"]) * w
            if skin is not None and "JOINTS_0" in a and "WEIGHTS_0" in a:
                J = np.clip(g.acc(a["JOINTS_0"]).astype(int), 0, len(skin) - 1); W = g.acc(a["WEIGHTS_0"]); s = W.sum(1); M = np.einsum("nk,nkij->nij", W, skin[J]); ok = s > 1e-6; P = P.copy(); P[ok] = ((M[ok, :3, :3] @ P[ok][:, :, None])[:, :, 0] + M[ok, :3, 3]) / s[ok, None]
                if nr is not None: nr = (M[:, :3, :3] @ nr[:, :, None])[:, :, 0]
            I = g.acc(q["indices"]).astype(np.int64)[:, 0] if "indices" in q else np.arange(len(P))
            if len(I) and I.max() >= len(P): raise g.bad
            if mode == 4: t = I[:len(I) // 3 * 3].reshape(-1, 3)
            elif mode == 5: k = np.arange(max(len(I) - 2, 0)); t = np.stack([I[k + (k & 1)], I[k + 1 - (k & 1)], I[k + 2]], 1) if len(k) else np.zeros((0, 3), int)
            else: k = np.arange(1, max(len(I) - 1, 1)); t = np.stack([np.full(len(k), I[0]), I[k], I[k + 1]], 1) if len(I) > 2 else np.zeros((0, 3), int)
            f = np.array(pb.get("baseColorFactor", sg.get("diffuseFactor", (1, 1, 1, 1))), float); al = float(np.clip(f[3], .02, 1)) if mt.get("alphaMode") == "BLEND" else 1.; c = np.repeat(f[None, :3], len(t), 0)
            if mt: plain = False
            else: c[:] = (.52, .52, .57)
            if "COLOR_0" in a: c = c * g.acc(a["COLOR_0"])[:, :3][t].mean(1); plain = False
            tx = pb.get("baseColorTexture") or sg.get("diffuseTexture")
            if tx:
                if tx["index"] not in img: img[tx["index"]] = g.image(tx["index"])
                m = img[tx["index"]]; uv = a.get(f"TEXCOORD_{tx.get('texCoord', 0)}")
                if m is None: info["note"] = "GLB 안의 그림 일부를 읽지 못해 색만 넣었습니다."
                elif uv is not None:
                    uv = g.acc(uv)[t].mean(1); X = tx.get("extensions", {}).get("KHR_texture_transform", {}); r = X.get("rotation", 0); uv = uv * X.get("scale", (1, 1)); uv = np.stack([np.cos(r) * uv[:, 0] + np.sin(r) * uv[:, 1], -np.sin(r) * uv[:, 0] + np.cos(r) * uv[:, 1]], 1) + X.get("offset", (0, 0)); uv = np.nan_to_num(uv) % 1
                    s = m[(uv[:, 1] * m.shape[0]).astype(int) % m.shape[0], (uv[:, 0] * m.shape[1]).astype(int) % m.shape[1]]; c = c * np.where(s <= .04045, s / 12.92, ((s + .055) / 1.055) ** 2.4); info["texture"] = True
            T.append(P[t]); NO.append(nr[t] if nr is not None and len(nr) == len(P) else None); CO.append(np.concatenate([srgb(c), np.full((len(t), 1), al)], 1))
        if not T: return None
        return np.concatenate(T), None if any(n is None for n in NO) else np.concatenate(NO), None if plain else np.concatenate(CO)
    parts = {}; cache = {}; seen = set(); K = [0]
    def part(mi, i, M, name):
        """M: 형상에 곱해 둘 행렬. 같은 형상을 여러 번 쓰면 하나만 만든다."""
        sk = nodes[i].get("skin") if i is not None else None; key = str(mi) if sk is None and rigid else f"{mi}/{i}"
        if key not in cache:
            skin = None
            if sk is not None:
                s = j["skins"][sk]; ib = g.acc(s["inverseBindMatrices"]).reshape(-1, 4, 4).transpose(0, 2, 1) if "inverseBindMatrices" in s else np.repeat(np.eye(4)[None], len(s["joints"]), 0); inv = np.linalg.pinv(world(i)); skin = np.stack([inv @ world(q) @ ib[k] for k, q in enumerate(s["joints"])])
            r = tris(j["meshes"][mi], skin); p = None
            if r is not None:
                T, n, c = r; A = S @ M; T = T @ A[:3, :3].T + A[:3, 3]
                if n is not None: n = n @ np.linalg.pinv(A[:3, :3])
                if np.linalg.det(A[:3, :3]) < 0: T = T[:, ::-1]; n = None if n is None else n[:, ::-1]; c = c
                p = make_part(key, name, T, c, n)
            cache[key] = p
            if p is not None: parts[key] = p
        return key if cache[key] is not None else None
    def rec(i, W):
        seen.add(i); n = nodes[i]; K[0] += 1; progress(.05 + .6 * K[0] / max(N, 1), "GLB 파일을 읽는 중"); W = W @ L[i]; mi = n.get("mesh"); nm = n.get("name") or (j["meshes"][mi].get("name") if mi is not None else None) or (PLAIN if mi is not None else "묶음")
        o = Node(str(nm), matrix=None if not rigid or np.allclose(L[i], np.eye(4), atol=1e-9) else S @ L[i] @ SI)
        if mi is not None:
            k = part(mi, i, np.eye(4) if rigid else W, str(nm))
            if k is not None: o.part = k
        o.children = [q for q in (rec(c, W) for c in n.get("children", []) if 0 <= c < N and c not in seen) if q]
        if o.part and o.children: o.children.insert(0, Node(o.name, part=o.part)); o.part = None      # 형상과 하위 부품이 함께 있으면 형상을 한 칸 아래로
        return o if o.part or o.children else None
    try:
        sc = j.get("scenes", []); r = sc[j.get("scene", 0)].get("nodes", []) if sc else []; r = r or [i for i in range(N) if i not in par]; tops = [q for q in (rec(i, np.eye(4)) for i in r if i not in seen) if q]
        if not nodes: tops = [Node(str(m.get("name") or PLAIN), part=k) for i, m in enumerate(j.get("meshes", [])) if (k := part(i, None, np.eye(4), str(m.get("name") or PLAIN)))]
    except MeshError: raise
    except (KeyError, IndexError, TypeError, ValueError, AttributeError): raise g.bad from None
    except RecursionError: raise MeshError("GLB의 부품 단계가 너무 깊습니다.") from None
    if not tops: raise MeshError("GLB 파일에 형상이 없습니다.")
    if j.get("animations"): info["anim"] = True
    return Model(tops[0] if len(tops) == 1 else Node(os.path.splitext(os.path.basename(path))[0], children=tops), parts, str(path), None, info=info)

def read_mesh(path, progress=lambda f, m: None):
    if not os.path.isfile(path): raise MeshError(f"파일이 없습니다: {path}")
    e = os.path.splitext(path)[1].lower(); progress(.02, f"{'GLB' if e == '.gltf' else e[1:].upper()} 파일을 읽는 중")
    with open(path, "rb") as f: d = f.read()
    if not d: raise MeshError("빈 파일입니다.")
    return read_stl(path, d) if e == ".stl" else read_obj(path, d, progress) if e == ".obj" else read_glb(path, d, progress)
