"""정지 그림과 미리보기 그리기(깊이 버퍼 방식)."""
import numpy as np
from PIL import Image, ImageDraw, ImageFont
from . import prc

class Scene:
    """미리보기에 필요한 값만 모은 것(다른 프로세스로 넘길 수 있음)."""
    def __init__(self, model, pmi=True):
        T, N, self.lines = [], [], []; slots = []
        for p, m in model.placed():
            for l in p.wires: self.lines.append(l @ m[:3, :3].T + m[:3, 3])
            if p.tris is None or not len(p.tris): continue
            t = (p.pts @ m[:3, :3].T + m[:3, 3])[p.tris]; n = np.cross(t[:, 1] - t[:, 0], t[:, 2] - t[:, 0]); n /= np.maximum(np.linalg.norm(n, axis=1), 1e-300)[:, None]
            T.append(t.astype(np.float32)); N.append(n.astype(np.float32)); slots.append((p, p.counts, p.colors))
        self.pmi = [(id(p), p.color, [q @ m[:3, :3].T + m[:3, 3] for q in p.lines], [t @ m[:3, :3].T + m[:3, 3] for t in p.tris]) for p, _, m in model.pmi_places()] if pmi else []
        self.T = np.concatenate(T) if T else np.zeros((0, 3, 3), np.float32); self.N = np.concatenate(N) if N else np.zeros((0, 3), np.float32); self.lo, self.hi = model.bbox(); self.slots = slots
    def __getstate__(self): return {**self.__dict__, "slots": None}      # 부품 객체는 다른 프로세스로 넘기지 않음
    def colors(self, color):
        c = [np.repeat(np.array([(tuple(color(p, q)) + (1.0,))[:4] for q in cs]), n, axis=0) for p, n, cs in self.slots]
        return (np.concatenate(c) if c else np.zeros((0, 4))).astype(np.float32)      # 빨강·초록·파랑·불투명도

def draw(scene, col, view, w, h, bg, outline=True, ss=2):
    W, H = w * ss, h * ss; x, y, z = view.axes(); k = min(W, H) / view.size; A = np.stack([-x * k, -y * k, z * k]).astype(np.float32); c0 = np.array([W / 2, H / 2, 0], np.float32)
    # 큰 좌표에서도 정밀도를 잃지 않도록 시점 중심을 먼저 뺀다
    q = (scene.T - view.target.astype(np.float32)) @ A.T + c0; n = scene.N @ (A / k).T; light = np.array([.30, -.45, -.84], np.float32)
    sh = np.clip(.42 + .60 * np.abs(n @ light), 0, 1); al = col[:, 3]; S = np.clip(col[:, :3] * sh[:, None] * 255, 0, 255).astype(np.uint8); out = np.empty((H, W, 3), np.uint8); b = np.array(bg, np.uint8)
    prc.raster(W, H, q, S, n, b, outline, out)
    if len(al) and al.min() < 1:                     # 반투명: 뒤쪽 불투명 형상과 섞는다
        o = al >= 1; back = np.empty_like(out); a = np.empty_like(out); prc.raster(W, H, q[o], S[o], n[o], b, outline, back)
        prc.raster(W, H, q, np.repeat((al[:, None] * 255).astype(np.uint8), 3, axis=1), n, np.full(3, 255, np.uint8), False, a); a = a / 255.0
        out = np.clip(out * a + back * (1 - a), 0, 255).astype(np.uint8)
    img = Image.fromarray(out)
    if scene.lines or scene.pmi:
        from .convert import visible
        d = ImageDraw.Draw(img); f = lambda q: [tuple(v) for v in ((q - view.target) @ A.T + c0)[:, :2]]
        for i, c, L, R in scene.pmi:
            if view.pmi is not None and i not in view.pmi: continue
            c = tuple(int(v * 255) for v in visible(c, bg))
            for l in L: d.line(f(l), fill=c, width=ss)
            for t in R:
                for q in t: d.polygon(f(q), fill=c)
        for l in scene.lines: d.line([tuple(v) for v in ((l - view.target) @ A.T + c0)[:, :2]], fill=(40, 40, 40), width=ss)
    return img.resize((w, h), Image.LANCZOS) if ss > 1 else img

def note(img, text, bg):
    w, h = img.size
    try: f = ImageFont.truetype("malgun.ttf", max(12, h // 55))
    except OSError: return img                       # 한글 글꼴이 없으면 안내 글자를 넣지 않음
    ImageDraw.Draw(img).text((w // 2, h - max(10, h // 60)), text, font=f, fill=(70, 80, 95) if sum(bg) > 380 else (225, 230, 236), anchor="mb"); return img
