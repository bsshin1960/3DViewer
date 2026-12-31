//! 삼각형 메시 파일(STL, OBJ, GLB/glTF) 읽기.
use crate::scene::*;
use glam::{DMat4, Mat4, Quat, Vec2, Vec3};
use serde_json::Value;
use std::collections::HashMap;

const MAX: usize = 60_000_000;
fn is_stl_bin(d: &[u8]) -> bool { if d.len() < 134 { return false } let n = u32::from_le_bytes(d[80..84].try_into().unwrap()) as usize; n > 0 && n <= MAX && (84 + n * 50 == d.len() || (84 + n * 50 < d.len() && d.len() - 84 - n * 50 < 4096)) }
fn head(d: &[u8]) -> &[u8] { let d = d.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(d); &d[d.iter().position(|c| !c.is_ascii_whitespace()).unwrap_or(d.len())..] }
fn has(d: &[u8], w: &[u8]) -> bool { d.windows(w.len()).any(|x| x == w) }
/// 내용으로 형식을 알아본다. OBJ는 정해진 머리글이 없어 이름도 함께 본다.
pub fn is_mesh(name: &str, d: &[u8]) -> bool {
    if d.starts_with(b"%PDF") { return false } let e = name.rsplit('.').next().unwrap_or("").to_lowercase(); let h = head(d); let h = &h[..h.len().min(65536)];
    d.starts_with(b"glTF") || is_stl_bin(d) || (h.starts_with(b"solid") && has(h, b"facet")) || matches!(e.as_str(), "stl" | "obj" | "glb" | "gltf") || (h.starts_with(b"{") && has(h, b"\"asset\""))
        || (h.len() > 8 && [&b"v "[..], b"\nv ", b"mtllib "].iter().any(|w| h.starts_with(w) || has(h, w)) && (has(d, b"\nf ") || has(d, b"\nl ")) && std::str::from_utf8(&h[..h.len().min(200)]).is_ok())
}
pub fn load(d: &[u8]) -> Result<Scene, String> {
    if d.starts_with(b"glTF") || head(d).starts_with(b"{") { return glb(d) } if is_stl_bin(d) { return stl_bin(d) } let h = head(d);
    if h.starts_with(b"solid") && has(&h[..h.len().min(65536)], b"facet") { return stl_text(h) } if h.starts_with(b"solid") && h.len() < 400 { return Err("STL 파일에 형상이 없습니다.".into()) }
    if d.len() >= 84 && !d[..d.len().min(4096)].iter().all(|c| *c >= 9 && *c < 128 || *c >= 128) { return Err("파일이 잘렸거나 손상되었습니다.".into()) } obj(d)
}

/// 같은 자리의 점을 하나로 합친다. 외곽선·측정은 이웃 면을 알아야 한다.
#[derive(Default)] struct Weld { pos: Vec<Vec3>, map: HashMap<[u32; 3], u32, std::hash::BuildHasherDefault<Fx>> }
#[derive(Default)] struct Fx(u64);
impl std::hash::Hasher for Fx { fn finish(&self) -> u64 { self.0 ^ (self.0 >> 29) } fn write(&mut self, b: &[u8]) { for c in b.chunks(4) { let mut x = [0; 4]; x[..c.len()].copy_from_slice(c); self.write_u32(u32::from_le_bytes(x)) } } fn write_u32(&mut self, x: u32) { self.0 = (self.0.rotate_left(5) ^ x as u64).wrapping_mul(0x517cc1b727220a95) } fn write_usize(&mut self, _: usize) {} }
impl Weld { fn add(&mut self, p: Vec3) -> u32 { let p = p + Vec3::ZERO; let n = self.pos.len() as u32; let k = *self.map.entry(p.to_array().map(f32::to_bits)).or_insert(n); if k == n { self.pos.push(p) } k } }

