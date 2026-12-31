//! PDF 안의 3D 주석(모델, 저장된 뷰, 스크립트) 목록.
use crate::pdf::*;
use glam::{DMat4, DVec3, DVec4};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)] pub enum Kind { U3d, Prc, /// 이 프로그램이 줄여서 저장한 장면
    Scene, /// CAD 표준 파일. 저장된 묶음이 계속 읽히도록 맨 뒤에 둔다
    Step, /// 삼각형 메시 파일(STL, OBJ, GLB)
    Mesh }
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)] pub struct Section { pub center: DVec3, /// 회전 각도(도). None은 기준 축.
    pub axis: [Option<f64>; 3], pub opacity: f32, pub color: [f32; 3], pub show_plane: bool, pub show_inter: bool, pub inter_color: [f32; 3] }
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)] pub struct NodeState { pub name: String, pub visible: Option<bool>, pub opacity: Option<f32>, pub matrix: Option<DMat4> }
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)] pub struct View { pub name: String, pub c2w: Option<DMat4>, pub u3d_path: Option<String>, pub co: f64, pub ortho: Option<f64>, pub fov: f64, pub bg: Option<[f32; 3]>, pub render_mode: Option<String>, pub lighting: Option<String>, pub sections: Vec<Section>, pub nodes: Vec<NodeState>, pub reset_nodes: bool, pub default: bool,
    /// 직교 배율의 기준(OB). 주석 크기를 알게 되면 fix_scale이 ortho에 반영한다
    #[serde(skip)] pub ob: Option<String> }
#[derive(Clone, serde::Serialize, serde::Deserialize)] pub struct Model3d { pub page: usize, pub kind: Kind, pub data: Vec<u8>, pub views: Vec<View>, pub script: Option<String>, pub title: String, pub unit: Option<String>, /// PDF 주석 크기(pt)
    pub rect: (f64, f64) }

fn nums(p: &Pdf, o: &Obj) -> Vec<f64> { p.res(o).arr().map(|a| a.iter().filter_map(|x| p.res(x).num()).collect()).unwrap_or_default() }
fn color(p: &Pdf, o: &Obj) -> Option<[f32; 3]> { let v = nums(p, o); if v.len() < 3 { return None } let v = &v[v.len() - 3..]; Some([v[0] as f32, v[1] as f32, v[2] as f32]) }
pub fn mat12(v: &[f64]) -> Option<DMat4> { if v.len() < 12 || v.iter().any(|x| !x.is_finite()) { return None } Some(DMat4::from_cols(DVec4::new(v[0], v[1], v[2], 0.), DVec4::new(v[3], v[4], v[5], 0.), DVec4::new(v[6], v[7], v[8], 0.), DVec4::new(v[9], v[10], v[11], 1.))) }

