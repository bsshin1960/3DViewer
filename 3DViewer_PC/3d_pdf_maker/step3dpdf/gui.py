"""한글 화면."""
import dataclasses, math, multiprocessing as mp, os, sys
import numpy as np
from PySide6.QtCore import Qt, QTimer, QStandardPaths, Signal, QRect
from PySide6.QtGui import QColor, QImage, QPainter, QIcon, QPixmap, QFont
from PySide6.QtWidgets import *
from . import worker, poster
from .options import *
from .views import View, unit
from .meshfile import EXTS as MESH

APP = "3D PDF 변환기"; VERSION = "1.1"; EXTS = (".stp", ".step") + MESH

def notes(i):
    """메시 파일을 읽을 때 알려 줄 일"""
    m = [i["note"]] if i.get("note") else []
    if i.get("texture"): m.append("그림(텍스처)은 삼각형마다 한 가지 색으로 바꿔 넣습니다.")
    if i.get("anim"): m.append("움직임은 넣지 않고 멈춘 모습으로 바꿉니다.")
    if i.get("lines"): m.append("선과 점은 넣지 않습니다.")
    if i.get("bad"): m.append(f"읽지 못한 면 {i['bad']}개를 뺐습니다.")
    return m

def rot(axis, a):
    x, y, z = unit(axis); c, s = math.cos(a), math.sin(a); K = np.array([[0, -z, y], [z, 0, -x], [-y, x, 0]]); return np.eye(3) + s * K + (1 - c) * K @ K

