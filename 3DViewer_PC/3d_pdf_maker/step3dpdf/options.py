"""변환 설정과 선택 값(Creo 10의 PDF U3D 설정과 대응)."""
from dataclasses import dataclass, field, asdict, fields
import json

PAPERS = {"A4": (210, 297), "A3": (297, 420), "A2": (420, 594), "A1": (594, 841), "A0": (841, 1189),
          "Letter(A)": (215.9, 279.4), "Tabloid(B)": (279.4, 431.8), "C": (431.8, 558.8), "D": (558.8, 863.6), "E": (863.6, 1117.6)}
# 표시 이름: PDF 표준 이름
RENDER = {"솔리드": "Solid", "솔리드 + 외곽선": "SolidOutline", "솔리드 + 와이어프레임": "SolidWireframe", "투명": "Transparent",
          "투명 + 와이어프레임": "TransparentWireframe", "일러스트": "Illustration", "음영 일러스트": "ShadedIllustration",
          "와이어프레임": "Wireframe", "음영 와이어프레임": "ShadedWireframe", "은선 와이어프레임": "HiddenWireframe",
          "꼭짓점": "Vertices", "음영 꼭짓점": "ShadedVertices", "경계 상자": "BoundingBox", "투명 경계 상자": "TransparentBoundingBox",
          "투명 경계 상자 + 외곽선": "TransparentBoundingBoxOutline"}
LIGHT = {"CAD 최적화": "CAD", "헤드램프": "Headlamp", "흰색": "White", "주간": "Day", "밝게": "Hard", "원색": "Primary",
         "야간": "Night", "파랑": "Blue", "빨강": "Red", "큐브": "Cube", "없음": "None"}
QUALITY = {"낮음(용량 최소)": (1 / 2000, 30.0), "보통": (1 / 5000, 20.0), "높음": (1 / 12000, 12.0), "매우 높음": (1 / 30000, 7.0)}  # (대각선 대비 오차, 각도)
COLOR_MODES = ("자동", "파일 색상", "부품별 배색", "묶음별 배색", "한 가지 색")
ACTIVATE = {"페이지가 열릴 때": "PO", "페이지가 보일 때": "PV", "클릭할 때": "XA"}
RESTRICT = {"모든 변경 금지": 0, "양식 입력·서명": 256, "페이지 삽입·삭제·회전": 1024, "주석·양식 입력·서명": 32 | 256, "페이지 추출 외 모두": 8 | 32 | 256}
PRINTING = {"고해상도": 4 | 2048, "저해상도": 4, "인쇄 금지": 0}
# 표준 뷰: (이름, 보는 방향, 위쪽 방향). 모델 Z축이 위쪽인 기준
STD_VIEWS = (("등각", (-1, 1, -.8), (0, 0, 1)), ("부등각", (-.55, 1, -.45), (0, 0, 1)), ("정면", (0, 1, 0), (0, 0, 1)), ("뒷면", (0, -1, 0), (0, 0, 1)),
             ("왼쪽", (1, 0, 0), (0, 0, 1)), ("오른쪽", (-1, 0, 0), (0, 0, 1)), ("위", (0, 0, -1), (0, 1, 0)), ("아래", (0, 0, 1), (0, -1, 0)))

@dataclass
class Options:
    paper: str = "A4"; landscape: bool = True; width_mm: float = 0.0; height_mm: float = 0.0     # width/height>0 이면 사용자 지정
    margin_top: float = 10.0; margin_left: float = 10.0
    background: tuple = (255, 255, 255); render: str = "솔리드 + 외곽선"; light: str = "CAD 최적화"
    quality: str = "보통"; deflection_mm: float = 0.0; angle_deg: float = 0.0                     # >0 이면 수치 직접 지정
    color_mode: str = "자동"; single_color: tuple = (150, 165, 180); part_colors: dict = field(default_factory=dict)  # 부품 이름 → (r,g,b)
    up_axis: str = "Z"; std_views: bool = True; step_views: bool = True; pmi: bool = True; pmi_in_std: bool = False; step_view_fit: bool = True; default_view: str = "등각"
    user_views: list = field(default_factory=list)   # {"name","azimuth","elevation","zoom"}
    show_tree: bool = True; toolbar: bool = True; activate: str = "클릭할 때"; attributes: bool = True
    title: str = ""; author: str = ""; subject: str = ""; keywords: str = ""
    open_password: str = ""; master_password: str = ""; restrict: bool = False; allow: str = "모든 변경 금지"
    printing: str = "고해상도"; copying: bool = True; accessibility: bool = True

    def check(self):
        for v, d, n in ((self.render, RENDER, "렌더 스타일"), (self.light, LIGHT, "조명"), (self.quality, QUALITY, "정밀도"), (self.color_mode, COLOR_MODES, "색상 방식"),
                        (self.activate, ACTIVATE, "3D 활성화"), (self.allow, RESTRICT, "허용 작업"), (self.printing, PRINTING, "인쇄"), (self.up_axis, "XYZ", "위쪽 축")):
            if v not in d: raise ValueError(f"{n} 값이 올바르지 않습니다: {v}")
        if not (self.width_mm > 0 and self.height_mm > 0) and self.paper not in PAPERS: raise ValueError(f"용지 값이 올바르지 않습니다: {self.paper}")
        w, h = self.page_mm()
        if min(w, h) < 50 or max(w, h) > 5000: raise ValueError("용지 크기는 50~5000 mm로 지정해 주세요.")
        if self.margin_left < 0 or self.margin_top < 0 or w - 2 * self.margin_left < 30 or h - 2 * self.margin_top < 30: raise ValueError("여백이 용지에 비해 너무 큽니다.")
        if self.restrict and not self.master_password: raise ValueError("권한을 제한하려면 마스터 암호를 입력해 주세요.")
        if self.master_password and self.master_password == self.open_password: raise ValueError("열기 암호와 마스터 암호는 서로 달라야 합니다.")
        if self.deflection_mm < 0 or not 0 <= self.angle_deg <= 60: raise ValueError("정밀도 수치가 올바르지 않습니다.")
    def page_mm(self):
        if self.width_mm > 0 and self.height_mm > 0: return self.width_mm, self.height_mm
        a, b = PAPERS[self.paper]; return (max(a, b), min(a, b)) if self.landscape else (min(a, b), max(a, b))
    def to_json(self):
        d = asdict(self); d.pop("open_password"); d.pop("master_password"); return json.dumps(d, ensure_ascii=False, indent=1)   # 암호는 저장하지 않음
    @classmethod
    def from_json(cls, s):
        k = {f.name for f in fields(cls)}; d = {a: b for a, b in json.loads(s).items() if a in k}
        for c in ("background", "single_color"):
            if c in d: d[c] = tuple(d[c])
        if d.get("color_mode") == "STEP 색상": d["color_mode"] = "파일 색상"      # 예전 설정
        return cls(**d)