/// 직교 뷰의 OS는 OB에 따라 주석의 너비·높이·짧은 쪽·긴 쪽을 1로 본 배율이다. 1pt 기준(Absolute)으로 바꾼다.
fn fix_scale(m: &mut Model3d) { let (w, h) = (m.rect.0.max(10.), m.rect.1.max(10.)); for v in &mut m.views { let k = match v.ob.take().as_deref() { Some("W") => w, Some("H") => h, Some("Min") => w.min(h), Some("Max") => w.max(h), _ => 1. }; if let Some(s) = &mut v.ortho { *s *= k } } }
fn view(p: &Pdf, o: &Obj, i: usize) -> Option<View> {
    let o = p.res(o); let d = o.dict()?; let k = |n: &str| p.key(d, n);
    let name = k("XN").text().or(k("IN").text()).filter(|s| !s.trim().is_empty()).unwrap_or(format!("뷰 {}", i + 1));
    let mut v = View { name, c2w: d.get("C2W").and_then(|m| mat12(&nums(p, m))), u3d_path: match k("U3DPath") { Obj::Arr(a) => a.last().and_then(|x| p.res(x).text()), x => x.text() }, co: k("CO").num().unwrap_or(0.), ortho: None, fov: 30., bg: None, render_mode: None, lighting: None, sections: vec![], nodes: vec![], reset_nodes: k("NR") == Obj::Bool(true), default: false, ob: None };
    if let Some(q) = k("P").dict() { let g = |n: &str| p.key(q, n); if let Some(f) = g("FOV").num() { v.fov = f.clamp(1., 179.) } if g("Subtype").name() == Some("O") { v.ortho = Some(g("OS").num().unwrap_or(1.).max(1e-12)); v.ob = g("OB").name().map(Into::into) } }
    if let Some(b) = k("BG").dict() { v.bg = b.get("C").and_then(|c| color(p, c)) }
    v.render_mode = k("RM").dict().and_then(|r| p.key(r, "Subtype").name().map(Into::into)); v.lighting = k("LS").dict().and_then(|r| p.key(r, "Subtype").name().map(Into::into));
    if let Some(a) = k("SA").arr() { for s in a { let s = p.res(s); let Some(s) = s.dict() else { continue }; let g = |n: &str| p.key(s, n); let c = s.get("C").map(|c| nums(p, c)).unwrap_or_default(); let mut ax = [Some(0.0); 3];
        match g("O").arr() { Some(a) if a.len() >= 3 => for i in 0..3 { ax[i] = p.res(&a[i]).num() }, _ => ax = [None, Some(0.), Some(0.)] }
        v.sections.push(Section { center: if c.len() >= 3 { DVec3::new(c[0], c[1], c[2]) } else { DVec3::ZERO }, axis: ax, opacity: g("PO").num().unwrap_or(0.5) as f32, color: s.get("PC").and_then(|c| color(p, c)).unwrap_or([1.; 3]), show_plane: g("PO").num().unwrap_or(0.5) > 0., show_inter: g("IV") == Obj::Bool(true), inter_color: s.get("IC").and_then(|c| color(p, c)).unwrap_or([0., 1., 0.]) }) } }
    if let Some(a) = k("NA").arr() { for n in a { let n = p.res(n); let Some(n) = n.dict() else { continue }; let g = |k: &str| p.key(n, k); let Some(name) = g("N").text() else { continue };
        v.nodes.push(NodeState { name, visible: if let Obj::Bool(b) = g("V") { Some(b) } else { None }, opacity: g("O").num().map(|x| x as f32), matrix: n.get("M").and_then(|m| mat12(&nums(p, m))) }) } }
    Some(v)
}
fn model(p: &Pdf, s: &Obj, page: usize) -> Option<Model3d> {
    let d = s.dict()?; let data = p.stream(s)?;
    let kind = if data.starts_with(b"PRC") { Kind::Prc } else if data.starts_with(b"U3D\0") { Kind::U3d } else { match p.key(d, "Subtype").name() { Some("PRC") => Kind::Prc, _ => Kind::U3d } };
    let mut views: Vec<View> = p.key(d, "VA").arr().map(|a| a.iter().enumerate().filter_map(|(i, v)| view(p, v, i)).collect()).unwrap_or_default();
    pick_default(p, &mut views, p.key(d, "DV"), d.get("DV"), p.key(d, "VA"));
    let script = d.get("OnInstantiate").and_then(|j| p.stream(&p.res(j))).map(|b| decode_text(&b));
    Some(Model3d { page, kind, data, views, script, title: String::new(), unit: None, rect: (0., 0.) })
}
fn pick_default(p: &Pdf, views: &mut Vec<View>, dv: Obj, raw: Option<&Obj>, va: Obj) {
    if views.is_empty() { if let Some(mut v) = view(p, &dv, 0) { v.default = true; views.push(v) } return }
    let i = match &dv { Obj::Num(n) => *n as usize, Obj::Name(n) => match n.as_str() { "L" => views.len() - 1, _ => 0 }, Obj::Str(_) => { let t = dv.text().unwrap_or_default(); va.arr().and_then(|a| a.iter().position(|x| p.res(x).dict().map(|d| p.key(d, "IN").text() == Some(t.clone())).unwrap_or(false))).or(views.iter().position(|v| v.name == t)).unwrap_or(0) }
        Obj::Dict(_) => { if let (Some(r), Some(a)) = (raw, va.arr()) { if let Some(i) = a.iter().position(|x| x == r) { i } else if let Some(v) = view(p, &dv, views.len()) { views.push(v); views.len() - 1 } else { 0 } } else { 0 } } _ => 0 };
    let n = views.len(); for v in views.iter_mut() { v.default = false } views[i.min(n - 1)].default = true;
}
fn name_tree(p: &Pdf, o: &Obj, out: &mut Vec<(String, Obj)>, depth: u32) { if depth > 20 { return } let o = p.res(o); let Some(d) = o.dict() else { return };
    if let Some(a) = p.key(d, "Names").arr() { for c in a.chunks_exact(2) { out.push((p.res(&c[0]).text().unwrap_or_default(), p.res(&c[1]))) } } if let Some(k) = p.key(d, "Kids").arr() { for x in k { name_tree(p, x, out, depth + 1) } } }

