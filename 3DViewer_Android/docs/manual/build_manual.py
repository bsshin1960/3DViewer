# 사용 설명서 만들기: python -X utf8 docs/manual/build_manual.py  → 이 폴더의 3D뷰어_안드로이드_사용설명서.pdf
# 쪽 확인용 그림은 test_out 폴더에 생긴다.
import re,html,sys,pathlib
from playwright.sync_api import sync_playwright
import pymupdf
R=pathlib.Path(__file__).resolve().parents[2]; B=R/'docs/build'
def inl(t):
    t=re.sub(r'`([^`]+)`',r'<code>\1</code>',t); t=re.sub(r'\*\*(.+?)\*\*',r'<b>\1</b>',t)
    return re.sub(r'(?<!["=])(https?://\S+)',r'<a href="\1">\1</a>',t)
out=[];L=(R/'docs/manual/manual.md').read_text(encoding='utf-8').split('\n');i=0
while i<len(L):
    l=L[i]
    if not l.strip(): i+=1; continue
    if l.startswith('<div'): out.append(l); i+=1
    elif l.startswith('#'):
        n=len(l)-len(l.lstrip('#')); out.append(f'<h{n}>{inl(l[n+1:])}</h{n}>'); i+=1
    elif l.startswith('|'):
        rows=[]
        while i<len(L) and L[i].startswith('|'): rows.append([c.strip() for c in L[i].strip('|').split('|')]); i+=1
        h=rows[0]; feat=h[0]=='기능'; cls=' class="feat"' if feat else (f' class="c{len(h)}'+(' step' if h[0]=='단계' else '')+'"')
        t=f'<table{cls}><tr>'+''.join(f'<th>{inl(c)}</th>' for c in h)+'</tr>'
        for r in rows[2:]:
            t+='<tr>'
            for k,c in enumerate(r):
                m=c[:1] if feat and k else ''
                k2={'◎':'pl','○':'ok1','△':'pt','–':'no'}.get(m,'')
                t+=f'<td{" class=c" if feat and k else ""}>'+(f'<span class="{k2}">{m}</span>{inl(c[1:])}' if k2 else inl(c))+'</td>'
            t+='</tr>'
        out.append(t+'</table>')
    elif re.match(r'(- |\d+\. )',l):
        o='ol' if l[0].isdigit() else 'ul'; it=[]
        while i<len(L) and re.match(r'(- |\d+\. )',L[i]): it.append(re.sub(r'^(- |\d+\. )','',L[i])); i+=1
        out.append(f'<{o}>'+''.join(f'<li>{inl(x)}</li>' for x in it)+f'</{o}>')
    else:
        p=[]
        while i<len(L) and L[i].strip() and not re.match(r'[|#<]|- ',L[i]): p.append(L[i]); i+=1
        out.append('<p>'+'<br>'.join(inl(x) for x in p)+'</p>')
