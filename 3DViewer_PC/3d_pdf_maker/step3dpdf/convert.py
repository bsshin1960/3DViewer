"""STP → 3D PDF 변환 전체 과정."""
import colorsys, os, tempfile
import numpy as np
from .model import read_model, mesh_model, diagonal, normals, StepError
from .options import Options, QUALITY
from .prc import PrcFile
from .views import make_views
from . import poster as P
from .pdf import write_pdf

PALETTE = [(.36, .55, .75), (.87, .60, .30), (.45, .66, .45), (.78, .42, .40), (.60, .52, .74), (.62, .50, .42), (.85, .62, .72), (.55, .60, .64), (.78, .74, .38), (.36, .68, .72)]
GRAY = (.62, .66, .70, 1.0)

def palette(i):
    r, g, b = PALETTE[i % len(PALETTE)]; k = i // len(PALETTE)
    if not k: return (r, g, b, 1.0)
    h, l, s = colorsys.rgb_to_hls(r, g, b); return (*colorsys.hls_to_rgb(h, min(.85, max(.25, l + (.09, -.1, .16, -.16)[k % 4])), s), 1.0)

def color_function(model, opt):
    """(부품, 파일 색) → RGBA 함수. 파일에 색이 없으면 자동으로 배색한다."""
    mode = opt.color_mode
    if mode == "자동": mode = "파일 색상" if model.has_color() else ("묶음별 배색" if len(model.parts) > 30 else "부품별 배색")
    auto = {}
    if mode == "부품별 배색": auto = {k: palette(i) for i, k in enumerate(model.parts)}
    elif mode == "묶음별 배색":
        top = model.root
        while len(top.children) == 1 and top.children[0].children: top = top.children[0]
        for i, g in enumerate(top.children or [top]):
            for n, _, _ in g.walk():
                if n.part is not None: auto.setdefault(n.part, palette(i))
    one = tuple(c / 255 for c in opt.single_color) + (1.0,); own = {k: tuple(c / 255 for c in v) + (1.0,) for k, v in opt.part_colors.items()}
    def f(p, c):
        if p.name in own: return own[p.name]
        if mode == "한 가지 색": return one
        if mode == "파일 색상": return c or GRAY
        return auto.get(p.key, GRAY)
    f.mode = mode; return f

def visible(c, bg):
    """배경과 비슷해 안 보이는 PMI 색은 진한(어두운 배경이면 밝은) 색으로 바꾼다."""
    lum = lambda q: .299 * q[0] + .587 * q[1] + .114 * q[2]; b = lum([v / 255 for v in bg])
    return tuple(c) if abs(lum(c) - b) > .35 else ((.05, .12, .45) if b > .5 else (1., .95, .6))

def pack(a, k):
    """1/k 격자로 맞추고 같은 값을 합친다(용량 절감)."""
    q, i = np.unique(np.round(a * k).astype(np.int64), axis=0, return_inverse=True); return q / k, i.reshape(-1)

def write_pmi(f, p, bg):
    pts = [*p.lines, *(t.reshape(-1, 3) for t in p.tris)]; a = np.concatenate(pts); k = f.part(p.name, a.min(0), a.max(0)); c = visible(p.color, bg)
    if p.tris:
        T = np.concatenate(p.tris); T = np.concatenate([T, T[:, ::-1]]); n = np.cross(T[:, 1] - T[:, 0], T[:, 2] - T[:, 0]); L = np.linalg.norm(n, axis=1); T, n = T[L > 0], n[L > 0] / L[L > 0][:, None]   # 뒤에서도 보이게 양면
        if len(T):
            P, i = pack(T.reshape(-1, 3), 1024); M, j = pack(n, 256); f.mesh(k, "글자", P, i.reshape(-1, 3), [len(T)], [f.style((*c, 1.0), 1.0)], M, np.repeat(j, 3), closed=False)
    if p.lines: f.wire(k, "선", [np.round(q * 1024) / 1024 for q in p.lines], f.line_style(c, 1.0))
    return k

