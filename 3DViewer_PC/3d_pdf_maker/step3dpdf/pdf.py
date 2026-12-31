"""PRC 데이터를 3D 주석으로 넣은 PDF를 만든다."""
import io, zlib, datetime
from pypdf import PdfWriter
from pypdf.generic import (ArrayObject as Arr, BooleanObject as Bool, DictionaryObject as Dic, FloatObject as F, NameObject as N,
                           NumberObject as I, StreamObject, TextStringObject as T)
from .options import RENDER, LIGHT, ACTIVATE, RESTRICT, PRINTING

MM = 72 / 25.4

def _d(**k): return Dic({N("/" + a): b for a, b in k.items()})
def _stream(data, **k):
    s = StreamObject(); s._data = data
    for a, b in k.items(): s[N("/" + a)] = b
    return s

def write_pdf(out, prc, views, default, poster, opt, names=None):
    w = PdfWriter(); w.pdf_header = "%PDF-1.7"; pw, ph = (v * MM for v in opt.page_mm()); page = w.add_blank_page(pw, ph)
    ml, mt = opt.margin_left * MM, opt.margin_top * MM; rect = Arr(F(round(v, 3)) for v in (ml, mt, pw - ml, ph - mt)); aw, ah = pw - 2 * ml, ph - 2 * mt
    bg = Arr(F(round(c / 255, 4)) for c in opt.background); V = Arr()
    nodes = {}
    def node(n, on):                                       # 같은 항목은 한 번만 적고 뷰끼리 함께 쓴다(용량 절감)
        if (n, on) not in nodes: nodes[n, on] = w._add_object(_d(Type=N("/3DNode"), N=T(n), V=Bool(on)))
        return nodes[n, on]
    for v in views:
        mode = RENDER[opt.render]
        if mode == "SolidOutline" and names and (v.pmi is None or v.pmi): mode = "Solid"      # 외곽선이 PMI 글자 테두리까지 그려 번져 보이는 것을 막음
        V.append(w._add_object(_d(Type=N("/3DView"), XN=T(v.name), IN=T(v.name), MS=N("/M"), C2W=Arr(F(f"{x:.9f}") for x in v.c2w()), CO=F(f"{v.distance:.6f}"),
                 P=_d(Subtype=N("/O"), OB=N("/Min"), OS=F(f"{1 / v.size:.12f}")), BG=_d(Type=N("/3DBG"), Subtype=N("/SC"), CS=N("/DeviceRGB"), C=bg),
                 RM=_d(Type=N("/3DRenderMode"), Subtype=N("/" + mode)), LS=_d(Type=N("/3DLightingScheme"), Subtype=N("/" + LIGHT[opt.light])))))
        if v.pmi is not None and names:                    # 저장 뷰마다 그 뷰에 속한 PMI만 보이게
            V[-1].get_object()[N("/NA")] = Arr(node(n, k in v.pmi) for k, q in names.items() for n in q); V[-1].get_object()[N("/NR")] = Bool(True)
    data = w._add_object(_stream(zlib.compress(prc, 6), Type=N("/3D"), Subtype=N("/PRC"), Filter=N("/FlateDecode"), VA=V, DV=I(default)))
    b = io.BytesIO(); poster.save(b, "JPEG", quality=88)
    im = w._add_object(_stream(b.getvalue(), Type=N("/XObject"), Subtype=N("/Image"), Width=I(poster.width), Height=I(poster.height), ColorSpace=N("/DeviceRGB"), BitsPerComponent=I(8), Filter=N("/DCTDecode")))
    ap = w._add_object(_stream(f"q {aw:.3f} 0 0 {ah:.3f} 0 0 cm /Im Do Q".encode(), Type=N("/XObject"), Subtype=N("/Form"), BBox=Arr([F(0), F(0), F(round(aw, 3)), F(round(ah, 3))]), Resources=_d(XObject=_d(Im=im))))
    act = _d(A=N("/" + ACTIVATE[opt.activate]), AIS=N("/L"), D=N("/PI"), DIS=N("/I"), TB=Bool(opt.toolbar), NP=Bool(opt.show_tree))
    an = w._add_object(_d(Type=N("/Annot"), Subtype=N("/3D"), Rect=rect, F=I(4 | 64), NM=T("3D-1"), Contents=T(opt.title or "3D 모델"), P=page.indirect_reference,
                          AP=_d(N=ap), **{"3DD": data, "3DV": I(default), "3DA": act, "3DI": Bool(True)}))
    page[N("/Annots")] = Arr([an])
    now = datetime.datetime.now().astimezone().strftime("D:%Y%m%d%H%M%S%z"); now = now[:-2] + "'" + now[-2:]
    w.add_metadata({"/Title": opt.title, "/Author": opt.author, "/Subject": opt.subject, "/Keywords": opt.keywords, "/Creator": "3D PDF 변환기", "/Producer": "3D PDF 변환기", "/CreationDate": now})
    if opt.open_password or opt.master_password:
        p = -4 & ~(4 | 8 | 16 | 32 | 256 | 512 | 1024 | 2048)
        if opt.restrict: p |= RESTRICT[opt.allow] | PRINTING[opt.printing] | (16 if opt.copying else 0) | (512 if opt.accessibility else 0)
        else: p |= 4 | 8 | 16 | 32 | 256 | 512 | 1024 | 2048
        w.encrypt(user_password=opt.open_password, owner_password=opt.master_password or None, permissions_flag=p, algorithm="AES-256")
    with open(out, "wb") as f: w.write(f)
