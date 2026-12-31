//! STEP(ISO 10303-21) 읽기: 부품 구조·이름·색·단위를 읽고 면을 삼각형으로 바꿔 공통 장면을 만든다. 길이는 모두 mm로 맞춘다.
use crate::{scene::*, step_geom::{Bs, Bsf, Cv, Fr, Sf}, step_mesh::{self, Patch}, u3d::par_map};
use glam::{DMat4, DVec3, Vec2, Vec3};
use std::{collections::{HashMap, HashSet}, f64::consts::PI};

pub fn is_step(d: &[u8]) -> bool { let h = &d[..d.len().min(2000)]; h.windows(12).any(|w| w == b"ISO-10303-21") }

// ---------- 글자 읽기 ----------
#[derive(Clone, Debug)] enum V<'a> { Ref(u64), Num(f64), Str(&'a [u8]), Enum(&'a [u8]), List(Vec<V<'a>>), Typed(Vec<V<'a>>), Nil }
impl<'a> V<'a> {
    fn id(&self) -> Option<u64> { if let V::Ref(i) = self { Some(*i) } else { None } }
    fn num(&self) -> Option<f64> { match self { V::Num(x) => Some(*x), V::Typed(v) => v.first()?.num(), _ => None } }
    fn list(&self) -> &[V<'a>] { match self { V::List(v) => v, _ => &[] } }
    fn ids(&self) -> Vec<u64> { self.list().iter().filter_map(|v| v.id()).collect() }
    fn nums(&self) -> Vec<f64> { self.list().iter().filter_map(|v| v.num()).collect() }
    /// 논리값. 적혀 있지 않으면 참
    fn yes(&self) -> bool { !matches!(self, V::Enum(b"F")) }
    fn text(&self) -> String { if let V::Str(s) = self { decode(s) } else { String::new() } }
}
fn hexs(s: &[u8]) -> Option<u32> { u32::from_str_radix(std::str::from_utf8(s).ok()?, 16).ok() }
fn decode(s: &[u8]) -> String {
    let mut raw: Vec<u8> = vec![]; let mut o = String::new(); let mut i = 0;
    fn flush(r: &mut Vec<u8>, o: &mut String) { if r.is_empty() { return } match std::str::from_utf8(r) { Ok(t) => o.push_str(t), Err(_) => o.push_str(&encoding_rs::EUC_KR.decode_without_bom_handling(r).0) } r.clear() }
    while i < s.len() {
        let r = &s[i..];
        if r.starts_with(b"''") { raw.push(b'\''); i += 2 }
        else if r.starts_with(b"\\X2\\") || r.starts_with(b"\\X4\\") { flush(&mut raw, &mut o); let w = if r[2] == b'2' { 4 } else { 8 }; i += 4; let mut u: Vec<u16> = vec![]; while i + w <= s.len() && s[i] != b'\\' { match hexs(&s[i..i + w]) { Some(c) if w == 4 => u.push(c as u16), Some(c) => { let mut b = [0; 2]; u.extend_from_slice(char::from_u32(c).unwrap_or('?').encode_utf16(&mut b)) } None => {} } i += w } o.push_str(&String::from_utf16_lossy(&u)); while i < s.len() && s[i] != b'\\' { i += 1 } if s[i..].starts_with(b"\\X0\\") { i += 4 } }
        else if r.starts_with(b"\\X\\") && r.len() >= 5 { match hexs(&r[3..5]) { Some(c) if c >= 0x80 => raw.push(c as u8), Some(c) if c >= 32 => raw.push(c as u8), _ => {} } i += 5 }
        else if r.starts_with(b"\\S\\") && r.len() >= 4 { raw.push(r[3] | 0x80); i += 4 }
        else if r.len() > 3 && r[0] == b'\\' && r[1] == b'P' && r[3] == b'\\' { i += 4 }
        else if r.starts_with(b"\\\\") { raw.push(b'\\'); i += 2 }
        else { if s[i] >= 32 { raw.push(s[i]) } i += 1 }
    }
    flush(&mut raw, &mut o); o.trim().to_string()
}
struct Rd<'a> { d: &'a [u8], i: usize }
impl<'a> Rd<'a> {
    fn ws(&mut self) { while let Some(&c) = self.d.get(self.i) { if c <= b' ' { self.i += 1 } else if self.d[self.i..].starts_with(b"/*") { self.i += 2; while self.i < self.d.len() && !self.d[self.i..].starts_with(b"*/") { self.i += 1 } self.i += 2 } else { break } } }
    fn word(&mut self) -> &'a [u8] { let a = self.i; while self.d.get(self.i).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'!') { self.i += 1 } &self.d[a..self.i] }
    fn int(&mut self) -> u64 { let mut n = 0u64; while let Some(c) = self.d.get(self.i).filter(|c| c.is_ascii_digit()) { n = n.wrapping_mul(10).wrapping_add((c - b'0') as u64); self.i += 1 } n }
    fn val(&mut self, dep: u32) -> Option<V<'a>> {
        self.ws(); let c = *self.d.get(self.i)?;
        Some(match c {
            b'#' => { self.i += 1; V::Ref(self.int()) } b'$' | b'*' => { self.i += 1; V::Nil } b'(' => V::List(self.list(dep + 1)?),
            b'\'' => { let a = self.i + 1; self.i = a; loop { match self.d.get(self.i) { None => return None, Some(b'\'') => if self.d.get(self.i + 1) == Some(&b'\'') { self.i += 2 } else { break }, _ => self.i += 1 } } self.i += 1; V::Str(&self.d[a..self.i - 1]) }
            b'"' => { self.i += 1; while *self.d.get(self.i)? != b'"' { self.i += 1 } self.i += 1; V::Nil }
            b'.' if self.d.get(self.i + 1).is_some_and(|c| c.is_ascii_alphabetic()) => { self.i += 1; let w = self.word(); if self.d.get(self.i) == Some(&b'.') { self.i += 1 } V::Enum(w) }
            b'0'..=b'9' | b'+' | b'-' | b'.' => { let a = self.i; while self.d.get(self.i).is_some_and(|c| matches!(c, b'0'..=b'9' | b'+' | b'-' | b'.' | b'E' | b'e')) { self.i += 1 } V::Num(std::str::from_utf8(&self.d[a..self.i]).ok()?.parse().ok()?) }
            c if c.is_ascii_alphabetic() => { self.word(); self.ws(); if self.d.get(self.i) == Some(&b'(') { V::Typed(self.list(dep + 1)?) } else { V::Nil } }
            _ => return None })
    }
    fn list(&mut self, dep: u32) -> Option<Vec<V<'a>>> { if dep > 40 { return None } self.i += 1; let mut v = vec![]; loop { self.ws(); match self.d.get(self.i)? { b')' => { self.i += 1; return Some(v) } b',' => self.i += 1, _ => v.push(self.val(dep)?) } } }
}

