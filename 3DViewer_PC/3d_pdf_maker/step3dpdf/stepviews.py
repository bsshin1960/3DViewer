"""STP에 저장된 뷰를 PDF 카메라로 바꾼다(보는 방향·확대 범위·표시할 PMI)."""
import numpy as np
from .views import View, corners

def read_views(model, lo, hi, aspect, fit=True, pmi=True):
    out = []; diag = float(np.linalg.norm(hi - lo)); c = (lo + hi) / 2; place = {}
    for p, n, m in model.pmi_places(): place.setdefault(id(p), m)
    R = np.eye(4) if model.root.matrix is None else model.root.matrix
    for s in model.step_views:
        x, y, z, o = (R[:3, :3] @ s.x, R[:3, :3] @ s.y, R[:3, :3] @ s.z, R[:3, :3] @ s.origin + R[:3, 3]); pts = [corners(lo, hi)]
        for p in (s.pmi if pmi else ()): m = place.get(id(p), np.eye(4)); pts += [q.reshape(-1, 3) @ m[:3, :3].T + m[:3, 3] for q in (*p.lines, *p.tris)]
        q = np.concatenate(pts); a, b = (q - o) @ x, (q - o) @ y; w = h = 0
        if s.box and not fit:
            w, h, px, py = s.box; cx, cy = px + w / 2, py + h / 2
            if not (a.min() < cx < a.max() and b.min() < cy < b.max()): w = h = 0      # 창이 모델을 벗어나면 전체 보기로
        if not w: w, h, cx, cy = np.ptp(a) * 1.06, np.ptp(b) * 1.06, (a.max() + a.min()) / 2, (b.max() + b.min()) / 2
        # 보는 방향은 +z: NIST 시험 모델에서 PMI 글자가 바로 읽히는 방향으로 확인함
        t = o + x * cx + y * cy; t = t + z * ((c - t) @ z); size = max(h, w / aspect) if aspect >= 1 else max(w, h * aspect)
        out.append(View(s.name, z, y, t, max(size, 1e-6), max(diag, np.ptp((q - o) @ z)) * 2 + 1e-6, "STEP", {id(p) for p in s.pmi} if s.pmi else None))
    return out