/// 한 부품으로 모으는 삼각형. 법선이 0이면 나중에 계산한다.
#[derive(Default)] struct Part { w: Weld, tris: Vec<[u32; 3]>, nrm: Vec<[Vec3; 3]>, col: Vec<[[u8; 4]; 3]>, uv: Vec<[Vec2; 3]>, mat: Vec<u32>, lines: Vec<[u32; 2]>, points: Vec<u32> }
impl Part {
    fn empty(&self) -> bool { self.tris.is_empty() && self.lines.is_empty() && self.points.is_empty() }
    /// 메시와, 그룹 차례대로의 재질 번호
    fn mesh(self, name: &str) -> (Mesh, Vec<usize>) {
        let sm = if self.nrm.is_empty() || self.nrm.iter().any(|n| n.iter().any(|v| *v == Vec3::ZERO)) { smooth_normals(&self.w.pos, &self.tris, 30.) } else { vec![] };
        let mut b = MeshBuilder::new(name, self.w.pos, self.tris.len()); let white = [255; 4];
        for (i, t) in self.tris.iter().enumerate() { let q = [0, 1, 2].map(|k| { let mut n = self.nrm.get(i).map(|n| n[k]).unwrap_or(Vec3::ZERO); if n == Vec3::ZERO { n = sm[i][k] } b.vert(Vert { p: t[k], n, c: self.col.get(i).map(|c| c[k]).unwrap_or(white), uv: self.uv.get(i).map(|u| u[k]).unwrap_or(Vec2::ZERO) }) }); b.m.tris.push(q) }
        let mut v = |p: u32| b.vert(Vert { p, n: Vec3::Z, c: white, uv: Vec2::ZERO }); let ls: Vec<[u32; 2]> = self.lines.iter().map(|l| l.map(&mut v)).collect(); let ps: Vec<u32> = self.points.iter().map(|p| v(*p)).collect(); b.m.lines = ls; b.m.points = ps;
        b.m.has_color = !self.col.is_empty() && self.col.iter().any(|c| c.iter().any(|c| *c != white)); b.m.has_uv = self.uv.iter().any(|u| u.iter().any(|u| *u != Vec2::ZERO));
        // 쓰인 재질만 0부터 다시 매긴다
        let mut used: Vec<u32> = self.mat.clone(); used.sort_unstable(); used.dedup(); let mt = self.mat.iter().map(|m| used.binary_search(m).unwrap() as u32).collect(); (b.finish(mt), if used.is_empty() { vec![0] } else { used.into_iter().map(|x| x as usize).collect() })
    }
    fn tri(&mut self, p: [Vec3; 3], n: [Vec3; 3], mat: u32) -> bool { if p.iter().any(|p| !p.is_finite()) { return false } let t = p.map(|p| self.w.add(p)); if t[0] == t[1] || t[1] == t[2] || t[0] == t[2] { return false } self.tris.push(t); self.nrm.push(n.map(|n| if n.is_finite() { n.normalize_or_zero() } else { Vec3::ZERO })); self.mat.push(mat); true }
}
fn put(s: &mut Scene, parent: Option<usize>, name: &str, p: Part) { if p.empty() { return } let (m, mats) = p.mesh(name); let i = s.add_node(name, parent, DMat4::IDENTITY, NodeKind::Model); s.meshes.push(m); s.nodes[i].mesh = Some(s.meshes.len() - 1); s.nodes[i].mats = mats }
fn mat(name: &str, c: [f32; 3], o: f32) -> Material { Material { name: name.into(), diffuse: c, ambient: c.map(|x| x * 0.3), opacity: o, ..Default::default() } }

fn stl_bin(d: &[u8]) -> Result<Scene, String> {
    let n = u32::from_le_bytes(d[80..84].try_into().unwrap()) as usize; let mut p = Part::default(); p.tris.reserve(n); p.nrm.reserve(n); p.mat.reserve(n); let mut bad = 0;
    for r in d[84..].chunks_exact(50).take(n) { let f = |i: usize| f32::from_le_bytes(r[i..i + 4].try_into().unwrap()); let v = |i: usize| Vec3::new(f(i), f(i + 4), f(i + 8)); let q = [v(12), v(24), v(36)]; if q.iter().any(|p| !p.is_finite()) { bad += 1 } p.tri(q, [Vec3::ZERO; 3], 0); } p.nrm.clear();
    let mut s = Scene { unit_m: None, materials: vec![Material::default()], ..Default::default() }; if bad > 0 { s.warnings.push(format!("좌표가 잘못된 삼각형 {bad}개를 뺐습니다.")) } put(&mut s, None, "형상", p); Ok(s)
}
fn stl_text(d: &[u8]) -> Result<Scene, String> {
    let t = String::from_utf8_lossy(d); let mut s = Scene { materials: vec![Material::default()], ..Default::default() }; let (mut p, mut v, mut name) = (Part::default(), vec![], String::new());
    let mut end = |p: &mut Part, name: &str| { let mut q = std::mem::take(p); q.nrm.clear(); put(&mut s, None, if name.is_empty() { "형상" } else { name }, q) };
    for l in t.lines() { let l = l.trim(); let k = l.split_whitespace().next().unwrap_or("").to_ascii_lowercase(); match k.as_str() {
        "solid" => name = l[5..].trim().to_string(), "endsolid" => end(&mut p, &name), "vertex" => v.push(nums(&l[6..])), "endloop" => { if v.len() >= 3 { for i in 1..v.len() - 1 { p.tri([v[0], v[i], v[i + 1]], [Vec3::ZERO; 3], 0); } } v.clear() } _ => {} } }
    end(&mut p, &name); if s.meshes.is_empty() { return Err("STL 파일에 형상이 없습니다.".into()) } Ok(s)
}
fn nums(l: &str) -> Vec3 { let mut i = l.split_whitespace().map(|x| x.parse::<f32>().unwrap_or(f32::NAN)); let mut f = || i.next().unwrap_or(f32::NAN); Vec3::new(f(), f(), f()) }