struct Ent { id: u64, at: u32, len: u32, ty: u16 }
/// 파일 안의 항목 찾아보기
struct Db<'a> { d: &'a [u8], ents: Vec<Ent>, tab: Vec<u32>, types: Vec<&'a [u8]>, by: Vec<Vec<u32>> }
type Args<'a> = Vec<V<'a>>;
impl<'a> Db<'a> {
    fn new(d: &'a [u8]) -> Result<Db<'a>, String> {
        let mut db = Db { d, ents: Vec::with_capacity(d.len() / 60), tab: vec![], types: vec![b"("], by: vec![vec![]] }; let mut key: HashMap<&[u8], u16> = HashMap::new(); if d.len() > u32::MAX as usize { return Err("STEP 파일이 너무 큽니다.".into()) }
        let mut r = Rd { d, i: d.windows(5).position(|w| w == b"DATA;" || w == b"DATA(" || w == b"DATA ").ok_or("STEP 파일에 자료 부분이 없습니다.")? + 4 };
        while r.i < d.len() {
            r.ws(); let Some(&c) = d.get(r.i) else { break };
            if c == b'#' { r.i += 1; let id = r.int(); r.ws(); if d.get(r.i) == Some(&b'=') { r.i += 1; r.ws(); let at = r.i; let w = if d.get(r.i) == Some(&b'(') { &b"("[..] } else { r.word() }; let ty = if w == b"(" { 0 } else { *key.entry(w).or_insert_with(|| { db.types.push(w); db.by.push(vec![]); (db.types.len() - 1).min(65535) as u16 }) };
                while let Some(&c) = d.get(r.i) { match c { b';' => break, b'\'' => { r.i += 1; while d.get(r.i).is_some_and(|c| *c != b'\'') { r.i += 1 } } _ => {} } r.i += 1 } let len = r.i.min(d.len()) - at; db.by[ty as usize].push(db.ents.len() as u32); db.ents.push(Ent { id, at: at as u32, len: len as u32, ty }); } }
            else if d[r.i..].starts_with(b"END-ISO") { break }
            while let Some(&c) = d.get(r.i) { r.i += 1; if c == b';' { break } }
        }
        if db.ents.is_empty() { return Err("STEP 파일에 읽을 자료가 없습니다.".into()) }
        if db.ents.windows(2).any(|w| w[1].id <= w[0].id) { let mut o: Vec<u32> = (0..db.ents.len() as u32).collect(); o.sort_by_key(|i| db.ents[*i as usize].id); let mut to = vec![0; o.len()]; for (n, i) in o.iter().enumerate() { to[*i as usize] = n as u32 } for b in &mut db.by { for x in b.iter_mut() { *x = to[*x as usize] } b.sort_unstable() } db.ents.sort_by_key(|e| e.id) }
        let m = db.ents[db.ents.len() - 1].id; if m < db.ents.len() as u64 * 12 + 1000 { db.tab = vec![u32::MAX; m as usize + 1]; for (i, e) in db.ents.iter().enumerate() { db.tab[e.id as usize] = i as u32 } } Ok(db)
    }
    fn find(&self, id: u64) -> Option<&Ent> { if self.tab.is_empty() { self.ents.binary_search_by_key(&id, |e| e.id).ok().map(|i| &self.ents[i]) } else { self.tab.get(id as usize).filter(|i| **i != u32::MAX).map(|i| &self.ents[*i as usize]) } }
    fn ty(&self, id: u64) -> &'a [u8] { self.find(id).map(|e| self.types[e.ty as usize]).unwrap_or(b"") }
    fn raw(&self, e: &Ent) -> &'a [u8] { &self.d[e.at as usize..(e.at + e.len) as usize] }
    /// 이름과 값. 여러 이름이 겹친 항목이면 이름마다 하나씩 나온다
    fn parts(&self, id: u64) -> Vec<(&'a [u8], Args<'a>)> {
        let Some(e) = self.find(id) else { return vec![] }; let mut r = Rd { d: self.raw(e), i: 0 }; let mut o = vec![]; if e.ty == 0 { r.i = 1 }
        loop { r.ws(); let w = r.word(); r.ws(); if w.is_empty() || r.d.get(r.i) != Some(&b'(') { break } let Some(a) = r.list(0) else { break }; o.push((w, a)); if e.ty != 0 { break } } o
    }
    fn args(&self, id: u64) -> Args<'a> { let mut p = self.parts(id); if p.is_empty() { vec![] } else { p.swap_remove(0).1 } }
    fn all(&self, t: &str) -> Vec<u64> { self.types.iter().zip(&self.by).filter(|x| *x.0 == t.as_bytes()).flat_map(|x| x.1.iter().map(|i| self.ents[*i as usize].id)).collect() }
}
fn part<'b, 'a>(p: &'b [(&'a [u8], Args<'a>)], n: &str) -> Option<&'b Args<'a>> { p.iter().find(|x| x.0 == n.as_bytes()).map(|x| &x.1) }
const NIL: V<'static> = V::Nil;
fn at<'b, 'a>(a: &'b [V<'a>], i: usize) -> &'b V<'a> { a.get(i).unwrap_or(&NIL) }

// ---------- 형상 읽기 ----------
#[derive(Clone, Copy, PartialEq, Debug)] struct Unit { k: f64, a: f64 }
struct Geo<'b, 'a> { db: &'b Db<'a>, u: Unit }
fn knots(m: &V, k: &V) -> Vec<f64> { m.nums().iter().zip(k.nums()).flat_map(|(m, k)| std::iter::repeat_n(k, m.clamp(0., 64.) as usize)).collect() }
fn plain_knots(kind: &[u8], p: usize, n: usize) -> Vec<f64> { if kind.starts_with(b"UNIFORM") { return (0..n + p + 1).map(|i| i as f64 - p as f64).collect() } let st = if kind.starts_with(b"BEZIER") { p.max(1) } else { 1 }; (0..n + p + 1).map(|i| if i <= p { 0 } else if i >= n { (n - p).div_ceil(st) } else { (i - p).div_ceil(st) } as f64).collect() }
impl<'b, 'a> Geo<'b, 'a> {
    fn tri(&self, id: u64) -> Option<DVec3> { let a = self.db.args(id); let v = a.get(1)?.nums(); Some(DVec3::new(*v.first()?, v.get(1).copied().unwrap_or(0.), v.get(2).copied().unwrap_or(0.))).filter(|p| p.is_finite()) }
    fn pt(&self, id: u64) -> Option<DVec3> { if self.db.ty(id) != b"CARTESIAN_POINT" { return None } self.tri(id).map(|p| p * self.u.k) }
    fn dir(&self, v: &V) -> Option<DVec3> { v.id().filter(|i| self.db.ty(*i) == b"DIRECTION").and_then(|i| self.tri(i)).filter(|d| d.length_squared() > 0.).map(|d| d.normalize()) }
    fn frame(&self, id: u64) -> Option<Fr> { let a = self.db.args(id); Some(Fr::new(self.pt(at(&a, 1).id()?)?, self.dir(at(&a, 2)), self.dir(at(&a, 3)))) }
    /// 놓는 위치. 배율이 들어 있는 형식도 읽는다
    fn place(&self, id: u64) -> Option<DMat4> {
        let p = self.db.parts(id); if p.iter().any(|x| x.0.starts_with(b"CARTESIAN_TRANSFORMATION")) { let a: Vec<&V> = p.iter().flat_map(|x| x.1.iter()).collect(); let o = a.iter().position(|v| v.id().is_some_and(|i| self.db.ty(i) == b"CARTESIAN_POINT"))?; let g = |i: usize| a.get(i).and_then(|v| self.dir(v)); let s = a.iter().skip(o).find_map(|v| v.num()).unwrap_or(1.); let x = o.checked_sub(2).and_then(g); let y = o.checked_sub(1).and_then(g); let z = g(o + 2).or_else(|| Some(x?.cross(y?))); let mut f = Fr::new(self.pt(a[o].id()?)?, z, x); if let Some(y) = y { if y.dot(f.y) < 0. { f.y = -f.y } } return Some(f.mat() * DMat4::from_scale(DVec3::splat(s))) }
        self.frame(id).map(|f| f.mat())
    }
    fn vertex(&self, id: u64) -> Option<DVec3> { if self.db.ty(id) == b"CARTESIAN_POINT" { return self.pt(id) } self.pt(self.db.args(id).get(1)?.id()?) }
    fn curve(&self, id: u64, dep: u32) -> Option<Cv> {
        if dep > 12 { return None } let p = self.db.parts(id); let (n, a) = p.first()?; let k = self.u.k; let len = |i: usize| at(a, i).num().map(|x| x * k).filter(|x| x.is_finite() && *x > 0.); let fr = || self.frame(at(a, 1).id()?);
        Some(match *n {
            b"LINE" => { let v = self.db.args(at(a, 2).id()?); Cv::Line(self.pt(at(a, 1).id()?)?, self.dir(at(&v, 1))? * (at(&v, 2).num().filter(|m| *m != 0.).unwrap_or(1.) * k)) }
            b"CIRCLE" => Cv::Circ(fr()?, len(2)?), b"ELLIPSE" => Cv::Ell(fr()?, len(2)?, len(3)?), b"HYPERBOLA" => Cv::Hyp(fr()?, len(2)?, len(3)?), b"PARABOLA" => Cv::Par(fr()?, len(2)?),
            b"POLYLINE" => { let v: Vec<DVec3> = at(a, 1).ids().iter().filter_map(|i| self.pt(*i)).collect(); if v.len() < 2 { return None } Cv::Poly(v) }
            b"SURFACE_CURVE" | b"SEAM_CURVE" | b"INTERSECTION_CURVE" => self.curve(at(a, 1).id()?, dep + 1)?,
            b"TRIMMED_CURVE" => { let c = self.curve(at(a, 1).id()?, dep + 1)?; let conic = matches!(c, Cv::Circ(..) | Cv::Ell(..)); let g = |v: &V| -> Option<f64> { let l = v.list(); let par = l.iter().find_map(|x| x.num()).map(|t| if conic { t * self.u.a } else { t }); let pt = l.iter().find_map(|x| x.id()).and_then(|i| self.pt(i)).map(|p| c.inv(p)); if matches!(at(a, 5), V::Enum(b"PARAMETER")) { par.or(pt) } else { pt.or(par) } }; let (s, mut e) = (g(at(a, 2))?, g(at(a, 3))?); let ok = at(a, 4).yes(); if let Some(w) = c.per() { if ok { while e <= s + 1e-12 * w { e += w } } else { while e >= s - 1e-12 * w { e -= w } } } if !s.is_finite() || !e.is_finite() || s == e { return None } Cv::Trim(Box::new(c), s, e) }
            b"COMPOSITE_CURVE" | b"COMPOSITE_CURVE_ON_SURFACE" | b"BOUNDARY_CURVE" | b"OUTER_BOUNDARY_CURVE" => { let mut v = vec![]; for s in at(a, 1).ids() { let s = self.db.args(s); let c = self.curve(at(&s, 2).id()?, dep + 1)?; let r = c.range()?; v.push(if at(&s, 1).yes() { c } else { Cv::Trim(Box::new(c), r.1, r.0) }) } if v.is_empty() { return None } Cv::Comp(v) }
            _ => {
                let (deg, cps, kn, w) = if p.len() > 1 { let b = part(&p, "B_SPLINE_CURVE")?; let k = part(&p, "B_SPLINE_CURVE_WITH_KNOTS").map(|k| knots(at(k, 0), at(k, 1))); (at(b, 0).num()?, at(b, 1).ids(), k, part(&p, "RATIONAL_B_SPLINE_CURVE").map(|r| at(r, 0).nums())) } else if n.ends_with(b"_CURVE") || *n == b"B_SPLINE_CURVE_WITH_KNOTS" { (at(a, 1).num()?, at(a, 2).ids(), (a.len() > 7).then(|| knots(at(a, 6), at(a, 7))), None) } else { return None };
                let deg = deg as usize; let m = cps.len(); if deg == 0 || m <= deg { return None } let kn = kn.unwrap_or_else(|| { let k = p.iter().map(|x| x.0).find(|x| x.starts_with(b"BEZIER") || x.starts_with(b"UNIFORM") || x.starts_with(b"QUASI")).unwrap_or(b"QUASI"); plain_knots(k, deg, m) });
                let cp: Option<Vec<[f64; 4]>> = cps.iter().enumerate().map(|(i, c)| { let w = match &w { Some(w) => *w.get(i)?, None => 1. }; self.pt(*c).map(|q| [q.x * w, q.y * w, q.z * w, w]) }).collect(); Cv::Bs(Bs::new(deg, cp?, kn)?) }
        })
    }
    fn surface(&self, id: u64, dep: u32) -> Option<Sf> {
        if dep > 12 { return None } let p = self.db.parts(id); let (n, a) = p.first()?; let k = self.u.k; let len = |i: usize| at(a, i).num().map(|x| x * k).filter(|x| x.is_finite()); let pos = |i: usize| len(i).filter(|x| *x > 0.); let fr = || self.frame(at(a, 1).id()?);
        Some(match *n {
            b"PLANE" => Sf::Plane(fr()?), b"CYLINDRICAL_SURFACE" => Sf::Cyl(fr()?, pos(2)?), b"SPHERICAL_SURFACE" => Sf::Sph(fr()?, pos(2)?), b"TOROIDAL_SURFACE" | b"DEGENERATE_TOROIDAL_SURFACE" => Sf::Tor(fr()?, len(2)?.abs(), pos(3)?),
            b"CONICAL_SURFACE" => { let h = at(a, 3).num()? * self.u.a; if h.abs() < 1e-9 { Sf::Cyl(fr()?, pos(2)?) } else if h.abs() < PI / 2. - 1e-9 { Sf::Cone(fr()?, len(2)?.max(0.), h) } else { return None } }
            b"SURFACE_OF_LINEAR_EXTRUSION" => { let v = self.db.args(at(a, 2).id()?); Sf::Ext(Box::new(self.curve(at(a, 1).id()?, dep + 1)?), self.dir(at(&v, 1))? * (at(&v, 2).num().filter(|m| *m != 0.).unwrap_or(1.) * k)) }
            b"SURFACE_OF_REVOLUTION" => { let x = self.db.args(at(a, 2).id()?); Sf::Rev(self.pt(at(&x, 1).id()?)?, self.dir(at(&x, 2)).unwrap_or(DVec3::Z), Box::new(self.curve(at(a, 1).id()?, dep + 1)?)) }
            b"OFFSET_SURFACE" => { let s = self.surface(at(a, 1).id()?, dep + 1)?; let d = len(2)?; if d == 0. { s } else { Sf::Off(Box::new(s), d) } }
            b"RECTANGULAR_TRIMMED_SURFACE" | b"CURVE_BOUNDED_SURFACE" => self.surface(at(a, 1).id()?, dep + 1)?,
            _ => {
                let (b, kn, w) = if p.len() > 1 { let b = part(&p, "B_SPLINE_SURFACE")?; (&b[..], part(&p, "B_SPLINE_SURFACE_WITH_KNOTS").map(|k| (knots(at(k, 0), at(k, 2)), knots(at(k, 1), at(k, 3)))), part(&p, "RATIONAL_B_SPLINE_SURFACE")) } else if n.ends_with(b"_SURFACE") || *n == b"B_SPLINE_SURFACE_WITH_KNOTS" { (a.get(1..)?, (a.len() > 11).then(|| (knots(at(a, 8), at(a, 10)), knots(at(a, 9), at(a, 11)))), None) } else { return None };
                let (du, dv) = (at(b, 0).num()? as usize, at(b, 1).num()? as usize); let rows = at(b, 2).list(); let nu = rows.len(); let nv = rows.first()?.list().len(); if du == 0 || dv == 0 || nu <= du || nv <= dv { return None }
                let (ku, kv) = kn.unwrap_or_else(|| { let k = p.iter().map(|x| x.0).find(|x| x.starts_with(b"BEZIER") || x.starts_with(b"UNIFORM") || x.starts_with(b"QUASI")).unwrap_or(b"QUASI"); (plain_knots(k, du, nu), plain_knots(k, dv, nv)) });
                let mut cp = Vec::with_capacity(nu * nv); for (i, r) in rows.iter().enumerate() { if r.list().len() != nv { return None } for (j, c) in r.list().iter().enumerate() { let q = self.pt(c.id()?)?; let w = match w { Some(w) => at(w, 0).list().get(i)?.list().get(j)?.num()?, None => 1. }; cp.push([q.x * w, q.y * w, q.z * w, w]) } }
                Sf::Bs(Box::new(Bsf::new(du, dv, nu, nv, cp, ku, kv)?)) }
        })
    }
    /// 모서리를 점으로 뽑는다. 곡선을 읽지 못하면 두 끝을 곧게 잇고 거짓을 돌려준다
    fn edge(&self, id: u64, step: f64) -> Option<(Vec<DVec3>, bool)> { let a = self.db.args(id); let (s, e) = (self.vertex(at(&a, 1).id()?)?, self.vertex(at(&a, 2).id()?)?); Some(match at(&a, 3).id().and_then(|c| self.curve(c, 0)) { Some(c) => { let v = c.edge(s, e, at(&a, 4).yes(), step); if v.iter().all(|p| p.is_finite()) { (v, true) } else { (vec![s, e], false) } } None => (vec![s, e], false) }) }
    /// 떨어져 있는 곡선 하나를 점으로 뽑는다
    fn wire(&self, id: u64, step: f64) -> Option<Vec<DVec3>> { let c = self.curve(id, 0)?; let (a, b) = match c { Cv::Line(..) => (0., 1.), _ => c.range()? }; let v: Vec<DVec3> = c.cut(a, b, step).into_iter().map(|t| c.ev(t).0).collect(); v.iter().all(|p| p.is_finite()).then_some(v) }
}

// ---------- 면 묶음 ----------
enum Loop { Edges(Vec<(u64, bool)>), Poly(Vec<u64>) }
struct FaceIn { surf: Option<u64>, sense: bool, loops: Vec<(Loop, bool)>, flat: bool }
fn face_in(db: &Db, id: u64, dep: u32) -> Option<FaceIn> {
    let a = db.args(id); let t = db.ty(id); if t == b"ORIENTED_FACE" { if dep > 5 { return None } let mut f = face_in(db, a.iter().rev().find_map(|v| v.id())?, dep + 1)?; if !a.last()?.yes() { f.sense = !f.sense; for l in &mut f.loops { l.1 = !l.1 } } return Some(f) } if !(t.ends_with(b"FACE") || t == b"FACE_SURFACE") { return None }
    let mut loops = vec![]; for b in at(&a, 1).ids() { let b = db.args(b); let l = at(&b, 1).id()?; let o = at(&b, 2).yes(); let la = db.args(l); match db.ty(l) { b"POLY_LOOP" => loops.push((Loop::Poly(at(&la, 1).ids()), o)), b"VERTEX_LOOP" => {}
        _ => { let mut v = vec![]; for e in at(&la, 1).ids() { let (mut e, mut s) = (e, true); for _ in 0..4 { if db.ty(e) != b"ORIENTED_EDGE" { break } let x = db.args(e); if !at(&x, 4).yes() { s = !s } e = at(&x, 3).id()? } v.push((e, s)) } loops.push((Loop::Edges(v), o)) } } }
    Some(FaceIn { surf: at(&a, 2).id(), sense: at(&a, 3).yes(), loops, flat: t == b"FACE" })
}
#[derive(Clone, Copy)] struct FaceRef { id: u64, flip: bool, shell: u64, item: u64 }
/// 그릴 몸체 하나
#[derive(Default)] struct Body { faces: Vec<FaceRef>, wires: Vec<u64>, wire_edges: Vec<u64>, pts: Vec<u64>, tess: Vec<u64>, odd: usize }
fn body(db: &Db, id: u64, flip: bool, shell: u64, b: &mut Body, dep: u32) {
    if dep > 12 { return } let t = db.ty(id); let a = db.args(id); let mut go = |i: u64, f: bool, s: u64, b: &mut Body| body(db, i, f, s, b, dep + 1);
    match t {
        b"MANIFOLD_SOLID_BREP" | b"FACETED_BREP" | b"BREP_WITH_VOIDS" => { if let Some(s) = at(&a, 1).id() { go(s, flip, shell, b) } for v in at(&a, 2).ids() { go(v, flip, shell, b) } }
        b"SHELL_BASED_SURFACE_MODEL" | b"FACE_BASED_SURFACE_MODEL" | b"SHELL_BASED_WIREFRAME_MODEL" | b"EDGE_BASED_WIREFRAME_MODEL" | b"GEOMETRIC_CURVE_SET" | b"GEOMETRIC_SET" => for s in at(&a, 1).ids() { go(s, flip, shell, b) },
        b"CLOSED_SHELL" | b"OPEN_SHELL" | b"CONNECTED_FACE_SET" => b.faces.extend(at(&a, 1).ids().into_iter().map(|i| FaceRef { id: i, flip, shell: id, item: 0 })),
        b"ORIENTED_CLOSED_SHELL" | b"ORIENTED_OPEN_SHELL" => if let Some(s) = a.iter().skip(1).find_map(|v| v.id()) { go(s, flip != !a.last().is_some_and(|v| v.yes()), shell, b) },
        b"CONNECTED_EDGE_SET" | b"WIRE_SHELL" => { let mut st = at(&a, 1).ids(); while let Some(e) = st.pop() { match db.ty(e) { b"EDGE_CURVE" => b.wire_edges.push(e), b"ORIENTED_EDGE" => st.extend(at(&db.args(e), 3).id()), b"EDGE_LOOP" => st.extend(at(&db.args(e), 1).ids()), _ => {} } } }
        b"EDGE_CURVE" => b.wire_edges.push(id), b"ADVANCED_FACE" | b"FACE_SURFACE" | b"ORIENTED_FACE" => b.faces.push(FaceRef { id, flip, shell, item: 0 }), b"CARTESIAN_POINT" => b.pts.push(id), b"VERTEX_POINT" | b"VERTEX_SHELL" => {}
        b"TESSELLATED_SOLID" | b"TESSELLATED_CLOSED_SHELL" | b"TESSELLATED_OPEN_SHELL" | b"TESSELLATED_SHELL" => b.tess.extend(at(&a, 1).ids()), b"TRIANGULATED_FACE" | b"COMPLEX_TRIANGULATED_FACE" | b"TRIANGULATED_SURFACE_SET" | b"COMPLEX_TRIANGULATED_SURFACE_SET" => b.tess.push(id),
        b"(" => { let p = db.parts(id); if let Some(x) = part(&p, "MANIFOLD_SOLID_BREP") { if let Some(s) = x.iter().find_map(|v| v.id()) { go(s, flip, shell, b) } if let Some(v) = part(&p, "BREP_WITH_VOIDS") { for v in v.iter().flat_map(|v| v.ids()) { go(v, flip, shell, b) } } } else if part(&p, "B_SPLINE_CURVE").is_some() { b.wires.push(id) } else { b.odd += 1 } }
        t if t.ends_with(b"CURVE") || t.ends_with(b"CURVE_WITH_KNOTS") || matches!(t, b"LINE" | b"CIRCLE" | b"ELLIPSE" | b"POLYLINE" | b"HYPERBOLA" | b"PARABOLA") => b.wires.push(id),
        b"AXIS2_PLACEMENT_3D" | b"AXIS1_PLACEMENT" | b"AXIS2_PLACEMENT_2D" | b"DIRECTION" | b"" => {} _ => b.odd += 1 }
}
/// 그릴 수 있는 항목인가
fn shape(t: &[u8]) -> bool { matches!(t, b"MANIFOLD_SOLID_BREP" | b"FACETED_BREP" | b"BREP_WITH_VOIDS" | b"SHELL_BASED_SURFACE_MODEL" | b"FACE_BASED_SURFACE_MODEL" | b"SHELL_BASED_WIREFRAME_MODEL" | b"EDGE_BASED_WIREFRAME_MODEL" | b"GEOMETRIC_CURVE_SET" | b"GEOMETRIC_SET" | b"CLOSED_SHELL" | b"OPEN_SHELL" | b"ADVANCED_FACE" | b"FACE_SURFACE" | b"TESSELLATED_SOLID" | b"TESSELLATED_CLOSED_SHELL" | b"TESSELLATED_OPEN_SHELL" | b"TESSELLATED_SHELL" | b"TRIMMED_CURVE" | b"COMPOSITE_CURVE" | b"POLYLINE" | b"B_SPLINE_CURVE_WITH_KNOTS" | b"CSG_SOLID" | b"EXTRUDED_AREA_SOLID" | b"REVOLVED_AREA_SOLID" | b"BLOCK" | b"RIGHT_CIRCULAR_CYLINDER" | b"SPHERE" | b"BOOLEAN_RESULT") }
fn liney(t: &[u8]) -> bool { matches!(t, b"GEOMETRIC_CURVE_SET" | b"GEOMETRIC_SET" | b"SHELL_BASED_WIREFRAME_MODEL" | b"EDGE_BASED_WIREFRAME_MODEL" | b"TRIMMED_CURVE" | b"COMPOSITE_CURVE" | b"POLYLINE" | b"B_SPLINE_CURVE_WITH_KNOTS") }

// ---------- 색 ----------
#[derive(Clone, Copy, PartialEq, Debug, Default)] struct Look { surf: Option<[f32; 3]>, line: Option<[f32; 3]>, alpha: Option<f32> }
fn look(db: &Db, id: u64, line: bool, o: &mut Look, dep: u32) {
    if dep > 10 { return } let t = db.ty(id); let mut line = line; let set = |o: &mut Look, c: [f32; 3]| { let s = if line { &mut o.line } else { &mut o.surf }; if s.is_none() { *s = Some(c) } };
    let rgb = |a: &[f64]| (a.len() >= 3).then(|| [a[0], a[1], a[2]].map(|x| (if a.iter().any(|x| *x > 1.) { x / 255. } else { x }).clamp(0., 1.) as f32));
    match t { b"COLOUR_RGB" => { let v: Vec<f64> = db.args(id).iter().filter_map(|v| v.num()).collect(); if let Some(c) = rgb(&v) { set(o, c) } return }
        b"DRAUGHTING_PRE_DEFINED_COLOUR" | b"PRE_DEFINED_COLOUR" => { let c = match at(&db.args(id), 0).text().to_lowercase().as_str() { "red" => [1., 0., 0.], "green" => [0., 1., 0.], "blue" => [0., 0., 1.], "yellow" => [1., 1., 0.], "magenta" => [1., 0., 1.], "cyan" => [0., 1., 1.], "black" => [0.; 3], "white" => [1.; 3], _ => return }; set(o, c); return }
        b"SURFACE_STYLE_TRANSPARENT" => { if let Some(x) = at(&db.args(id), 0).num() { o.alpha = Some((1. - x).clamp(0., 1.) as f32) } return }
        b"CURVE_STYLE" | b"POINT_STYLE" | b"SURFACE_STYLE_BOUNDARY" | b"SURFACE_STYLE_PARAMETER_LINE" | b"SURFACE_STYLE_SILHOUETTE" | b"SURFACE_STYLE_SEGMENTATION_CURVE" | b"SURFACE_STYLE_CONTROL_GRID" => line = true, b"DRAUGHTING_PRE_DEFINED_CURVE_FONT" | b"TEXT_STYLE" => return, _ => {} }
    let p = db.parts(id); for v in p.iter().flat_map(|x| &x.1) { match v { V::Ref(i) => look(db, *i, line, o, dep + 1), V::List(l) => for i in l.iter().filter_map(|v| v.id()) { look(db, i, line, o, dep + 1) }, _ => {} } }
}
#[derive(Default)] struct Looks { of: HashMap<u64, Look>, ctx: HashMap<(u64, u64), Look>, hidden: HashSet<u64> }
fn looks(db: &Db) -> Looks {
    let mut r = Looks::default(); let mut memo: HashMap<Vec<u64>, Look> = HashMap::new(); let mut item: HashMap<u64, u64> = HashMap::new();
    for t in ["STYLED_ITEM", "OVER_RIDING_STYLED_ITEM", "CONTEXT_DEPENDENT_OVER_RIDING_STYLED_ITEM"] { for id in db.all(t) { let a = db.args(id); let Some(i) = at(&a, 2).id() else { continue }; item.insert(id, i); let s = at(&a, 1).ids(); let l = *memo.entry(s.clone()).or_insert_with(|| { let mut l = Look::default(); for x in &s { look(db, *x, false, &mut l, 0) } l }); if l == Look::default() { continue }
        let mut cx: Vec<u64> = s.iter().filter(|x| db.ty(**x) == b"PRESENTATION_STYLE_BY_CONTEXT").filter_map(|x| at(&db.args(*x), 1).id()).collect(); if t.starts_with("CONTEXT") { cx.extend(at(&a, 4).ids()) } if cx.is_empty() { let e = r.of.entry(i).or_default(); let old = *e; *e = Look { surf: l.surf.or(old.surf), line: l.line.or(old.line), alpha: l.alpha.or(if l.surf.is_some() { None } else { old.alpha }) } } else { for c in cx { r.ctx.insert((c, i), l); } } } }
    for id in db.all("INVISIBILITY") { for i in at(&db.args(id), 0).ids() { match db.ty(i) { b"PRESENTATION_LAYER_ASSIGNMENT" => r.hidden.extend(db.args(i).iter().flat_map(|v| v.ids()).map(|i| item.get(&i).copied().unwrap_or(i))), _ => { r.hidden.insert(item.get(&i).copied().unwrap_or(i)); } } } } r
}

// ---------- 부품 구조 ----------
struct Inst { child: u64, nauo: u64, rel: Option<u64>, m: DMat4 }
struct Tree<'b, 'a> { db: &'b Db<'a>, lk: Looks, reps: HashMap<u64, Vec<u64>>, kids: HashMap<u64, Vec<Inst>>, unit: std::cell::RefCell<HashMap<u64, Unit>>, sc: Scene, put: Vec<(usize, u64, Unit, Look)>, seen: HashSet<u64>, rels: HashMap<u64, Vec<(u64, u64, DMat4)>>, base: Unit, /// 하나로 묶은 낱면들
    join: HashMap<u64, Vec<u64>> }
fn rep_args<'a>(db: &Db<'a>, id: u64) -> Option<(Vec<u64>, Option<u64>, String)> { let p = db.parts(id); let a = if p.len() > 1 { part(&p, "REPRESENTATION")? } else { &p.first()?.1 }; Some((at(a, 1).ids(), at(a, 2).id(), at(a, 0).text())) }
fn is_rep(t: &[u8]) -> bool { t.ends_with(b"REPRESENTATION") || t == b"(" }
fn unit(db: &Db, ctx: u64) -> Option<Unit> {
    let p = db.parts(ctx); let us = p.iter().find(|x| x.0 == b"GLOBAL_UNIT_ASSIGNED_CONTEXT").and_then(|x| x.1.iter().find(|v| !v.ids().is_empty())).map(|v| v.ids())?; let mut u = Unit { k: 0., a: 1. };
    fn size(db: &Db, id: u64, dep: u32) -> Option<f64> { let p = db.parts(id); if let Some((_, a)) = p.iter().find(|x| x.0 == b"SI_UNIT") { let e: Vec<&[u8]> = a.iter().filter_map(|v| if let V::Enum(e) = v { Some(*e) } else { None }).collect(); let base = *e.last()?; return Some(if e.len() > 1 { match e[0] { b"KILO" => 1e3, b"HECTO" => 1e2, b"DECA" => 10., b"DECI" => 0.1, b"CENTI" => 0.01, b"MILLI" => 1e-3, b"MICRO" => 1e-6, b"NANO" => 1e-9, b"MEGA" => 1e6, _ => 1. } } else { 1. } * if base == b"METRE" { 1000. } else { 1. }) }
        if dep > 5 { return None } let (_, a) = p.iter().find(|x| x.0.starts_with(b"CONVERSION_BASED_UNIT"))?; let m = db.parts(a.iter().find_map(|v| v.id())?); let v = m.iter().flat_map(|x| &x.1); let mut n = None; let mut r = None; for x in v { n = n.or(x.num()); r = r.or(x.id()) } Some(n? * size(db, r?, dep + 1)?) }
    for i in us { let p = db.parts(i); if part(&p, "LENGTH_UNIT").is_some() { if let Some(x) = size(db, i, 0) { u.k = x } } else if part(&p, "PLANE_ANGLE_UNIT").is_some() { if let Some(x) = size(db, i, 0) { u.a = x } } } (u.k > 0. && u.k.is_finite() && u.a > 0. && u.a.is_finite()).then_some(u)
}
impl<'b, 'a> Tree<'b, 'a> {
    fn unit_of(&self, rep: u64) -> Unit { let Some(c) = rep_args(self.db, rep).and_then(|r| r.1) else { return self.base }; *self.unit.borrow_mut().entry(c).or_insert_with(|| unit(self.db, c).unwrap_or(self.base)) }
    /// 옮기는 값: a쪽 좌표를 b쪽 좌표로 바꾼다
    fn shift(&self, op: u64, ra: u64, rb: u64) -> DMat4 { let p = self.db.parts(op); let (ga, gb) = (Geo { db: self.db, u: self.unit_of(ra) }, Geo { db: self.db, u: self.unit_of(rb) }); if let Some(a) = part(&p, "ITEM_DEFINED_TRANSFORMATION") { let (Some(mut x), Some(mut y)) = (at(a, 2).id(), at(a, 3).id()) else { return DMat4::IDENTITY }; let has = |r: u64, i: u64| rep_args(self.db, r).is_some_and(|q| q.0.contains(&i)); if x != y && has(rb, x) && has(ra, y) && !has(ra, x) { std::mem::swap(&mut x, &mut y) } match (ga.place(x), gb.place(y)) { (Some(a), Some(b)) => b * a.inverse(), _ => DMat4::IDENTITY } } else { gb.place(op).unwrap_or(DMat4::IDENTITY) } }
    fn name(&self, pd: u64) -> (String, Vec<(String, String)>) { let a = self.db.args(pd); let f = at(&a, 2).id().map(|f| self.db.args(f)).unwrap_or_default(); let p = at(&f, 2).id().map(|p| self.db.args(p)).unwrap_or_default(); let (i, n, d) = (at(&p, 0).text(), at(&p, 1).text(), at(&p, 2).text()); let nm = [&n, &i].into_iter().find(|s| !s.is_empty()).cloned().unwrap_or_else(|| "이름 없음".into()); let mut m = vec![]; if !i.is_empty() && i != nm { m.push(("부품 번호".to_string(), i)) } if !d.is_empty() && d != nm { m.push(("설명".into(), d)) } let r = at(&f, 0).text(); if !r.is_empty() { m.push(("버전".into(), r)) } (nm, m) }
    fn product(&mut self, pd: u64, par: Option<usize>, m: DMat4, inst: Option<(u64, Option<u64>)>, cx: &mut Vec<u64>, path: &mut Vec<u64>) {
        if path.contains(&pd) || path.len() > 100 || self.sc.nodes.len() > 1_000_000 { return } path.push(pd); let (n, meta) = self.name(pd); let id = self.sc.add_node(&n, par, m, NodeKind::Group); self.sc.nodes[id].meta = meta; let keep = cx.len();
        if let Some((a, r)) = inst { cx.push(a); cx.extend(r); if self.lk.hidden.contains(&a) || r.is_some_and(|r| self.lk.hidden.contains(&r)) { self.sc.nodes[id].visible = false } }
        let reps = self.reps.get(&pd).cloned().unwrap_or_default(); cx.extend(&reps); let mut items = vec![]; let mut done = HashSet::new(); for r in reps { self.gather(r, DMat4::IDENTITY, Look::default(), &mut items, &mut done, 0) } self.emit(id, items, cx);
        let kids: Vec<(u64, u64, Option<u64>, DMat4)> = self.kids.get(&pd).map(|k| k.iter().map(|i| (i.child, i.nauo, i.rel, i.m)).collect()).unwrap_or_default(); for (c, a, r, m) in kids { self.product(c, Some(id), m, Some((a, r)), cx, path) } cx.truncate(keep); path.pop();
    }
    /// 표현 하나에 들어 있는 형상을 모은다. 반복 배치된 것은 펼친다
    #[allow(clippy::type_complexity)]
    fn gather(&mut self, rep: u64, m: DMat4, l: Look, o: &mut Vec<(u64, DMat4, Unit, Look, bool)>, done: &mut HashSet<u64>, dep: u32) {
        if dep > 20 || o.len() > 1_000_000 { return } self.seen.insert(rep); let Some((items, _, _)) = rep_args(self.db, rep) else { return }; let u = self.unit_of(rep); let hid = self.lk.hidden.contains(&rep);
        for i in items { let t = self.db.ty(i); if shape(t) || (t == b"(" && part(&self.db.parts(i), "MANIFOLD_SOLID_BREP").is_some()) { if dep > 0 || done.insert(i) { self.seen.insert(i); let v = !hid && !self.lk.hidden.contains(&i); o.push((i, m, u, l, v)) } }
            else if t == b"MAPPED_ITEM" { let a = self.db.args(i); let (Some(s), Some(tg)) = (at(&a, 1).id(), at(&a, 2).id()) else { continue }; let s = self.db.args(s); let (Some(or), Some(r)) = (at(&s, 0).id(), at(&s, 1).id()) else { continue }; let k = Geo { db: self.db, u: self.unit_of(r) }.place(or); let g = Geo { db: self.db, u }.place(tg); let (Some(a), Some(b)) = (k, g) else { continue }; let l = self.lk.of.get(&i).copied().unwrap_or(l); let n = o.len(); self.gather(r, m * b * a.inverse(), l, o, done, dep + 1); if self.lk.hidden.contains(&i) { for x in &mut o[n..] { x.4 = false } } } }
        for (c, _, x) in self.rels.get(&rep).cloned().unwrap_or_default() { self.gather(c, m * x, l, o, done, dep + 1) }
    }
    fn emit(&mut self, id: usize, items: Vec<(u64, DMat4, Unit, Look, bool)>, cx: &[u64]) {
        let solid = items.iter().any(|i| self.db.ty(i.0).starts_with(b"MANIFOLD") || self.db.ty(i.0) == b"BREP_WITH_VOIDS" || (!liney(self.db.ty(i.0)) && !self.db.ty(i.0).starts_with(b"TESS"))); let items: Vec<_> = items.into_iter().filter(|i| !(solid && self.db.ty(i.0).starts_with(b"TESS"))).collect(); // 따로 떨어진 면이 아주 많으면(CAD가 면마다 나눠 저장한 파일) 부품 하나로 묶는다
        let mut items = items; if items.len() > 500 { let surf = |t: &[u8]| matches!(t, b"SHELL_BASED_SURFACE_MODEL" | b"FACE_BASED_SURFACE_MODEL" | b"OPEN_SHELL" | b"CLOSED_SHELL" | b"ADVANCED_FACE" | b"FACE_SURFACE"); let all: Vec<_> = items.iter().filter(|i| i.4 && i.1 == items[0].1 && i.2 == items[0].2 && surf(self.db.ty(i.0))).map(|i| i.0).collect(); if all.len() > 500 { let s: HashSet<u64> = all.iter().copied().collect(); let k = all[0] | 1 << 63; let f = *items.iter().find(|i| i.0 == all[0]).unwrap(); items.retain(|i| !s.contains(&i.0)); items.push((k, f.1, f.2, f.3, true)); self.join.insert(k, all); } }
        let one = items.len() == 1 && items[0].1 == DMat4::IDENTITY;
        for (k, (i, m, u, l, vis)) in items.iter().enumerate() { let wire = liney(self.db.ty(*i)); let own = self.lk.of.get(i).copied().unwrap_or_default(); let c = cx.iter().rev().find_map(|c| self.lk.ctx.get(&(*c, *i)).copied()).unwrap_or(Look { surf: own.surf.or(l.surf), line: own.line.or(l.line), alpha: own.alpha.or(l.alpha) });
            let n = if one { id } else { let nm = match self.db.parts(*i).first().map(|p| at(&p.1, 0).text()) { Some(s) if !s.is_empty() && !s.eq_ignore_ascii_case("none") => s, _ => format!("{} {}", if wire { "선" } else { "형상" }, k + 1) }; self.sc.add_node(&nm, Some(id), *m, NodeKind::Model) }; let x = &mut self.sc.nodes[n]; x.kind = NodeKind::Model; if !vis || (wire && solid) { x.visible = false } self.put.push((n, *i, *u, c)) }
    }
}