pub fn models(bytes: Vec<u8>) -> Result<Vec<Model3d>, String> { open("", bytes) }
pub fn open(name: &str, bytes: Vec<u8>) -> Result<Vec<Model3d>, String> {
    if !crate::step::is_step(&bytes) && crate::mesh_file::is_mesh(name, &bytes) { return Ok(vec![Model3d { page: 0, kind: Kind::Mesh, data: bytes, views: vec![], script: None, title: String::new(), unit: None, rect: (0., 0.) }]) }
    if crate::step::is_step(&bytes) { return Ok(vec![Model3d { page: 0, kind: Kind::Step, data: bytes, views: vec![], script: None, title: String::new(), unit: None, rect: (0., 0.) }]) }
    if bytes.starts_with(b"PRC") || bytes.starts_with(b"U3D\0") { let kind = if bytes[0] == b'P' { Kind::Prc } else { Kind::U3d }; return Ok(vec![Model3d { page: 0, kind, data: bytes, views: vec![], script: None, title: String::new(), unit: None, rect: (0., 0.) }]) }
    let p = Pdf::open(bytes)?; let root = p.key(&p.trailer, "Root"); let mut out = vec![]; let mut n = 0; let mut stack = vec![p.key(root.dict().ok_or("PDF 구조 오류")?, "Pages")]; let mut guard = 0;
    while let Some(o) = stack.pop() {
        guard += 1; if guard > 200_000 { break } let Some(d) = o.dict() else { continue };
        if let Some(k) = p.key(d, "Kids").arr() { for x in k.iter().rev() { stack.push(p.res(x)) } continue }
        n += 1; let ans = p.key(d, "Annots"); let Some(ans) = ans.arr() else { continue };
        for a in ans { let a = p.res(a); let Some(a) = a.dict() else { continue }; let title = p.key(a, "NM").text().or(p.key(a, "Contents").text()).unwrap_or_default();
            match p.key(a, "Subtype").name() {
                Some("3D") => { let mut s = p.key(a, "3DD"); if let Obj::Dict(r) = &s { s = p.key(r, "3DD") } if let Some(mut m) = model(&p, &s, n) {
                    if let Some(raw) = a.get("3DV") { let va = s.dict().map(|d| p.key(d, "VA")).unwrap_or(Obj::Null); pick_default(&p, &mut m.views, p.res(raw), Some(raw), va) }
                    m.unit = p.key(a, "3DU").dict().and_then(|u| p.key(u, "DU").text()); m.title = title; let r = a.get("Rect").map(|r| nums(&p, r)).unwrap_or_default(); if r.len() == 4 { m.rect = ((r[2] - r[0]).abs(), (r[3] - r[1]).abs()) } fix_scale(&mut m); out.push(m) } }
                Some("RichMedia") => { let c = p.key(a, "RichMediaContent"); let Some(c) = c.dict() else { continue }; let mut names = vec![]; name_tree(&p, &p.key(c, "Assets"), &mut names, 0);
                    for (fname, spec) in names { let l = fname.to_lowercase(); if !(l.ends_with(".u3d") || l.ends_with(".prc")) { continue } let Some(e) = spec.dict().map(|s| p.key(s, "EF")) else { continue }; let Some(e) = e.dict() else { continue };
                        let mut s = p.key(e, "F"); if s == Obj::Null { s = p.key(e, "UF") } if let Some(mut m) = model(&p, &s, n) { if m.views.is_empty() { m.views = p.key(c, "Views").arr().map(|a| a.iter().enumerate().filter_map(|(i, v)| view(&p, v, i)).collect()).unwrap_or_default(); if let Some(v) = m.views.first_mut() { v.default = true } } m.title = fname; let r = a.get("Rect").map(|r| nums(&p, r)).unwrap_or_default(); if r.len() == 4 { m.rect = ((r[2] - r[0]).abs(), (r[3] - r[1]).abs()) } fix_scale(&mut m); out.push(m) } } }
                _ => {} } }
    }
    if out.is_empty() { return Err(format!("이 PDF({n}쪽)에는 3D 모델이 없습니다.")) }
    Ok(out)
}