/// OBJ. PC에서는 같은 폴더의 재질 파일(.mtl) 내용을 뒤에 붙여 넘긴다.
fn obj(d: &[u8]) -> Result<Scene, String> {
    let t = String::from_utf8_lossy(d); let mut s = Scene { unit_m: t.lines().take(3).any(|l| l.starts_with('#') && l.contains("(mm)")).then_some(0.001), materials: vec![Material::default()], ..Default::default() }; let mut names: HashMap<String, usize> = HashMap::new();
    if t.contains("newmtl") { let mut cur = 0; for l in t.lines() { let l = l.trim(); let (k, r) = l.split_once(char::is_whitespace).unwrap_or((l, "")); let r = r.trim(); match k { "newmtl" => { cur = s.materials.len(); s.materials.push(mat(r, [0.75, 0.75, 0.78], 1.)); names.insert(r.into(), cur); } _ if cur == 0 => {} "Kd" => { let c = nums(r); if c.is_finite() { let c = c.clamp(Vec3::ZERO, Vec3::ONE).to_array(); s.materials[cur].diffuse = c; s.materials[cur].ambient = c.map(|x| x * 0.3) } } "d" => if let Ok(o) = r.parse::<f32>() { s.materials[cur].opacity = o.clamp(0.02, 1.) }, "Tr" => if let Ok(o) = r.parse::<f32>() { s.materials[cur].opacity = (1. - o).clamp(0.02, 1.) }, _ => {} } } }
    let (mut v, mut vn, mut vc): (Vec<Vec3>, Vec<Vec3>, Vec<[u8; 4]>) = Default::default(); let (mut p, mut name, mut cm, mut color, mut bad) = (Part::default(), String::new(), 0usize, false, 0); let (mut out, mut named): (Vec<(String, Part)>, bool) = (vec![], false); let (mut fv, mut long): (Vec<(usize, Option<usize>)>, String) = Default::default();
    let ix = |x: &str, n: usize| -> Option<usize> { let i: i64 = x.parse().ok()?; let i = if i < 0 { n as i64 + i } else { i - 1 }; (i >= 0 && (i as usize) < n).then_some(i as usize) };
    for l in t.lines() {
        // 줄 끝의 \ 는 다음 줄로 이어진다
        let l0 = l.trim_end(); if let Some(x) = l0.strip_suffix('\\') { long.push_str(x); long.push(' '); continue } let joined; let l = if long.is_empty() { l0.trim_start() } else { long.push_str(l0); joined = std::mem::take(&mut long); joined.trim() };
        let (k, r) = l.split_once(char::is_whitespace).unwrap_or((l, "")); match k {
            "v" => { let a: Vec<f32> = r.split_whitespace().map(|x| x.parse().unwrap_or(f32::NAN)).collect(); v.push(if a.len() >= 3 { Vec3::new(a[0], a[1], a[2]) } else { Vec3::NAN }); vc.push(if a.len() >= 6 { color = true; let c = |i: usize| (a[i].clamp(0., 1.) * 255.).round() as u8; [c(3), c(4), c(5), 255] } else { [255; 4] }) }
            "vn" => vn.push(nums(r)),
            "f" => { fv.clear(); let mut ok = true; for w in r.split_whitespace() { if w.starts_with('#') { break } let mut q = w.split('/'); match ix(q.next().unwrap_or(""), v.len()) { Some(i) => { q.next(); fv.push((i, q.next().and_then(|x| ix(x, vn.len())))) } None => ok = false } } if !ok || fv.len() < 3 { bad += 1; continue }
                for t in fan(&fv.iter().map(|x| v[x.0]).collect::<Vec<_>>()) { let c = t.map(|i| fv[i]); if p.tri(c.map(|x| v[x.0]), c.map(|x| x.1.map(|i| vn[i]).unwrap_or(Vec3::ZERO)), cm as u32) { p.col.push(c.map(|x| vc[x.0])) } } }
            "l" => { let i: Vec<u32> = r.split_whitespace().filter_map(|w| ix(w.split('/').next().unwrap_or(""), v.len())).filter(|&i| v[i].is_finite()).map(|i| p.w.add(v[i])).collect(); p.lines.extend(i.windows(2).map(|w| [w[0], w[1]])) }
            "o" | "g" => { let n = r.trim(); let n = if n.is_empty() || n == "default" { "형상" } else { n }; if k == "o" { named = true } else if named { continue } if n != name || k == "o" { out.push((std::mem::replace(&mut name, n.into()), std::mem::take(&mut p))) } }
            "usemtl" => cm = names.get(r.trim()).copied().unwrap_or(0), _ => {} }
    }
    out.push((name, p)); // 같은 이름은 한 부품으로 이어지지 않아도 그대로 나눈다
    for (n, mut p) in out { if !color { p.col.clear() } put(&mut s, None, if n.is_empty() { "형상" } else { &n }, p) } if bad > 0 { s.warnings.push(format!("읽지 못한 면 {bad}개를 뺐습니다.")) } if s.meshes.is_empty() { return Err("OBJ 파일에 형상이 없습니다.".into()) } Ok(s)
}
/// 다각형을 삼각형으로. 오목한 면은 귀 자르기로 나눈다.
fn fan(p: &[Vec3]) -> Vec<[usize; 3]> {
    let n = p.len(); let f = || (1..n - 1).map(|i| [0, i, i + 1]).collect(); if n == 3 { return f() } let mut nn = Vec3::ZERO; for i in 0..n { let (a, b) = (p[i] - p[0], p[(i + 1) % n] - p[0]); nn += a.cross(b) } let nn = nn.normalize_or_zero(); if nn == Vec3::ZERO { return f() }
    if (0..n).all(|i| (p[(i + 1) % n] - p[i]).cross(p[(i + 2) % n] - p[(i + 1) % n]).dot(nn) >= 0.) { return f() } let u = nn.any_orthonormal_vector(); let w = nn.cross(u); let flat: Vec<f64> = p.iter().flat_map(|q| { let q = *q - p[0]; [q.dot(u) as f64, q.dot(w) as f64] }).collect();
    match earcutr::earcut(&flat, &[], 2) { Ok(t) if t.len() == (n - 2) * 3 => t.chunks_exact(3).map(|c| { let q = [c[0], c[1], c[2]]; let k = (p[q[1]] - p[q[0]]).cross(p[q[2]] - p[q[0]]).dot(nn); if k < 0. { [q[0], q[2], q[1]] } else { q } }).collect(), _ => f() }
}