/// 이웃한 두 면은 같은 모서리를 서로 반대로 지나야 한다. 모든 이웃과 어긋난 면은 경계 방향이 잘못 적힌 것이므로 뒤집는다.
fn turn(b: &Body, fs: &mut [Option<FaceIn>]) {
    let mut use_: HashMap<u64, Vec<(usize, bool)>> = HashMap::new(); for (i, f) in fs.iter().enumerate() { for (l, o) in f.iter().flat_map(|f| &f.loops) { if let Loop::Edges(v) = l { for (e, s) in v { use_.entry(*e).or_default().push((i, (s == o) != b.faces[i].flip)) } } } }
    let mut fl = vec![false; fs.len()]; for i in 0..fs.len() { let Some(f) = &fs[i] else { continue }; let (mut bad, mut good) = (0, 0); for (l, _) in &f.loops { if let Loop::Edges(v) = l { for (e, _) in v { let u = &use_[e]; if u.len() != 2 || u[0].0 == u[1].0 { continue } if (u[0].1 != fl[u[0].0]) == (u[1].1 != fl[u[1].0]) { bad += 1 } else { good += 1 } } } } if bad > 0 && good == 0 { fl[i] = true } }
    for (f, t) in fs.iter_mut().zip(fl) { if let (Some(f), true) = (f, t) { for l in &mut f.loops { l.1 = !l.1 } } }
}