css='''@font-face{font-family:NSK;src:url(file:///C:/Windows/Fonts/NotoSansKR-Regular.ttf);font-weight:400}@font-face{font-family:NSK;src:url(file:///C:/Windows/Fonts/NotoSansKR-Bold.ttf);font-weight:700}@page{size:A4;margin:16mm 15mm 18mm 15mm}body{font-family:NSK,"Noto Sans KR",sans-serif;color:#1f2430;font-size:10pt;line-height:1.6;margin:0;word-break:keep-all;overflow-wrap:anywhere}
h1{font-size:20pt;margin:0 0 4px;color:#12355b}.sub{color:#5b6475;font-size:9pt;margin-bottom:14px;border-bottom:2px solid #12355b;padding-bottom:8px}
h2{font-size:13.5pt;color:#fff;background:#12355b;padding:6px 10px;border-radius:4px;margin:20px 0 10px;break-after:avoid}h3{font-size:11pt;color:#12355b;border-left:4px solid #2e7dd7;padding-left:8px;margin:14px 0 6px;break-after:avoid}
p{margin:6px 0 8px}ul,ol{margin:4px 0 10px;padding-left:20px}li{margin:2px 0}a{color:#1f5fae;text-decoration:none;font-size:8.5pt}
table{width:100%;border-collapse:collapse;margin:6px 0 10px;font-size:9pt;break-inside:avoid}th{background:#e8eef7;color:#12355b}th,td{border:1px solid #c9d3e2;padding:5px 6px;vertical-align:middle}td:first-child{font-weight:500}tr{break-inside:avoid}
.c{text-align:center}.feat{table-layout:fixed}.feat th:first-child{width:44%}.c2 td:first-child{width:36%}.c4 td:first-child{width:24%}
.pl{color:#1f5fae;font-weight:700}.ok1{color:#2b7a3b;font-weight:700}.pt{color:#b86e00;font-weight:700}.no{color:#9aa3b2}
.box{border-radius:5px;padding:8px 12px;margin:8px 0 10px;break-inside:avoid}.info{background:#eef5fd;border:1px solid #b7d3f2}.warn{background:#fff4e5;border:1px solid #f3c889}.ok{background:#edf8ef;border:1px solid #a9d8b1}
code{font-family:NSK;white-space:nowrap;background:#f1f3f6;padding:1px 4px;border-radius:3px;font-size:8.8pt}
.kpi{display:flex;gap:8px;margin:8px 0}.kpi>div{flex:1;border:1px solid #c9d3e2;border-radius:5px;padding:6px 8px;text-align:center}.kpi .n{font-size:15pt;font-weight:700;color:#12355b}.kpi .l{letter-spacing:-.4px;font-size:8pt;color:#5b6475}
.fig{text-align:center;break-inside:avoid;margin:8px 0}.fig img{width:58%;border:1px solid #c9d3e2}.cap{font-size:8.5pt;color:#5b6475}
.step td:first-child{width:7%!important;text-align:center}.flow{display:flex;align-items:center;justify-content:space-between;margin:10px 0;break-inside:avoid;font-size:9pt}.flow span{border:1px solid #b7d3f2;background:#eef5fd;border-radius:5px;padding:7px 9px;text-align:center;line-height:1.4}.flow b{color:#2e7dd7}'''
doc=f'<!DOCTYPE html><html lang="ko"><head><meta charset="utf-8"><title>3D 뷰어 안드로이드 앱 사용 설명서</title><base href="{R.as_uri()}/docs/manual/"><style>{css}</style></head><body>{"".join(out)}</body></html>'
(R/'docs/manual/manual.html').write_text(doc,encoding='utf-8'); pdf=R/'3D뷰어_안드로이드_사용설명서.pdf'
with sync_playwright() as pw:
    b=pw.chromium.launch(channel='chrome'); g=b.new_page(viewport={'width':680,'height':1000}); g.emulate_media(media='print'); g.goto((R/'docs/manual/manual.html').as_uri()); g.wait_for_timeout(500)
    print(g.evaluate((B/'pager.js').read_text(encoding='utf-8'),{'H':990}))
    print('넘침',g.evaluate('document.documentElement.scrollWidth'))
    g.pdf(path=str(pdf),format='A4',print_background=True,prefer_css_page_size=True,display_header_footer=True,header_template='<span></span>',footer_template='<div style="font-size:8px;width:100%;text-align:center;color:#5b6475"><span class="pageNumber"></span> / <span class="totalPages"></span></div>'); b.close()
S=pathlib.Path(sys.argv[1]) if len(sys.argv)>1 else R/'test_out'; S.mkdir(exist_ok=True); d=pymupdf.open(pdf); print(len(d),'쪽',pdf.stat().st_size//1024,'KB',{f[3] for p in d for f in p.get_fonts()})
from PIL import Image
im=[]
for p in d:
    q=p.get_pixmap(dpi=80); im.append(Image.frombytes('RGB',(q.width,q.height),q.samples))
for k in range(0,len(im),4):
    w,h=im[0].size; s=Image.new('RGB',(w*2+10,h*2+10),'gray')
    for j,x in enumerate(im[k:k+4]): s.paste(x,((j%2)*(w+10),(j//2)*(h+10)))
    s.save(S/f'sheet{k//4}.png')