class Preview(QWidget):
    changed = Signal()
    def __init__(self):
        super().__init__(); self.setMinimumSize(420, 300); self.scene = self.col = self.view = None; self.bg = (255, 255, 255); self.aspect = 1.4; self.line = True; self.up = np.array([0, 0, 1.]); self.img = None; self.last = None
        self.fine = QTimer(self, singleShot=True, interval=180); self.fine.timeout.connect(lambda: self.redraw(2)); self.setMouseTracking(False)
    def area(self):
        W, H = self.width() - 12, self.height() - 12; w = min(W, int(H * self.aspect)); h = int(w / self.aspect); return QRect((self.width() - w) // 2, (self.height() - h) // 2, max(w, 10), max(h, 10))
    def redraw(self, ss=1):
        if self.scene is None or self.col is None or self.view is None: self.img = None; self.update(); return
        r = self.area(); im = poster.draw(self.scene, self.col, self.view, r.width(), r.height(), self.bg, self.line, ss); b = im.tobytes(); self.img = QImage(b, im.width, im.height, 3 * im.width, QImage.Format_RGB888).copy(); self.update()
        if ss == 1: self.fine.start()
    def resizeEvent(self, e): self.redraw()
    def paintEvent(self, e):
        p = QPainter(self); p.fillRect(self.rect(), QColor("#cfd6df")); r = self.area()
        if self.img: p.drawImage(r, self.img)
        else:
            p.fillRect(r, QColor("white")); p.setPen(QColor("#6b7688")); f = p.font(); f.setPointSize(12); p.setFont(f); p.drawText(r, Qt.AlignCenter, "STP, GLB, STL, OBJ 파일을 여기에 끌어다 놓거나\n[파일 열기]를 눌러 주세요")
    def mousePressEvent(self, e): self.last = e.position()
    def mouseMoveEvent(self, e):
        if self.view is None or self.last is None: return
        d = e.position() - self.last; self.last = e.position(); v = self.view; x, y, z = v.axes()
        if e.buttons() & Qt.LeftButton:
            R = rot(self.up, -d.x() * .008) @ rot(x, d.y() * .008); nd = R @ v.direction
            if abs(unit(nd) @ self.up) > .9995: R = rot(self.up, -d.x() * .008)
            v.direction, v.up = R @ v.direction, R @ y
        elif e.buttons() & (Qt.RightButton | Qt.MiddleButton): k = v.size / min(self.area().width(), self.area().height()); v.target = v.target + (x * d.x() + y * d.y()) * k
        else: return
        self.redraw()
    def wheelEvent(self, e):
        if self.view is not None: self.view.size *= .88 ** (e.angleDelta().y() / 120); self.redraw()

class ColorButton(QPushButton):
    picked = Signal()
    def __init__(self, rgb): super().__init__(); self.set(rgb); self.clicked.connect(self.pick); self.setFixedWidth(90)
    def set(self, rgb): self.rgb = tuple(int(v) for v in rgb); self.setText("#%02X%02X%02X" % self.rgb); self.setStyleSheet(f"background:rgb{self.rgb};color:{'black' if sum(self.rgb) > 380 else 'white'};border:1px solid #8a94a3;padding:4px")
    def pick(self):
        c = QColorDialog.getColor(QColor(*self.rgb), self, "색 선택")
        if c.isValid(): self.set((c.red(), c.green(), c.blue())); self.picked.emit()

class Main(QMainWindow):
    def __init__(self):
        super().__init__(); self.setWindowTitle(f"{APP} {VERSION}"); self.resize(1360, 820); self.setAcceptDrops(True); self.opt = Options(); self.path = ""; self.busy = False; self.views = []; self.keep = None; self.conf = os.path.join(QStandardPaths.writableLocation(QStandardPaths.AppConfigLocation), "settings.json")
        try: self.opt = Options.from_json(open(self.conf, encoding="utf8").read()); self.opt.user_views, self.opt.part_colors, self.opt.title = [], {}, ""; self.opt.check()
        except Exception: self.opt = Options()
        self.build(); self.start_worker(); self.look = QTimer(self, singleShot=True, interval=150); self.look.timeout.connect(self.ask_look); self.poll = QTimer(self, interval=40); self.poll.timeout.connect(self.receive); self.poll.start(); self.sync()
    # ── 작업 프로세스 ──
    def start_worker(self):
        c = mp.get_context("spawn"); self.pipe, b = c.Pipe(); self.proc = c.Process(target=worker.main, args=(b,), daemon=True); self.proc.start(); b.close()
    def stop_worker(self):
        self.proc.terminate(); self.proc.join(3); self.pipe.close()
    # ── 화면 구성 ──
    def build(self):
        o = self.opt; self.open_b = QPushButton("파일 열기"); self.open_b.clicked.connect(self.pick_file); self.file_l = QLabel("선택한 파일 없음"); self.file_l.setTextInteractionFlags(Qt.TextSelectableByMouse)
        top = QHBoxLayout(); top.addWidget(self.open_b); top.addWidget(self.file_l, 1)
        self.tree = QTreeWidget(); self.tree.setHeaderLabels(["부품 구조", "종류"]); self.tree.setSelectionMode(QTreeWidget.ExtendedSelection); self.tree.header().setSectionResizeMode(0, QHeaderView.Stretch); self.tree.header().setStretchLastSection(False); self.tree.header().resizeSection(1, 64)
        self.find = QLineEdit(placeholderText="부품 이름 찾기"); self.find.textChanged.connect(self.search); self.count = QLabel(""); self.count.setWordWrap(True)
        b1, b2 = QPushButton("선택 부품 색 지정"), QPushButton("색 지정 취소"); b1.clicked.connect(self.part_color); b2.clicked.connect(self.part_color_off); h = QHBoxLayout(); h.addWidget(b1); h.addWidget(b2)
        L = QWidget(); l = QVBoxLayout(L); l.setContentsMargins(0, 0, 0, 0); l.addWidget(self.find); l.addWidget(self.tree, 1); l.addLayout(h); l.addWidget(self.count)
        self.pre = Preview(); self.view_c = QComboBox(); self.view_c.setMinimumWidth(170); self.view_c.activated.connect(self.show_view); a1, a2 = QPushButton("지금 방향을 뷰로 추가"), QPushButton("추가한 뷰 삭제"); a1.clicked.connect(self.add_view); a2.clicked.connect(self.del_view); d1 = QPushButton("처음 보일 뷰로"); d1.clicked.connect(self.default_view)
        h = QHBoxLayout(); h.addWidget(QLabel("뷰")); h.addWidget(self.view_c, 1); [h.addWidget(b) for b in (d1, a1, a2)]
        C = QWidget(); l = QVBoxLayout(C); l.setContentsMargins(0, 0, 0, 0); l.addLayout(h); l.addWidget(self.pre, 1); q = QLabel("왼쪽 끌기: 회전   오른쪽 끌기: 이동   휠: 확대·축소   (흰 영역이 PDF에 들어갈 화면)"); q.setStyleSheet("color:#5b6475"); l.addWidget(q)
        tabs = QTabWidget(); self.w = {}
        def tab(name): f = QWidget(); g = QFormLayout(f); g.setFieldGrowthPolicy(QFormLayout.ExpandingFieldsGrow); s = QScrollArea(); s.setWidgetResizable(True); s.setWidget(f); s.setFrameShape(QFrame.NoFrame); tabs.addTab(s, name); return g
        def combo(g, k, t, items): c = QComboBox(); c.addItems(list(items)); c.setCurrentText(getattr(o, k)); c.currentTextChanged.connect(self.sync); self.w[k] = c; g.addRow(t, c)
        def check(g, k, t): c = QCheckBox(t); c.setChecked(getattr(o, k)); c.toggled.connect(self.sync); self.w[k] = c; g.addRow(c)
        def spin(g, k, t, lo, hi, dec=1, suf=" mm", zero=""): c = QDoubleSpinBox(); c.setRange(lo, hi); c.setDecimals(dec); c.setSuffix(suf); c.setSpecialValueText(zero); c.setValue(getattr(o, k)); c.valueChanged.connect(self.sync); self.w[k] = c; g.addRow(t, c)
        def color(g, k, t): c = ColorButton(getattr(o, k)); c.picked.connect(self.sync); self.w[k] = c; g.addRow(t, c)
        def line(g, k, t, pw=False): c = QLineEdit(getattr(o, k)); c.setEchoMode(QLineEdit.Password if pw else QLineEdit.Normal); c.textChanged.connect(self.sync); self.w[k] = c; g.addRow(t, c)
        g = tab("페이지"); combo(g, "paper", "용지", PAPERS); check(g, "landscape", "가로 방향"); spin(g, "width_mm", "사용자 너비", 0, 5000, zero="용지 사용"); spin(g, "height_mm", "사용자 높이", 0, 5000, zero="용지 사용"); spin(g, "margin_top", "위·아래 여백", 0, 500); spin(g, "margin_left", "왼쪽·오른쪽 여백", 0, 500)
        g = tab("3D 표시"); combo(g, "render", "렌더 스타일", RENDER); combo(g, "light", "조명", LIGHT); color(g, "background", "배경색"); combo(g, "quality", "정밀도", QUALITY); spin(g, "deflection_mm", "곡면 오차 직접 지정", 0, 100, 3, zero="자동"); spin(g, "angle_deg", "각도 오차 직접 지정", 0, 60, 1, "°", "자동")
        combo(g, "activate", "3D 켜는 시점", ACTIVATE); check(g, "show_tree", "모델 트리를 처음부터 보이기"); check(g, "toolbar", "3D 도구 모음 보이기"); check(g, "attributes", "STP 속성(파라미터) 넣기")
        g = tab("색상"); combo(g, "color_mode", "색상 방식", COLOR_MODES); color(g, "single_color", "한 가지 색"); q = QLabel("자동: 파일에 색이 있으면 그 색을 쓰고, 없으면 부품이나 묶음마다 다른 색을 줍니다.\n부품마다 바꾸려면 왼쪽 트리에서 고른 뒤 [선택 부품 색 지정]을 누르세요."); q.setWordWrap(True); g.addRow(q); self.mode_l = QLabel(""); g.addRow("현재 적용", self.mode_l)
        g = tab("뷰·PMI"); check(g, "std_views", "표준 뷰 8개 넣기"); combo(g, "up_axis", "모델의 위쪽 축", "XYZ"); check(g, "step_views", "STP에 저장된 뷰 넣기"); check(g, "step_view_fit", "저장된 뷰를 전체가 보이게 맞추기"); check(g, "pmi", "PMI(치수·공차·데이텀) 넣기"); check(g, "pmi_in_std", "표준 뷰에서도 PMI 모두 보이기"); self.pmi_l = QLabel(""); self.pmi_l.setWordWrap(True); g.addRow(self.pmi_l)
        g = tab("문서·보안"); [line(g, k, t) for k, t in (("title", "제목"), ("author", "작성자"), ("subject", "주제"), ("keywords", "키워드"))]; line(g, "open_password", "열기 암호", True); line(g, "master_password", "마스터 암호", True); check(g, "restrict", "권한 제한 사용"); combo(g, "allow", "허용할 변경", RESTRICT); combo(g, "printing", "인쇄", PRINTING); check(g, "copying", "내용 복사 허용"); check(g, "accessibility", "화면 읽기 프로그램 허용")
        sp = QSplitter(); [sp.addWidget(x) for x in (L, C, tabs)]; sp.setSizes([320, 680, 360]); sp.setStretchFactor(1, 1)
        self.bar = QProgressBar(); self.bar.setRange(0, 100); self.bar.setTextVisible(True); self.msg = QLabel("준비"); self.stop_b = QPushButton("취소"); self.stop_b.clicked.connect(self.cancel); self.go = QPushButton("3D PDF 만들기"); self.go.setObjectName("go"); self.go.clicked.connect(self.save)
        h = QHBoxLayout(); h.addWidget(self.msg, 1); h.addWidget(self.bar, 1); h.addWidget(self.stop_b); h.addWidget(self.go); W = QWidget(); l = QVBoxLayout(W); l.addLayout(top); l.addWidget(sp, 1); l.addLayout(h); self.setCentralWidget(W); self.set_busy(False)
        self.setStyleSheet("QPushButton{padding:5px 12px} #go{background:#12355b;color:white;font-weight:bold;padding:8px 22px;border-radius:4px} #go:disabled{background:#9aa7b8}")
    # ── 상태 ──
    def set_busy(self, b, msg=None):
        self.busy = b; self.go.setEnabled(not b and self.pre.scene is not None); self.open_b.setEnabled(not b); self.stop_b.setVisible(b); self.bar.setVisible(b)
        if msg: self.msg.setText(msg)
    def sync(self, *_):
        for k, w in self.w.items():
            setattr(self.opt, k, w.rgb if isinstance(w, ColorButton) else w.isChecked() if isinstance(w, QCheckBox) else w.currentText() if isinstance(w, QComboBox) else w.value() if isinstance(w, QDoubleSpinBox) else w.text())
        w = self.w; custom = self.opt.width_mm > 0 and self.opt.height_mm > 0; w["paper"].setEnabled(not custom); w["landscape"].setEnabled(not custom); w["single_color"].setEnabled(self.opt.color_mode == "한 가지 색"); w["step_view_fit"].setEnabled(self.opt.step_views); w["pmi_in_std"].setEnabled(self.opt.pmi)
        for k in ("allow", "printing", "copying", "accessibility"): w[k].setEnabled(self.opt.restrict)
        if hasattr(self, "look"): self.look.start()
    def ask_look(self):
        if self.pre.scene is None or self.busy: return
        try: self.opt.check()
        except ValueError as e:
            if "암호" not in str(e): self.msg.setText(str(e)); return
        pw, ph = self.opt.page_mm(); self.pre.aspect = (pw - 2 * self.opt.margin_left) / (ph - 2 * self.opt.margin_top); self.pre.bg = self.opt.background; self.pre.line = any(t in self.opt.render for t in ("외곽선", "와이어", "일러스트")); self.pre.up = np.eye(3)["XYZ".index(self.opt.up_axis)]
        self.pipe.send(("look", self.opt))
    def receive(self):
        try:
            while self.pipe.poll(): self.handle(*self.pipe.recv())
        except (EOFError, OSError, BrokenPipeError): self.crashed()
        if not self.proc.is_alive() and not self.pipe.closed: self.crashed()
    def crashed(self):
        self.pipe.close(); self.start_worker(); self.forget(); self.set_busy(False, "읽기 오류"); QMessageBox.critical(self, APP, "파일을 처리하던 중 프로그램 내부 작업이 중단되었습니다.\nCAD에서 파일을 다시 저장한 뒤 시도해 주세요.")
    def forget(self): self.pre.scene = self.pre.col = self.pre.view = None; self.pre.redraw(); self.tree.clear(); self.view_c.clear(); self.views = []; self.count.clear(); self.path = ""; self.file_l.setText("선택한 파일 없음")
    def handle(self, k, *a):
        if k == "progress": self.bar.setValue(int(a[0] * 100)); self.msg.setText(a[1])
        elif k == "loaded":
            self.path, self.pre.scene, t, s, i = a; self.opt.user_views, self.opt.part_colors = [], {}; self.opt.default_view = "등각"; self.file_l.setText(self.path); self.fill(t)
            self.count.setText(f"조립품 {s['assemblies']:,}개 · 부품 {s['parts']:,}개 · {s['depth']}단계" + ("\n크기 " + " × ".join(f"{v:,.2f}" for v in i["size"]) + " mm" if i["mesh"] else "")); self.w["title"].setText(t[0]); self.pmi_l.setText("STL·OBJ·GLB에는 PMI와 저장된 뷰가 없습니다." if i["mesh"] else f"이 STP: PMI {i['pmi']}개, 저장된 뷰 {i['views']}개" + ("\n(없으면 위 설정은 적용되지 않습니다)" if not i["pmi"] and not i["views"] else "") + (f"\nPMI를 읽지 못함: {i['error']}" if i.get("error") else "")); self.keep = None; self.set_busy(False, " ".join(["불러오기 완료.", *notes(i)]) if notes(i) else "불러오기 완료"); self.ask_look()
        elif k == "look":
            self.pre.col, self.views, n, mode = a; self.mode_l.setText(mode); cur = self.view_c.currentText() if self.keep else self.views[n].name; self.view_c.clear(); self.view_c.addItems([v.name for v in self.views]); j = max(0, self.view_c.findText(cur)); self.view_c.setCurrentIndex(j)
            for x, v in enumerate(self.views): self.view_c.setItemText(x, v.name)
            self.keep = True; self.show_view(j)
        elif k == "done": self.finished(*a)
        elif k == "error":
            if a[0] == "load": self.forget()
            self.set_busy(False, "실패"); QMessageBox.warning(self, APP, a[1])
    # ── 동작 ──
    def pick_file(self):
        f, _ = QFileDialog.getOpenFileName(self, "3D 파일 열기", os.path.dirname(self.path), "3D 파일 (*.stp *.step *.glb *.gltf *.stl *.obj);;STP (*.stp *.step);;GLB (*.glb *.gltf);;STL (*.stl);;OBJ (*.obj)")
        if f: self.load(f)
    def load(self, f):
        if self.busy: return
        self.forget(); self.set_busy(True, "파일을 읽는 중"); self.bar.setValue(1); self.pipe.send(("load", os.path.normpath(f)))
    def dragEnterEvent(self, e):
        if not self.busy and any(u.toLocalFile().lower().endswith(EXTS) for u in e.mimeData().urls()): e.acceptProposedAction()
    def dropEvent(self, e): self.load(next(u.toLocalFile() for u in e.mimeData().urls() if u.toLocalFile().lower().endswith(EXTS)))
    def fill(self, t):
        def add(p, n):
            i = QTreeWidgetItem(p, [n[0], "부품" if n[1] else "조립품"]); i.setData(0, Qt.UserRole, n[1])
            if n[3]: i.setToolTip(0, "\n".join(f"{a}: {b}" for a, b in list(n[3].items())[:30]))
            for c in n[2]: add(i, c)
            return i
        add(self.tree, t).setExpanded(True); r = self.tree.topLevelItem(0)
        for i in range(r.childCount()): r.child(i).setExpanded(r.childCount() < 8)
    def items(self):
        s = [self.tree.topLevelItem(i) for i in range(self.tree.topLevelItemCount())]
        while s: i = s.pop(); yield i; s += [i.child(j) for j in range(i.childCount())]
    def search(self, q):
        q = q.strip().lower()
        for i in self.items(): i.setHidden(bool(q))
        if q:
            for i in self.items():
                if q in i.text(0).lower():
                    while i: i.setHidden(False); (i.parent() and i.parent().setExpanded(True)); i = i.parent()
    def selected_parts(self):
        out, s = set(), list(self.tree.selectedItems())
        while s: i = s.pop(); i.data(0, Qt.UserRole) and out.add(i.text(0)); s += [i.child(j) for j in range(i.childCount())]
        return out
    def part_color(self):
        n = self.selected_parts()
        if not n: self.msg.setText("왼쪽 트리에서 부품이나 조립품을 먼저 골라 주세요."); return
        c = QColorDialog.getColor(parent=self, title=f"부품 {len(n)}개의 색")
        if c.isValid(): self.opt.part_colors.update({k: (c.red(), c.green(), c.blue()) for k in n}); self.mark(); self.sync()
    def part_color_off(self): [self.opt.part_colors.pop(k, None) for k in self.selected_parts()]; self.mark(); self.sync()
    def mark(self):
        for i in self.items():
            c = self.opt.part_colors.get(i.text(0)) if i.data(0, Qt.UserRole) else None; m = QPixmap(12, 12); m.fill(QColor(*c) if c else Qt.transparent); i.setIcon(0, QIcon(m) if c else QIcon())
    def show_view(self, j):
        if 0 <= j < len(self.views): v = self.views[j]; self.pre.view = View(v.name, v.direction.copy(), v.axes()[1].copy(), v.target.copy(), v.size, v.distance, v.source, v.pmi); self.pre.redraw()
    def add_view(self):
        v = self.pre.view
        if v is None: return
        n, ok = QInputDialog.getText(self, "뷰 추가", "뷰 이름", text=f"뷰 {len(self.opt.user_views) + 1}"); n = n.strip()
        if not ok or not n: return
        if n in [x.name for x in self.views]: self.msg.setText("같은 이름의 뷰가 있습니다. 다른 이름을 써 주세요."); return
        self.opt.user_views.append(dict(name=n, direction=v.direction.tolist(), up=v.up.tolist(), target=v.target.tolist(), size=float(v.size))); self.view_c.addItem(n); self.view_c.setCurrentText(n); self.sync(); self.msg.setText(f"뷰 '{n}'을(를) 추가했습니다.")
    def del_view(self):
        n = self.view_c.currentText(); k = [q for q in self.opt.user_views if q["name"] == n]
        if not k: self.msg.setText("직접 추가한 뷰만 삭제할 수 있습니다."); return
        self.opt.user_views.remove(k[0]); self.opt.default_view = "등각" if self.opt.default_view == n else self.opt.default_view; self.keep = None; self.sync()
    def default_view(self):
        if self.view_c.currentText(): self.opt.default_view = self.view_c.currentText(); self.msg.setText(f"PDF를 열면 '{self.opt.default_view}' 뷰가 먼저 보입니다."); self.look.start()
    def save(self):
        try: self.opt.check()
        except ValueError as e: QMessageBox.warning(self, APP, str(e)); return
        f, _ = QFileDialog.getSaveFileName(self, "3D PDF 저장", os.path.splitext(self.path)[0] + ".pdf", "PDF 파일 (*.pdf)")
        if f: self.run(f if f.lower().endswith(".pdf") else f + ".pdf")
    def run(self, f): self.set_busy(True, "변환 시작"); self.bar.setValue(0); self.pipe.send(("convert", os.path.normpath(f), self.opt))
    def cancel(self): self.stop_worker(); self.start_worker(); p = self.path; self.forget(); self.set_busy(False, "취소했습니다."); p and self.file_l.setText(f"취소됨: {p}")
    def finished(self, f, r):
        self.set_busy(False, "완료"); m = [f"저장 위치: {f}", f"크기 {r['pdf_bytes'] / 1e6:.1f} MB · 삼각형 {r['triangles']:,}개", f"트리: 조립품 {r['assemblies']:,}개, 부품 {r['parts']:,}개, {r['depth']}단계 · 뷰 {len(r['views'])}개 · PMI {r['pmi']}개"]
        if r["missing_faces"]: m.append(f"⚠ 메시로 바꾸지 못한 면 {r['missing_faces']}개가 빠졌습니다.")
        if r["empty_parts"]: m.append(f"⚠ 파일에 형상이 없는 부품 {r['empty_parts']}개는 트리에 이름만 있습니다.")
        if r["info"].get("skipped"): m.append(f"⚠ 표시하지 못한 PMI 도형: {sum(r['info']['skipped'].values())}개")
        m += ["※ " + q for q in notes(r["info"])]
        m.append("\nPC의 Adobe Acrobat(Reader)에서 노란 띠가 보이면 [옵션] → [이 문서를 한 번만 신뢰]를 누른 뒤 그림을 누르세요."); self.last_msg = "\n".join(m); b = QMessageBox(QMessageBox.Information, APP, self.last_msg, parent=self); o = b.addButton("PDF 열기", QMessageBox.AcceptRole); b.addButton("닫기", QMessageBox.RejectRole); b.exec()
        if b.clickedButton() is o: os.startfile(f)
    def closeEvent(self, e):
        try: os.makedirs(os.path.dirname(self.conf), exist_ok=True); open(self.conf, "w", encoding="utf8").write(self.opt.to_json())
        except OSError: pass
        self.poll.stop(); self.stop_worker(); e.accept()

def run(path=None):
    app = QApplication(sys.argv); app.setApplicationName("Step3dPdf"); app.setStyle("Fusion"); app.setFont(QFont("맑은 고딕", 9)); app.styleHints().setColorScheme(Qt.ColorScheme.Light); w = Main(); w.show()
    if path: QTimer.singleShot(300, lambda: w.load(path))
    return app.exec()