/// 읽은 결과를 확인하는 숫자
#[derive(Default, Debug, Clone)] pub struct Stat { pub faces: usize, pub lost: usize, pub rough: usize, pub edge_bad: usize, pub odd: usize, pub lost_ids: Vec<u64>, pub rough_ids: Vec<u64>, /// 메시마다, 곡면 번호에 해당하는 STEP 면 번호
    pub ids: Vec<Vec<u64>>, pub sec: [f64; 3] }
pub fn load(d: &[u8]) -> Result<Scene, String> { load_stat(d).map(|r| r.0) }

struct Clock(#[cfg(not(target_arch = "wasm32"))] std::time::Instant);
impl Clock { fn new() -> Self { Clock(#[cfg(not(target_arch = "wasm32"))] std::time::Instant::now()) } fn s(&self) -> f64 { #[cfg(not(target_arch = "wasm32"))] { self.0.elapsed().as_secs_f64() } #[cfg(target_arch = "wasm32")] { 0. } } }

pub fn load_stat(d: &[u8]) -> Result<(Scene, Stat), String> {
    let ck = Clock::new(); let db = Db::new(d)?; let db = &db; let mut st = Stat::default(); let lk = looks(db);
    // 단위가 적히지 않은 표현은 파일에서 처음 나온 단위를 쓴다
    let found = db.by[0].iter().find_map(|i| { let e = &db.ents[*i as usize]; if db.raw(e).windows(28).any(|w| w == b"GLOBAL_UNIT_ASSIGNED_CONTEXT") { unit(db, e.id) } else { None } }); let base = found.unwrap_or(Unit { k: 1., a: 1. });
    let mut t = Tree { db, lk, reps: HashMap::new(), kids: HashMap::new(), unit: Default::default(), sc: Scene::default(), put: vec![], seen: Default::default(), rels: HashMap::new(), base, join: HashMap::new() };
    // 부품 → 표현
    let mut pds: HashMap<u64, u64> = HashMap::new(); for n in ["PRODUCT_DEFINITION_SHAPE"] { for i in db.all(n) { if let Some(x) = at(&db.args(i), 2).id() { pds.insert(i, x); } } }
    let is_pd = |i: u64| db.ty(i).starts_with(b"PRODUCT_DEFINITION") && !matches!(db.ty(i), b"PRODUCT_DEFINITION_SHAPE" | b"PRODUCT_DEFINITION_FORMATION" | b"PRODUCT_DEFINITION_CONTEXT" | b"PRODUCT_DEFINITION_RELATIONSHIP" | b"PRODUCT_DEFINITION_USAGE");
    let mut own: HashMap<u64, u64> = HashMap::new(); for i in db.all("SHAPE_DEFINITION_REPRESENTATION") { let a = db.args(i); if let (Some(p), Some(r)) = (at(&a, 0).id().and_then(|p| pds.get(&p)), at(&a, 1).id()) { if is_pd(*p) { let v = t.reps.entry(*p).or_default(); if !v.contains(&r) { v.push(r); own.insert(r, *p); } } } }
    // 표현 사이의 관계
    let mut link: HashMap<u64, Vec<u64>> = HashMap::new(); let mut moved: Vec<(u64, u64, u64, u64)> = vec![];
    for n in ["SHAPE_REPRESENTATION_RELATIONSHIP", "REPRESENTATION_RELATIONSHIP"] { for i in db.all(n) { let a = db.args(i); if let (Some(x), Some(y)) = (at(&a, 2).id(), at(&a, 3).id()) { link.entry(x).or_default().push(y); link.entry(y).or_default().push(x) } } }
    for i in &db.by[0] { let e = &db.ents[*i as usize]; if !db.raw(e).windows(27).any(|w| w == b"REPRESENTATION_RELATIONSHIP") { continue } let p = db.parts(e.id); let Some(a) = part(&p, "REPRESENTATION_RELATIONSHIP") else { continue }; let (Some(x), Some(y)) = (at(a, 2).id(), at(a, 3).id()) else { continue }; match part(&p, "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION").and_then(|v| at(v, 0).id()) { Some(op) => moved.push((e.id, x, y, op)), None => { link.entry(x).or_default().push(y); link.entry(y).or_default().push(x) } } }
    let keys: Vec<u64> = t.reps.keys().copied().collect(); for pd in keys { let mut v = t.reps[&pd].clone(); let mut i = 0; while i < v.len() { for r in link.get(&v[i]).cloned().unwrap_or_default() { if !v.contains(&r) && own.get(&r).is_none_or(|o| *o == pd) && is_rep(db.ty(r)) { own.insert(r, pd); v.push(r) } } i += 1 } t.reps.insert(pd, v); }
    // 조립: 부모 부품 아래에 자식을 놓는다
    let mut cd: HashMap<u64, u64> = HashMap::new(); for i in db.all("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION") { let a = db.args(i); if let (Some(r), Some(n)) = (at(&a, 0).id(), at(&a, 1).id().and_then(|p| pds.get(&p))) { cd.insert(*n, r); } }
    let used: HashSet<u64> = cd.values().copied().collect(); let mv: HashMap<u64, (u64, u64, u64)> = moved.iter().map(|m| (m.0, (m.1, m.2, m.3))).collect(); let mut child: HashSet<u64> = HashSet::new(); let mut lost_place = 0;
    for n in db.all("NEXT_ASSEMBLY_USAGE_OCCURRENCE") { let a = db.args(n); let (Some(p), Some(c)) = (at(&a, 3).id(), at(&a, 4).id()) else { continue }; if p == c { continue } let rel = cd.get(&n).copied(); let m = match rel.and_then(|r| mv.get(&r)) { Some(&(x, y, op)) => { let swap = own.get(&y) == Some(&c) && own.get(&x) != Some(&c); if swap { t.shift(op, x, y).inverse() } else { t.shift(op, x, y) } } None => { if t.reps.contains_key(&c) { lost_place += 1 } DMat4::IDENTITY } }; let m = if m.is_finite() { m } else { DMat4::IDENTITY }; t.kids.entry(p).or_default().push(Inst { child: c, nauo: n, rel, m }); child.insert(c); }
    for (id, x, y, op) in &moved { if used.contains(id) { continue } let m = t.shift(*op, *x, *y); if m.is_finite() { t.rels.entry(*y).or_default().push((*x, *id, m)) } }
    let mut roots: Vec<u64> = db.types.iter().zip(&db.by).filter(|x| x.0.starts_with(b"PRODUCT_DEFINITION")).flat_map(|x| x.1.iter().map(|i| db.ents[*i as usize].id)).filter(|i| is_pd(*i) && !child.contains(i) && (t.kids.contains_key(i) || t.reps.contains_key(i))).collect(); roots.sort_unstable(); if roots.is_empty() { roots = t.kids.keys().copied().collect(); roots.sort_unstable(); roots.truncate(1) }
    for r in roots { t.product(r, None, DMat4::IDENTITY, None, &mut vec![], &mut vec![]) }
    // 부품에 연결되지 않은 형상도 빠뜨리지 않는다
    let maps: HashSet<u64> = db.all("REPRESENTATION_MAP").into_iter().filter_map(|i| at(&db.args(i), 1).id()).collect(); let subs: HashSet<u64> = t.rels.values().flatten().map(|r| r.0).collect(); let mut rest = vec![];
    for (n, v) in db.types.iter().zip(&db.by) { if n.ends_with(b"SHAPE_REPRESENTATION") && !n.starts_with(b"CONTEXT") && !n.starts_with(b"TESS") { rest.extend(v.iter().map(|i| db.ents[*i as usize].id)) } } rest.sort_unstable();
    let had: HashSet<u64> = t.put.iter().map(|p| p.1).collect(); for r in rest { if t.seen.contains(&r) || maps.contains(&r) || subs.contains(&r) { continue } let mut it = vec![]; t.gather(r, DMat4::IDENTITY, Look::default(), &mut it, &mut HashSet::new(), 0); it.retain(|i| !had.contains(&i.0)); if it.is_empty() || (t.sc.nodes.iter().any(|n| n.kind == NodeKind::Model) && it.iter().all(|i| liney(db.ty(i.0)))) { continue } let nm = rep_args(db, r).map(|r| r.2).filter(|s| !s.is_empty()).unwrap_or_else(|| "형상".into()); let id = t.sc.add_node(&nm, None, DMat4::IDENTITY, NodeKind::Group); t.emit(id, it, &[r]) }
    if t.put.is_empty() { for k in ["MANIFOLD_SOLID_BREP", "BREP_WITH_VOIDS", "FACETED_BREP", "SHELL_BASED_SURFACE_MODEL"] { let it: Vec<_> = db.all(k).into_iter().map(|i| (i, DMat4::IDENTITY, base, Look::default(), true)).collect(); if !it.is_empty() { let id = t.sc.add_node("형상", None, DMat4::IDENTITY, NodeKind::Group); t.emit(id, it, &[]) } } }
    let Tree { lk, mut sc, put, join, .. } = t; st.sec[0] = ck.s();

    // 몸체마다 면을 모은다
    let mut idx: HashMap<u64, usize> = HashMap::new(); let mut list: Vec<(u64, Unit)> = vec![]; for p in &put { idx.entry(p.1).or_insert_with(|| { list.push((p.1, p.2)); list.len() - 1 }); }
    let bodies: Vec<(Body, Vec<Option<FaceIn>>)> = par_map(list.clone(), |(i, _)| { let mut b = Body::default(); match join.get(&i) { Some(l) => for x in l { let n = b.faces.len(); body(db, *x, false, 0, &mut b, 0); for f in &mut b.faces[n..] { f.item = *x } }, None => body(db, i, false, 0, &mut b, 0) } b.faces.retain(|f| !lk.hidden.contains(&f.id)); let mut f: Vec<Option<FaceIn>> = b.faces.iter().map(|f| face_in(db, f.id, 0)).collect(); turn(&b, &mut f); (b, f) });
    st.faces = bodies.iter().map(|b| b.0.faces.len()).sum(); st.odd = bodies.iter().map(|b| b.0.odd).sum(); let step = match st.faces { 0..5_000 => 7.5, 5_000..30_000 => 10., 30_000..100_000 => 15., _ => 20. } * PI / 180.;
    // 모서리를 먼저 한 번만 뽑아 이웃한 면이 같은 점을 쓰게 한다
    let mut edges: HashMap<u64, (Vec<DVec3>, bool)> = HashMap::new(); let mut need: Vec<(u64, Unit)> = vec![]; { let mut s = HashSet::new(); for (k, (b, fs)) in bodies.iter().enumerate() { let u = list[k].1; let mut add = |e: u64| if s.insert(e) { need.push((e, u)) }; for e in &b.wire_edges { add(*e) } for f in fs.iter().flatten() { for l in &f.loops { if let Loop::Edges(v) = &l.0 { for e in v { add(e.0) } } } } } }
    let cut = |v: &[(u64, Unit)], step: f64| -> Vec<(u64, Option<(Vec<DVec3>, bool)>)> { par_map(v.chunks(128).map(|c| c.to_vec()).collect(), |c: Vec<(u64, Unit)>| c.into_iter().map(|(e, u)| (e, Geo { db, u }.edge(e, step))).collect::<Vec<_>>()).into_iter().flatten().collect() };
    for (e, r) in cut(&need, step) { if let Some(r) = r { if !r.1 { st.edge_bad += 1 } edges.insert(e, r); } } st.sec[1] = ck.s();
    let units: HashMap<u64, Unit> = need.into_iter().collect(); let mut patch: Vec<Vec<Option<Patch>>> = bodies.iter().map(|b| b.1.iter().map(|_| None).collect()).collect(); let mut todo: Vec<(usize, usize)> = bodies.iter().enumerate().flat_map(|(i, b)| (0..b.1.len()).map(move |j| (i, j))).collect(); let mut fine = step;
    for round in 0..4 {
        let ed = &edges; let bs = &bodies; let ls = &list; let out = par_map(todo.chunks(32).map(|c| c.to_vec()).collect(), |c: Vec<(usize, usize)>| c.into_iter().map(|(i, j)| ((i, j), bs[i].1[j].as_ref().and_then(|f| make(&Geo { db, u: ls[i].1 }, f, ed, step)))).collect::<Vec<_>>()); let mut hot: HashSet<u64> = HashSet::new();
        for ((i, j), p) in out.into_iter().flatten() { if round < 3 && p.as_ref().is_some_and(|p| p.cross) { for l in &bodies[i].1[j].as_ref().unwrap().loops { if let Loop::Edges(v) = &l.0 { hot.extend(v.iter().map(|e| e.0)) } } } patch[i][j] = p }
        if hot.is_empty() { break } fine /= 3.; let before: HashMap<u64, usize> = hot.iter().filter_map(|e| edges.get(e).map(|x| (*e, x.0.len()))).collect(); let mut v: Vec<(u64, Unit)> = hot.iter().map(|e| (*e, units[e])).collect(); v.sort_unstable_by_key(|x| x.0); let mut ch: HashSet<u64> = HashSet::new(); for (e, r) in cut(&v, fine) { if let Some(r) = r { if before.get(&e) != Some(&r.0.len()) { ch.insert(e); edges.insert(e, r); } } }
        todo = bodies.iter().enumerate().flat_map(|(i, b)| b.1.iter().enumerate().filter(|(_, f)| f.as_ref().is_some_and(|f| f.loops.iter().any(|l| matches!(&l.0, Loop::Edges(v) if v.iter().any(|e| ch.contains(&e.0)))))).map(move |(j, _)| (i, j))).collect(); if todo.is_empty() { break }
    }
    for (i, b) in patch.iter().enumerate() { for (j, p) in b.iter().enumerate() { let id = bodies[i].0.faces[j].id; match p { Some(p) if !p.tris.is_empty() => if p.rough { st.rough += 1; st.rough_ids.push(id) }, Some(p) if p.thin => {} _ => { st.lost += 1; st.lost_ids.push(id) } } } }
    // 몸체마다 메시로 묶는다
    let jobs: Vec<(usize, Vec<Option<Patch>>)> = patch.into_iter().enumerate().collect(); let (ed, bs, ls, lk) = (&edges, &bodies, &list, &lk);
    st.ids = jobs.iter().map(|(i, ps)| ps.iter().enumerate().filter(|p| p.1.is_some()).map(|(j, _)| bodies[*i].0.faces[j].id).collect()).collect(); let built: Vec<(Mesh, Vec<Option<Look>>)> = par_map(jobs, |(i, ps)| { let b = &bs[i].0; let g = Geo { db, u: ls[i].1 }; let mut w = Weld::default(); let mut slots: Vec<Option<Look>> = vec![None]; let mut mt = vec![]; let mut vs: Vec<(u32, Vec3)> = vec![]; let mut tr: Vec<[u32; 3]> = vec![]; let mut ts = vec![]; let mut sf = vec![];
        for (j, p) in ps.into_iter().enumerate() { let Some(p) = p else { continue }; let f = b.faces[j]; let c = lk.of.get(&f.id).or_else(|| lk.of.get(&f.shell)).or_else(|| lk.of.get(&f.item)).copied().filter(|l| l.surf.is_some()); let s = match c { None => 0, _ => slots.iter().position(|x| *x == c).unwrap_or_else(|| { slots.push(c); slots.len() - 1 }) } as u32; let base = vs.len() as u32; for (q, n) in p.pos.iter().zip(&p.nrm) { vs.push((w.add(*q), if f.flip { -*n } else { *n })) } for n in p.nrm.len()..p.pos.len() { vs.push((w.add(p.pos[n]), Vec3::Z)) }
            for mut t in p.tris { if f.flip { t.swap(1, 2) } let q = t.map(|x| vs[(base + x) as usize].0); if q[0] == q[1] || q[1] == q[2] || q[0] == q[2] { continue } tr.push(t.map(|x| base + x)); mt.push(s); ts.push(sf.len() as u32) } sf.push(p.surf.unwrap_or(Surf::Other)) }
        let mut lines = vec![]; let mut run = |v: &[DVec3], w: &mut Weld| for x in v.windows(2) { let e = [w.add(x[0]), w.add(x[1])]; if e[0] != e[1] { lines.push(e) } }; for e in &b.wire_edges { if let Some(v) = ed.get(e) { run(&v.0, &mut w) } } for c in &b.wires { if let Some(v) = g.wire(*c, step) { run(&v, &mut w) } }
        let (tp, tt) = tess(&g, &b.tess); let tb: Vec<u32> = tp.iter().map(|p| w.add(*p)).collect(); let tt: Vec<[u32; 3]> = tt.into_iter().map(|t| t.map(|i| tb[i as usize])).filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]).collect(); let pts: Vec<u32> = if tr.is_empty() && lines.is_empty() && tt.is_empty() { b.pts.iter().filter_map(|p| g.pt(*p)).map(|p| w.add(p)).collect() } else { vec![] };
        let pos: Vec<Vec3> = w.pos.iter().map(|p| p.as_vec3()).collect(); let tn = if tt.is_empty() { vec![] } else { smooth_normals(&pos, &tt, 30.) }; let mut m = MeshBuilder::new(&format!("#{}", ls[i].0), pos, vs.len()); let v = |p: u32, n: Vec3| Vert { p, n, c: [255; 4], uv: Vec2::ZERO }; let id: Vec<u32> = vs.iter().map(|x| m.vert(v(x.0, x.1))).collect(); m.m.tris = tr.into_iter().map(|t| t.map(|i| id[i as usize])).collect();
        for (t, n) in tt.iter().zip(tn) { let q = [0, 1, 2].map(|k| m.vert(v(t[k], n[k]))); m.m.tris.push(q); mt.push(0); ts.push(sf.len() as u32) } if !tt.is_empty() { sf.push(Surf::Other) } m.m.points = pts.iter().map(|p| m.vert(v(*p, Vec3::Z))).collect(); m.m.lines = lines.iter().map(|l| l.map(|p| m.vert(v(p, Vec3::Z)))).collect(); if !m.m.tris.is_empty() { m.m.exact = Some(Exact { tri_surf: ts, surfs: sf }) } (m.finish(mt), slots) });
    // 재질과 노드 연결
    let mut mats: HashMap<([u32; 3], u32), usize> = HashMap::new(); sc.materials.push(Material::default()); let mut mat = |c: Option<[f32; 3]>, a: Option<f32>, sc: &mut Scene| -> usize { if c.is_none() && a.is_none_or(|a| a >= 1.) { return 0 } let c = c.unwrap_or(Material::default().diffuse); let a = a.unwrap_or(1.); *mats.entry((c.map(f32::to_bits), a.to_bits())).or_insert_with(|| { let n = sc.materials.len(); sc.materials.push(Material { name: format!("색 {n}"), ambient: c.map(|x| x * 0.3), diffuse: c, opacity: a, ..Default::default() }); n }) };
    for (n, i, _, l) in &put { let k = idx[i]; let (m, slots) = &built[k]; if m.tris.is_empty() && m.lines.is_empty() && m.points.is_empty() { continue } let gs: Vec<usize> = if m.groups.is_empty() { vec![0] } else { m.groups.iter().map(|g| g.mat).collect() }; let base = if m.tris.is_empty() { l.line.or(l.surf) } else { l.surf }; let v = gs.iter().map(|s| match slots[*s] { Some(c) => mat(c.surf, c.alpha.or(l.alpha), &mut sc), None => mat(base, l.alpha, &mut sc) }).collect(); let x = &mut sc.nodes[*n]; x.mesh = Some(k); x.mats = v }
    sc.meshes = built.into_iter().map(|b| b.0).collect(); for n in 0..sc.nodes.len() { if let Some(m) = sc.nodes[n].mesh { let nm = sc.nodes[n].name.clone(); if sc.meshes[m].name.starts_with('#') { sc.meshes[m].name = nm } } }
    sc.unit_m = found.map(|_| 0.001);
    if st.lost > 0 { sc.warnings.push(format!("면 {}개 중 {}개를 만들지 못해 빠졌습니다.", st.faces, st.lost)) } if st.rough > 0 { sc.warnings.push(format!("면 {}개 중 {}개는 곡면을 정확히 만들지 못해 경계만 이어 표시했습니다.", st.faces, st.rough)) } if st.edge_bad > 0 { sc.warnings.push(format!("모서리 {}개는 곡선을 읽지 못해 곧게 이었습니다.", st.edge_bad)) } if st.odd > 0 { sc.warnings.push(format!("지원하지 않는 형상 {}개는 표시하지 못했습니다.", st.odd)) } if lost_place > 0 { sc.warnings.push(format!("부품 {lost_place}개는 조립 위치가 파일에 없어 원점에 놓았습니다.")) }
    st.sec[2] = ck.s(); if sc.meshes.iter().all(|m| m.tris.is_empty() && m.lines.is_empty() && m.points.is_empty()) { return Err(if db.ents.len() < 50 { "STEP 파일에 형상이 없습니다." } else { "STEP 파일에서 표시할 형상을 찾지 못했습니다." }.into()) } Ok((sc, st))
}
#[derive(Default)] struct Weld { pos: Vec<DVec3>, at: HashMap<[u64; 3], u32> }
impl Weld { fn add(&mut self, p: DVec3) -> u32 { let k = [p.x + 0., p.y + 0., p.z + 0.].map(f64::to_bits); *self.at.entry(k).or_insert_with(|| { self.pos.push(p); self.pos.len() as u32 - 1 }) } }

fn make(g: &Geo, f: &FaceIn, ed: &HashMap<u64, (Vec<DVec3>, bool)>, step: f64) -> Option<Patch> {
    let mut loops: Vec<Vec<DVec3>> = vec![]; for (l, o) in &f.loops { let mut v: Vec<DVec3> = vec![]; match l { Loop::Poly(p) => v.extend(p.iter().filter_map(|i| g.pt(*i))), Loop::Edges(e) => for (e, s) in e { let Some((p, _)) = ed.get(e) else { continue }; if *s { v.extend(p) } else { v.extend(p.iter().rev()) } } } if !o { v.reverse() } if !v.is_empty() { loops.push(v) } }
    let s = match f.surf.filter(|_| !f.flat).and_then(|s| g.surface(s, 0)) { Some(s) => s, None => { let l = loops.iter().max_by_key(|l| l.len())?; let n: DVec3 = (0..l.len()).map(|i| (l[i] - l[0]).cross(l[(i + 1) % l.len()] - l[0])).sum(); let mut p = step_mesh::face(&Sf::Plane(Fr::new(l[0], Some(n), None)), loops, true, step); p.rough = !f.flat; return Some(p) } };
    let seam = f.loops.iter().any(|(l, _)| if let Loop::Edges(v) = l { v.iter().enumerate().any(|(i, e)| v[..i].iter().any(|x| x.0 == e.0)) } else { false }); let mut p = step_mesh::face_seam(&s, loops, f.sense, step, seam); if !p.rough { p.surf = Some(s.exact()) } Some(p)
}
/// 이미 삼각형으로 저장된 면
fn tess(g: &Geo, ids: &[u64]) -> (Vec<DVec3>, Vec<[u32; 3]>) {
    let mut o = (vec![], vec![]); let mut memo: HashMap<u64, u32> = HashMap::new(); for id in ids { let a = g.db.args(*id); let Some(c) = at(&a, 1).id() else { continue }; let base = *memo.entry(c).or_insert_with(|| { let b = o.0.len() as u32; let l = g.db.args(c); if let Some(v) = l.iter().rev().find(|v| !v.list().is_empty()) { for p in v.list() { let q = p.nums(); o.0.push(if q.len() == 3 { DVec3::new(q[0], q[1], q[2]) * g.u.k } else { DVec3::ZERO }) } } b }); let n = o.0.len() as u32;
        let ls: Vec<&V> = a.iter().skip(2).filter(|v| matches!(v, V::List(_))).collect(); let deep = |v: &V| v.list().first().is_some_and(|x| matches!(x, V::List(_))); let flat = |v: &V| v.list().first().is_some_and(|x| x.num().is_some()); let map: Vec<u32> = ls.iter().find(|v| flat(v)).map(|v| v.nums().iter().map(|x| *x as u32).collect()).unwrap_or_default(); let at = |i: f64| -> u32 { let i = i as usize; let k = if map.is_empty() { i as u32 } else { map.get(i.wrapping_sub(1)).copied().unwrap_or(0) }; base + k.wrapping_sub(1) }; let mut put = |t: [u32; 3]| if t.iter().all(|i| *i < n) { o.1.push(t) };
        // 법선 목록은 실수라서 정수만 들어 있는 목록과 구분한다
        let ints: Vec<&&V> = ls.iter().filter(|v| deep(v) && v.list().iter().all(|r| r.nums().iter().all(|x| x.fract() == 0. && *x >= 1.))).collect(); if g.db.ty(*id).starts_with(b"COMPLEX") { let k = ints.len(); let both = a.len() >= 2 && k == 2; for (w, l) in ints.iter().enumerate() { let fan = if both { w == 1 } else { a.last().is_some_and(|x| std::ptr::eq(x, **l)) }; for r in l.list() { let r: Vec<u32> = r.nums().into_iter().map(at).collect(); for i in 2..r.len() { put(if fan { [r[0], r[i - 1], r[i]] } else if i % 2 == 0 { [r[i - 2], r[i - 1], r[i]] } else { [r[i - 1], r[i - 2], r[i]] }) } } } } else if let Some(l) = ints.last() { for r in l.list() { let r = r.nums(); if r.len() == 3 { put([at(r[0]), at(r[1]), at(r[2])]) } } } } o
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn text() { assert_eq!(decode(b"\\X2\\D310B9AC\\X0\\ a''b"), "판리 a'b"); assert_eq!(decode("기어".as_bytes()), "기어"); assert_eq!(decode(&[0xb1, 0xe2, 0xbe, 0xee]), "기어"); }
    #[test] fn values() { let d = b"ISO-10303-21;DATA;\n#1=A('x;y''',(1.E+003,-2,.5),#7,$,*,.T.,L(3.));/* #9=Z(); */\n#3=(B(1)C(#1,'q'));ENDSEC;"; let db = Db::new(d).unwrap(); assert_eq!(db.ents.len(), 2); let a = db.args(1); assert_eq!(a.len(), 7); assert_eq!(a[1].nums(), vec![1000., -2., 0.5]); assert_eq!(a[2].id(), Some(7)); assert!(a[5].yes()); assert_eq!(a[6].num(), Some(3.)); let p = db.parts(3); assert_eq!(part(&p, "C").unwrap()[0].id(), Some(1)); }
}
/// 시험용: 면 하나를 따로 만들어 본다
pub fn trace(d: &[u8], ids: &[u64]) -> String {
    let db = Db::new(d).unwrap(); let u = db.by[0].iter().find_map(|i| unit(&db, db.ents[*i as usize].id)).unwrap_or(Unit { k: 1., a: 1. }); let g = Geo { db: &db, u }; let mut o = String::new(); use std::fmt::Write; let step = std::env::var("STEP_DEG").ok().and_then(|s| s.parse::<f64>().ok()).unwrap_or(10.) * PI / 180.;
    for id in ids { let Some(f) = face_in(&db, *id, 0) else { let _ = writeln!(o, "#{id} 면을 읽지 못함"); continue }; let mut ed = HashMap::new(); let _ = writeln!(o, "#{id} 방향 {} 곡면 {}", f.sense, f.surf.and_then(|s| g.surface(s, 0)).map(|s| { let t = format!("{s:?}"); t.chars().take(330).collect::<String>() }).unwrap_or("없음".into()));
        for (l, or) in &f.loops { let _ = writeln!(o, " 고리 {or}"); if let Loop::Edges(v) = l { for (e, s) in v { if let Some(p) = g.edge(*e, step) { let len: f64 = p.0.windows(2).map(|w| w[0].distance(w[1])).sum(); let uv = f.surf.and_then(|s| g.surface(s, 0)).map(|s| { let q = |i: usize| { let q = s.inv(p.0[i], None); format!("({:.5},{:.5};{:.1e})", q.x, q.y, s.at(q).distance(p.0[i])) }; q(0) + &q(p.0.len() / 2) + &q(p.0.len() - 1) }).unwrap_or_default(); let _ = writeln!(o, "  모서리 #{e} {s} 점{} 길이{len:.5} {:.4}→{:.4} {} uv{uv}", p.0.len(), p.0[0], p.0[p.0.len() - 1], String::from_utf8_lossy(db.ty(at(&db.args(*e), 3).id().unwrap_or(0)))); ed.insert(*e, p); } } } }
        let p = make(&g, &f, &ed, step); let _ = match p { None => writeln!(o, " 결과 없음"), Some(p) => writeln!(o, " 결과 삼각 {} 점 {} 엇갈림 {} 근사 {} 면적 {:.5}", p.tris.len(), p.pos.len(), p.cross, p.rough, p.tris.iter().map(|t| { let q = t.map(|i| p.pos[i as usize]); (q[1] - q[0]).cross(q[2] - q[0]).length() * 0.5 }).sum::<f64>()) }; } o
}
/// 시험용: 곡면 위의 값
pub fn sample(d: &[u8], id: u64, uv: &[[f64; 2]]) -> Vec<[DVec3; 2]> { let db = Db::new(d).unwrap(); let g = Geo { db: &db, u: Unit { k: 1., a: 1. } }; let s = g.surface(face_in(&db, id, 0).unwrap().surf.unwrap(), 0).unwrap(); uv.iter().map(|q| { let q = glam::DVec2::new(q[0], q[1]); [s.at(q), s.normal(q)] }).collect() }
