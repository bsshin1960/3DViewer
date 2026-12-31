"""3D 뷰(표준·STP 저장·사용자)와 카메라 계산."""
from dataclasses import dataclass
import math
import numpy as np
from .options import STD_VIEWS

def unit(v): v = np.asarray(v, float); return v / np.linalg.norm(v)

@dataclass
class View:
    name: str; direction: np.ndarray; up: np.ndarray; target: np.ndarray; size: float; distance: float; source: str = "표준"; pmi: object = None      # pmi=None 이면 모든 PMI 표시, 집합이면 그것만
    def axes(self):
        """(왼쪽, 위, 보는 방향) - PDF 카메라 행렬의 세 열."""
        d = unit(self.direction); u = np.asarray(self.up, float); u = u - d * (u @ d)
        if np.linalg.norm(u) < 1e-6: u = np.eye(3)[int(np.argmin(abs(d)))]; u = u - d * (u @ d)
        u = unit(u); return np.cross(u, d), u, d
    def c2w(self):
        x, y, z = self.axes(); return [float(v) for v in (*x, *y, *z, *(self.target - z * self.distance))]


def corners(lo, hi): return np.array([[(lo, hi)[i >> k & 1][k] for k in range(3)] for i in range(8)])

def fit(name, d, up, lo, hi, aspect, zoom=1.0, source="표준"):
    v = View(name, unit(d), np.asarray(up, float), (lo + hi) / 2, 1.0, 1.0, source); x, y, z = v.axes(); c = corners(lo, hi) - v.target
    w, h, dep = (np.ptp(c @ a) for a in (x, y, z)); size = max(h, w / aspect) if aspect >= 1 else max(w, h * aspect)   # 화면의 짧은 변 길이(mm)
    v.size = max(size, 1e-6) * 1.08 / zoom; v.distance = max(dep, np.linalg.norm(hi - lo)) * 2 + 1e-6; return v

def make_views(opt, lo, hi, aspect, step=()):
    # 위쪽 축 변환: 표준 방향(Z 위)을 모델 축으로 옮긴다
    R = {"Z": np.eye(3), "Y": np.array([[1., 0, 0], [0, 0, 1], [0, -1, 0]]), "X": np.array([[0., 0, 1], [1, 0, 0], [0, 1, 0]])}[opt.up_axis]
    std = [fit(n, R @ np.array(d, float), R @ np.array(u, float), lo, hi, aspect) for n, d, u in STD_VIEWS]; out = []
    for s in (step if opt.step_views else ()): out.append(s)
    for q in opt.user_views:
        if "direction" in q: out.append(View(q["name"], np.array(q["direction"], float), np.array(q["up"], float), np.array(q["target"], float), q["size"], 2 * float(np.linalg.norm(hi - lo)) + 1e-6, "사용자")); continue
        a, e = math.radians(q.get("azimuth", 0)), math.radians(max(-90, min(90, q.get("elevation", 0))))
        eye = np.array([math.cos(e) * math.sin(a), -math.cos(e) * math.cos(a), math.sin(e)])         # 방위각 0 = 정면
        up = (0, 0, 1) if abs(math.cos(e)) > 1e-6 else (-math.sin(a) * np.sign(e), math.cos(a) * np.sign(e), 0)
        out.append(fit(q["name"], R @ -eye, R @ np.array(up, float), lo, hi, aspect, max(.05, q.get("zoom", 1.0)), "사용자"))
    if opt.std_views or not out: out = std + out
    seen = {}
    for v in out:                                                                # 같은 이름은 번호를 붙여 구분
        n = v.name; seen[n] = seen.get(n, 0) + 1
        if seen[n] > 1: v.name = f"{n} ({seen[n]})"
    k = next((i for i, v in enumerate(out) if v.name == opt.default_view), 0)
    return out, k