def write_prc(model, path, color, opt, names=None):
    f = PrcFile(path); ids = {}; attributes = opt.attributes; at = {}; names = {} if names is None else names
    try:
        for k, p in model.parts.items():
            if p.lo is None: continue
            i = ids[k] = f.part(p.name, p.lo, p.hi)
            if len(p.tris):
                n, ni = normals(p); f.mesh(i, "형상", p.pts, p.tris, p.counts, [f.style(color(p, c)) for c in p.colors], n, ni, closed=p.closed)
            if p.wires: f.wire(i, "선", p.wires, f.line_style((.1, .1, .1), .5))
        if opt.pmi:
            own = {}
            for p, n, _ in model.pmi_places(): own.setdefault(id(p), write_pmi(f, p, opt.background)); at.setdefault(id(n), []).append(p)
        def rec(n):
            sons = [rec(c) for c in n.children]
            if id(n) in at:
                q = []
                for p in at[id(n)]: i = f.occ(p.name, own[id(p)], (), None, p.attrs); q.append(i); names.setdefault(id(p), []).extend(f.unique(i))
                sons.append(f.occ("PMI", -1, q))
            return f.occ(n.name, ids.get(n.part, -1), sons, n.matrix, n.attrs if attributes else None)
        return f.finish(rec(model.root))
    finally: f.close()

def view_list(model, opt, lo, hi):
    from .stepviews import read_views
    w, h = opt.page_mm(); a = (w - 2 * opt.margin_left) / (h - 2 * opt.margin_top)
    views, k = make_views(opt, lo, hi, a, read_views(model, lo, hi, a, opt.step_view_fit, opt.pmi) if opt.step_views else ())
    if opt.pmi and not opt.pmi_in_std and any(v.pmi for v in views):       # 저장 뷰가 PMI를 나눠 담고 있으면 표준 뷰에서는 겹치지 않게 숨김
        for v in views: v.pmi = set() if v.pmi is None else v.pmi
    return views, k

def convert(src, dst, opt=None, progress=lambda f, m: None, model=None):
    """변환 후 결과 요약(dict)을 돌려준다."""
    opt = opt or Options(); opt.check()
    if os.path.abspath(src).lower() == os.path.abspath(dst).lower(): raise ValueError("입력 파일과 저장 파일이 같습니다.")
    busy = f"저장할 PDF가 다른 프로그램(Acrobat 등)에서 열려 있습니다. 닫은 뒤 다시 변환해 주세요: {os.path.basename(dst)}"
    if not os.path.isdir(os.path.dirname(os.path.abspath(dst))): raise ValueError("저장할 폴더가 없습니다.")
    if os.path.exists(dst):
        try: os.rename(dst, dst)                             # 다른 프로그램이 잡고 있으면 여기서 실패
        except OSError: raise ValueError(busy) from None
    model = model or read_model(src, progress); d = diagonal(model); q, a = QUALITY[opt.quality]
    defl = opt.deflection_mm or max(d * q, 1e-4); ang = opt.angle_deg or a; missing = mesh_model(model, defl, ang, progress)
    lo, hi = model.bbox(); w, h = opt.page_mm(); aw, ah = w - 2 * opt.margin_left, h - 2 * opt.margin_top
    views, k = view_list(model, opt, lo, hi); color = color_function(model, opt)
    progress(.72, "3D 데이터를 만드는 중")
    names = {}; fd, tmp = tempfile.mkstemp(suffix=".prc"); os.close(fd); part = dst + ".tmp"
    try:
        n = write_prc(model, tmp, color, opt, names)
        with open(tmp, "rb") as f: prc = f.read()
        progress(.85, "정지 그림을 만드는 중"); s = 1500 / max(aw, ah)
        line = "외곽선" in opt.render or "와이어" in opt.render or "일러스트" in opt.render
        scene = P.Scene(model, opt.pmi)
        img = P.draw(scene, scene.colors(color), views[k], int(aw * s), int(ah * s), opt.background, line)
        P.note(img, "PC의 Adobe Acrobat(Reader)에서 그림을 누르면 3D로 볼 수 있습니다", opt.background)
        progress(.93, "PDF를 저장하는 중"); o = opt
        if not opt.title: from dataclasses import replace; o = replace(opt, title=model.root.name)
        write_pdf(part, prc, views, k, img, o, names)
        try: os.replace(part, dst)
        except PermissionError: raise ValueError(busy) from None
    finally:
        for t in (tmp, part):
            if os.path.exists(t): os.remove(t)
    progress(1.0, "완료")
    return dict(**model.stats(), views=[(v.name, v.source) for v in views], color_mode=color.mode, deflection=defl, angle=ang, missing_faces=missing, pmi=len(model.pmi) if opt.pmi else 0, info=model.info, empty_parts=sum(p.lo is None for p in model.parts.values()), prc_bytes=n, pdf_bytes=os.path.getsize(dst), size_mm=(hi - lo).round(2).tolist())