struct Gl<'a> { j: Value, bufs: Vec<std::borrow::Cow<'a, [u8]>> }
fn us(v: &Value) -> Option<usize> { v.as_u64().map(|x| x as usize) }
fn fl<const N: usize>(v: &Value) -> Option<[f32; N]> { let a = v.as_array()?; if a.len() < N { return None } let mut o = [0.; N]; for i in 0..N { o[i] = a[i].as_f64()? as f32 } Some(o) }
fn b64(s: &str) -> Vec<u8> { let (mut o, mut a, mut n) = (Vec::with_capacity(s.len() * 3 / 4), 0u32, 0); for c in s.bytes() { let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' | b'-' => 62, b'/' | b'_' => 63, _ => continue }; a = a << 6 | v as u32; n += 6; if n >= 8 { n -= 8; o.push((a >> n) as u8); a &= (1 << n) - 1 } } o }
impl Gl<'_> {
    fn view(&self, i: usize) -> Option<(&[u8], usize)> { let v = &self.j["bufferViews"][i]; let b = self.bufs.get(us(&v["buffer"])?)?; let o = us(&v["byteOffset"]).unwrap_or(0); Some((b.get(o..o.checked_add(us(&v["byteLength"])?)?)?, us(&v["byteStride"]).unwrap_or(0))) }
    /// 접근자를 실수 배열로 읽는다. 돌려주는 값: (한 항목의 개수, 값)
    fn acc(&self, i: usize) -> Option<(usize, Vec<f32>)> { let (n, v) = self.raw(i)?; Some((n, v.into_iter().map(|x| x as f32).collect())) }
    fn raw(&self, i: usize) -> Option<(usize, Vec<f64>)> {
        let a = &self.j["accessors"][i]; let n = match a["type"].as_str()? { "SCALAR" => 1, "VEC2" => 2, "VEC3" => 3, "VEC4" | "MAT2" => 4, "MAT3" => 9, "MAT4" => 16, _ => return None }; let cnt = us(&a["count"])?; if cnt > MAX * 3 { return None } let ct = us(&a["componentType"])?; let nz = a["normalized"].as_bool().unwrap_or(false);
        let mut o = match us(&a["bufferView"]) { None => { let k = cnt.checked_mul(n)?; if k > 40_000_000 { return None } vec![0.; k] } Some(v) => { let (d, st) = self.view(v)?; self.read(d, us(&a["byteOffset"]).unwrap_or(0), st, ct, n, cnt, nz)? } };
        let s = &a["sparse"]; if s.is_object() { let c = us(&s["count"])?; let (id, vd) = (self.view(us(&s["indices"]["bufferView"])?)?.0, self.view(us(&s["values"]["bufferView"])?)?.0); let ix = self.read(id, us(&s["indices"]["byteOffset"]).unwrap_or(0), 0, us(&s["indices"]["componentType"])?, 1, c, false)?; let vs = self.read(vd, us(&s["values"]["byteOffset"]).unwrap_or(0), 0, ct, n, c, nz)?; for (k, i) in ix.iter().enumerate() { let i = *i as usize; if i < cnt { o[i * n..i * n + n].copy_from_slice(&vs[k * n..k * n + n]) } } } Some((n, o))
    }
    fn read(&self, d: &[u8], off: usize, st: usize, ct: usize, n: usize, cnt: usize, nz: bool) -> Option<Vec<f64>> {
        let sz = match ct { 5120 | 5121 => 1, 5122 | 5123 => 2, 5125 | 5126 => 4, _ => return None }; let st = if st == 0 { sz * n } else { st }; if cnt == 0 { return Some(vec![]) } if off.checked_add((cnt - 1).checked_mul(st)?)?.checked_add(sz * n)? > d.len() { return None } let mut o = Vec::with_capacity(cnt * n);
        for i in 0..cnt { for k in 0..n { let b = &d[off + i * st + k * sz..]; o.push(match ct { 5120 => { let x = b[0] as i8 as f64; if nz { (x / 127.).max(-1.) } else { x } } 5121 => { let x = b[0] as f64; if nz { x / 255. } else { x } } 5122 => { let x = i16::from_le_bytes([b[0], b[1]]) as f64; if nz { (x / 32767.).max(-1.) } else { x } } 5123 => { let x = u16::from_le_bytes([b[0], b[1]]) as f64; if nz { x / 65535. } else { x } } 5125 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64, _ => f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64 }) } } Some(o)
    }
    fn v3(&self, v: &Value) -> Option<Vec<Vec3>> { let (n, a) = self.acc(us(v)?)?; (n == 3).then(|| a.chunks_exact(3).map(Vec3::from_slice).collect()) }
}
fn srgb(c: f32) -> f32 { let c = c.clamp(0., 1.); if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1. / 2.4) - 0.055 } }
fn glb(d: &[u8]) -> Result<Scene, String> {
    let bad = || "GLB 파일이 잘렸거나 손상되었습니다.".to_string(); let (mut js, mut bin): (&[u8], Option<&[u8]>) = (d, None);
    if d.starts_with(b"glTF") { if d.len() < 20 { return Err(bad()) } let r = |i: usize| u32::from_le_bytes(d[i..i + 4].try_into().unwrap()) as usize; if r(4) != 2 { return Err(format!("GLB {} 버전은 지원하지 않습니다. 2.0으로 저장해 주세요.", r(4))) } let mut o = 12; js = &[]; while o + 8 <= d.len() { let (l, t) = (r(o), &d[o + 4..o + 8]); let e = o.checked_add(8 + l).filter(|e| *e <= d.len()).ok_or_else(bad)?; let b = &d[o + 8..e]; if t == b"JSON" { js = b } else if t == b"BIN\0" && bin.is_none() { bin = Some(b) } o = e } }
    let js = js.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(js); let j: Value = serde_json::from_slice(js).map_err(|_| bad())?; let mut s = Scene { unit_m: Some(1.), materials: vec![], ..Default::default() };
    if let Some(a) = j["extensionsRequired"].as_array() { for e in a.iter().filter_map(|e| e.as_str()) { if matches!(e, "KHR_draco_mesh_compression" | "EXT_meshopt_compression" | "KHR_meshopt_compression") { return Err("압축된 GLB(Draco, Meshopt)는 지원하지 않습니다. 압축하지 않고 다시 저장해 주세요.".into()) } if e == "KHR_texture_basisu" { s.warnings.push("이 GLB의 그림 형식(KTX2)은 표시하지 못해 색만 보여 줍니다.".into()) } } }
    let mut bufs = vec![]; for (i, b) in j["buffers"].as_array().into_iter().flatten().enumerate() { bufs.push(match b["uri"].as_str() { Some(u) if u.starts_with("data:") => std::borrow::Cow::Owned(b64(u.split_once(',').map(|x| x.1).unwrap_or(""))), Some(_) => return Err("형상이 다른 파일(.bin)에 나뉘어 있는 glTF입니다. 파일 하나로 된 GLB로 저장해 주세요.".into()), None if i == 0 => std::borrow::Cow::Borrowed(bin.unwrap_or(&[])), None => return Err(bad()) }) }
    let g = Gl { j, bufs }; let j = &g.j; let mut lost = false;
    // 그림과 재질
    let mut tex: HashMap<usize, Option<usize>> = HashMap::new(); for m in j["materials"].as_array().into_iter().flatten() {
        let p = &m["pbrMetallicRoughness"]; let sg = &m["extensions"]["KHR_materials_pbrSpecularGlossiness"]; let c: [f32; 4] = fl(&p["baseColorFactor"]).or(fl(&sg["diffuseFactor"])).unwrap_or([1.; 4]); let blend = m["alphaMode"] == "BLEND"; let mut o = mat(m["name"].as_str().unwrap_or("재질"), [srgb(c[0]), srgb(c[1]), srgb(c[2])], if blend { c[3].clamp(0.02, 1.) } else { 1. });
        if let Some(e) = fl::<3>(&m["emissiveFactor"]) { o.emissive = e.map(srgb) } if m["emissiveTexture"].is_object() { o.emissive = [0.; 3] }
        let ti = us(&p["baseColorTexture"]["index"]).or(us(&sg["diffuseTexture"]["index"])); if let Some(t) = ti { let im = us(&j["textures"][t]["source"]).or(us(&j["textures"][t]["extensions"]["EXT_texture_webp"]["source"])); o.tex = im.and_then(|im| *tex.entry(im).or_insert_with(|| { let i = &j["images"][im]; let own; let b: &[u8] = match i["uri"].as_str() { Some(u) if u.starts_with("data:") => { own = b64(u.split_once(',')?.1); &own } Some(_) => return None, None => g.view(us(&i["bufferView"])?)?.0 }; let r = image::load_from_memory(b).ok()?.to_rgba8(); s.textures.push(Texture { name: i["name"].as_str().unwrap_or("그림").into(), w: r.width(), h: r.height(), rgba: r.into_raw() }); Some(s.textures.len() - 1) })); if o.tex.is_none() { lost = true } }
        s.materials.push(o) }
    let def = s.materials.len(); s.materials.push(Material::default()); if lost && s.warnings.is_empty() { s.warnings.push("GLB 안의 그림 일부를 읽지 못해 색만 보여 줍니다.".into()) }
    // 노드. 부모가 항상 자식보다 앞에 오도록 위에서부터 넣는다. GLB는 Y가 위쪽이라 Z가 위쪽이 되게 세운다.
    let nodes = j["nodes"].as_array().cloned().unwrap_or_default(); let local = |n: &Value| -> Mat4 { let m = if let Some(m) = fl::<16>(&n["matrix"]) { Mat4::from_cols_array(&m) } else { let q = Quat::from_array(fl(&n["rotation"]).unwrap_or([0., 0., 0., 1.])); Mat4::from_scale_rotation_translation(fl(&n["scale"]).unwrap_or([1.; 3]).into(), if q.length_squared() > 1e-6 { q.normalize() } else { Quat::IDENTITY }, fl(&n["translation"]).unwrap_or([0.; 3]).into()) }; if m.is_finite() { m } else { Mat4::IDENTITY } };
    let mut par = vec![None; nodes.len()]; for (i, n) in nodes.iter().enumerate() { for c in n["children"].as_array().into_iter().flatten().filter_map(us) { if c < par.len() && c != i && par[c].is_none() { par[c] = Some(i) } } }
    let mut roots: Vec<usize> = j["scenes"][us(&j["scene"]).unwrap_or(0)]["nodes"].as_array().map(|a| a.iter().filter_map(us).filter(|i| *i < nodes.len()).collect()).unwrap_or_default(); if roots.is_empty() { roots = (0..nodes.len()).filter(|i| par[*i].is_none()).collect() }
    let gw = |mut i: usize| -> Mat4 { let mut m = local(&nodes[i]); let mut k = 0; while let Some(p) = par[i] { m = local(&nodes[p]) * m; i = p; k += 1; if k > nodes.len() { break } } m };
    let rx = DMat4::from_rotation_x(std::f64::consts::FRAC_PI_2); let one = roots.len() == 1; let up = if one { None } else { Some(s.add_node("모델", None, rx, NodeKind::Group)) }; let mut cache: HashMap<usize, (usize, Vec<usize>)> = HashMap::new(); let mut seen = vec![false; nodes.len()]; let mut st: Vec<(usize, Option<usize>)> = roots.iter().rev().map(|r| (*r, up)).collect(); let mut fails = 0;
    if nodes.is_empty() { for m in j["meshes"].as_array().into_iter().flatten() { let nm = m["name"].as_str().unwrap_or("형상").to_string(); let (p, f) = prims(&g, m, def, None); fails += f; if !p.empty() { let i = s.add_node(&nm, up, DMat4::IDENTITY, NodeKind::Model); let (ms, mt) = p.mesh(&nm); s.meshes.push(ms); s.nodes[i].mesh = Some(s.meshes.len() - 1); s.nodes[i].mats = mt } } }
    while let Some((i, pa)) = st.pop() { if std::mem::replace(&mut seen[i], true) { continue } let n = &nodes[i]; let mi = us(&n["mesh"]); let nm = n["name"].as_str().filter(|x| !x.is_empty()).or(mi.and_then(|m| j["meshes"][m]["name"].as_str())).unwrap_or(if mi.is_some() { "형상" } else { "묶음" }).to_string();
        let k = s.add_node(&nm, pa, if pa.is_none() { rx } else { DMat4::IDENTITY } * local(n).as_dmat4(), if mi.is_some() { NodeKind::Model } else { NodeKind::Group }); s.nodes[k].visible = n["extensions"]["KHR_node_visibility"]["visible"].as_bool().unwrap_or(true);
        if let Some(mi) = mi { let skin = us(&n["skin"]).and_then(|q| { let q = &j["skins"][q]; let jt: Vec<usize> = q["joints"].as_array()?.iter().filter_map(us).collect(); if jt.iter().any(|x| *x >= nodes.len()) { return None } let ib = us(&q["inverseBindMatrices"]).and_then(|a| g.acc(a)).filter(|a| a.0 == 16).map(|a| a.1).unwrap_or_default(); let inv = gw(i).inverse(); Some(jt.iter().enumerate().map(|(x, &w)| inv * gw(w) * ib.get(x * 16..x * 16 + 16).map(Mat4::from_cols_slice).unwrap_or(Mat4::IDENTITY)).collect::<Vec<_>>()) });
            let hit = if skin.is_none() { cache.get(&mi).cloned() } else { None }; let r = hit.or_else(|| { let (p, f) = prims(&g, &j["meshes"][mi], def, skin.as_deref()); fails += f; if p.empty() { return None } let (m, mt) = p.mesh(j["meshes"][mi]["name"].as_str().unwrap_or(&nm)); s.meshes.push(m); let r = (s.meshes.len() - 1, mt); if skin.is_none() { cache.insert(mi, r.clone()); } Some(r) }); if let Some((m, mt)) = r { s.nodes[k].mesh = Some(m); s.nodes[k].mats = mt } }
        for c in n["children"].as_array().into_iter().flatten().filter_map(us).collect::<Vec<_>>().into_iter().rev() { if c < nodes.len() { st.push((c, Some(k))) } } }
    if s.meshes.is_empty() { return Err(if fails > 0 { bad() } else { "GLB 파일에 형상이 없습니다.".into() }) } if fails > 0 { s.warnings.push(format!("읽지 못한 형상 {fails}개를 뺐습니다.")) } if j["animations"].as_array().map(|a| !a.is_empty()).unwrap_or(false) { s.warnings.push("GLB의 움직임은 지원하지 않아 멈춘 모습으로 보여 줍니다.".into()) } Ok(s)
}
/// 한 메시의 조각들을 부품 하나로 모은다. 돌려주는 값: (부품, 읽지 못한 조각 수)
fn prims(g: &Gl, m: &Value, def: usize, skin: Option<&[Mat4]>) -> (Part, usize) {
    let mut p = Part::default(); let mut fails = 0; let list = m["primitives"].as_array().map(|a| &a[..]).unwrap_or(&[]); let anyc = list.iter().any(|q| !q["attributes"]["COLOR_0"].is_null()); let anyt = list.iter().any(|q| !q["attributes"]["TEXCOORD_0"].is_null());
    for q in list { if (|| -> Option<()> {
        let a = &q["attributes"]; let mut pos = g.v3(&a["POSITION"])?; let mut nr = g.v3(&a["NORMAL"]).unwrap_or_default(); let mt = us(&q["material"]).filter(|x| *x < def).unwrap_or(def); let tm = &g.j["materials"][mt]; let ti = &tm["pbrMetallicRoughness"]["baseColorTexture"]; let ts = us(&ti["texCoord"]).unwrap_or(0);
        for (t, w) in q["targets"].as_array().into_iter().flatten().zip(m["weights"].as_array().into_iter().flatten()) { let w = w.as_f64()? as f32; if w != 0. { if let Some(d) = g.v3(&t["POSITION"]) { for (p, d) in pos.iter_mut().zip(d) { *p += d * w } } } }
        if let Some(sk) = skin { if let (Some((4, ji)), Some((4, wt))) = (us(&a["JOINTS_0"]).and_then(|x| g.acc(x)), us(&a["WEIGHTS_0"]).and_then(|x| g.acc(x))) { for i in 0..pos.len().min(ji.len() / 4).min(wt.len() / 4) { let mut k = Mat4::ZERO; let mut sum = 0.; for c in 0..4 { let w = wt[i * 4 + c]; if let Some(j) = sk.get(ji[i * 4 + c] as usize) { k += *j * w; sum += w } } if sum > 1e-6 { pos[i] = k.transform_point3(pos[i]); if sum < 0.999 { pos[i] /= sum } if let Some(n) = nr.get_mut(i) { *n = k.transform_vector3(*n) } } } } }
        let uv = us(&a[format!("TEXCOORD_{ts}").as_str()]).and_then(|x| g.acc(x)).filter(|x| x.0 == 2).map(|x| x.1).unwrap_or_default(); let xf = &ti["extensions"]["KHR_texture_transform"]; let (of, sc, ro) = (fl::<2>(&xf["offset"]).unwrap_or([0.; 2]), fl::<2>(&xf["scale"]).unwrap_or([1.; 2]), xf["rotation"].as_f64().unwrap_or(0.) as f32); let (sn, cs) = ro.sin_cos();
        // 화면 쪽은 그림의 아래가 0이다
        let uvs: Vec<Vec2> = uv.chunks_exact(2).map(|c| { let (x, y) = (c[0] * sc[0], c[1] * sc[1]); Vec2::new(cs * x + sn * y + of[0], 1. - (-sn * x + cs * y + of[1])) }).collect();
        let cols: Vec<[u8; 4]> = us(&a["COLOR_0"]).and_then(|x| g.acc(x)).map(|(n, c)| { let bc: [f32; 4] = fl(&tm["pbrMetallicRoughness"]["baseColorFactor"]).unwrap_or([1.; 4]); c.chunks_exact(n.max(3)).map(|c| { let f = |i: usize| (srgb(c[i] * bc[i]) * 255.).round() as u8; [f(0), f(1), f(2), 255] }).collect() }).unwrap_or_default();
        let ix: Vec<usize> = match us(&q["indices"]) { Some(i) => g.raw(i)?.1.into_iter().map(|x| x as usize).collect(), None => (0..pos.len()).collect() }; if ix.iter().any(|i| *i >= pos.len()) { return None } let n = ix.len(); let flat = nr.len() != pos.len();
        let mut tri = |a: usize, b: usize, c: usize| { let t = [ix[a], ix[b], ix[c]]; if p.tri(t.map(|i| pos[i]), if flat { [Vec3::ZERO; 3] } else { t.map(|i| nr[i]) }, mt as u32) { if anyc { p.col.push(t.map(|i| cols.get(i).copied().unwrap_or([255; 4]))) } if anyt { p.uv.push(t.map(|i| uvs.get(i).copied().unwrap_or(Vec2::ZERO))) } } };
        match us(&q["mode"]).unwrap_or(4) { 4 => for i in 0..n / 3 { tri(i * 3, i * 3 + 1, i * 3 + 2) }, 5 => for i in 2..n { if i % 2 == 0 { tri(i - 2, i - 1, i) } else { tri(i - 1, i - 2, i) } }, 6 => for i in 2..n { tri(0, i - 1, i) },
            md => { let w: Vec<u32> = ix.iter().filter(|i| pos[**i].is_finite()).map(|i| p.w.add(pos[*i])).collect(); match md { 0 => p.points.extend(w), 1 => p.lines.extend(w.chunks_exact(2).map(|c| [c[0], c[1]])), _ => { p.lines.extend(w.windows(2).map(|c| [c[0], c[1]])); if md == 2 && w.len() > 2 { p.lines.push([w[w.len() - 1], w[0]]) } } } } } Some(()) })().is_none() { fails += 1 } }
    (p, fails)
}
