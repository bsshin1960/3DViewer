//! PRC 정밀 형상(위상·곡선·곡면) 읽기. 삼각형이 없는 파일은 여기서 삼각형을 만들고, 있는 파일은 정확한 반지름을 재는 데 쓴다.
use crate::{prc_tess::*, scene::Surf};
use glam::{DMat3, DMat4, DVec2, DVec3, Vec3};

#[derive(Clone, Debug)] pub enum Shape { Plane, Cyl(f64), Cone(f64, f64), Sphere(f64), Torus(f64, f64), Nurbs(Box<Nurbs>), Ruled(Pl, Pl), Rev(DVec3, DVec3, Pl), Ext(DVec3, Pl), Sum(DVec3, Pl, Pl), Other }
/// 같은 간격으로 뽑은 점으로 나타낸 곡선
#[derive(Clone, Debug)] pub struct Pl { p: Vec<DVec3>, d: (f64, f64) }
impl Pl { fn at(&self, t: f64) -> DVec3 { let n = self.p.len() - 1; let w = self.d.1 - self.d.0; if n == 0 || w == 0. { return self.p[0] } let f = ((t - self.d.0) / w * n as f64).clamp(0., n as f64); let i = (f as usize).min(n - 1); self.p[i].lerp(self.p[i + 1], f - i as f64) } fn seg(&self) -> usize { (self.p.len() - 1).clamp(1, 200) } }
#[derive(Clone, Debug)] pub struct Nurbs { pub du: usize, pub dv: usize, pub nu: usize, pub nv: usize, pub cp: Vec<[f64; 4]>, pub ku: Vec<f64>, pub kv: Vec<f64> }
#[derive(Clone, Debug)] pub struct SurfD { pub m: DMat4, pub shape: Shape, pub swap: bool, pub dom: [DVec2; 2], pub a: DVec2, pub b: DVec2 }
#[derive(Clone, Debug)] pub struct FaceD { pub surf: Option<usize>, pub dom: Option<[DVec2; 2]>, pub loops: usize, /// 경계선 (곡선을 읽은 것만)
    pub rings: Vec<Vec<DVec3>>, pub gfx: Option<Gfx> }
#[derive(Clone, Debug, Default)] pub struct Body { pub faces: Vec<FaceD>, pub wire: Option<Vec<DVec3>>, pub ok: bool }
#[derive(Default)] pub struct Ctx { pub surfs: Vec<SurfD>, pub bodies: Vec<Body>, depth: u32, last: Option<Vec<DVec3>>, dom: (f64, f64), ring: Vec<DVec3>, edge: Option<Vec<DVec3>> }

fn base(b: &mut Bits, attr: &dyn Fn(&mut Bits) -> R<()>) -> R<()> { if b.bit()? { attr(b)?; if !b.bit()? { b.name = b.str()? } b.u32()?; } Ok(()) }
fn xf(b: &mut Bits, d3: bool) -> R<DMat4> {
    if !b.bit()? { return Ok(DMat4::IDENTITY) } let k = b.u8()?; let (mut o, mut r, mut s) = (DVec3::ZERO, DMat3::IDENTITY, 1.);
    if d3 { if k & 1 != 0 { o = b.v3()? } if k & 2 != 0 { let (x, y) = (b.v3()?, b.v3()?); r = DMat3::from_cols(x, y, if k & 4 != 0 { y.cross(x) } else { x.cross(y) }) } } else { if k & 1 != 0 { o = b.v2()?.extend(0.) } if k & 2 != 0 { let (x, y) = (b.v2()?.extend(0.), b.v2()?.extend(0.)); r = DMat3::from_cols(x, y, DVec3::Z) } }
    if k & 8 != 0 { s = b.f64()? } Ok(DMat4::from_translation(o) * DMat4::from_mat3(r * s))
}
type At<'x> = &'x dyn Fn(&mut Bits) -> R<()>;
impl Ctx {
    fn deep(&mut self) -> R<()> { self.depth += 1; if self.depth > 200 { return err("정밀 형상이 너무 깊습니다") } Ok(()) }
    fn cv(&mut self, b: &mut Bits, at: At) -> R<Option<Pl>> { self.last = None; self.pcurve(b, at)?; let d = self.dom; Ok(self.last.take().filter(|p| !p.is_empty()).map(|p| Pl { p, d })) }
    fn pcurve(&mut self, b: &mut Bits, at: At) -> R<()> { if b.bit()? { b.u32()?; return Ok(()) } self.curve(b, at) }
    fn curve(&mut self, b: &mut Bits, at: At) -> R<()> {
        self.deep()?; let ty = b.u32()?; self.last = None; if ty == 0 { self.depth -= 1; return Ok(()) } base(b, at)?; b.u32()?; let d3 = b.bit()?;
        if ty == 13 { let rat = b.bit()?; let deg = b.u32()? as usize; let (n, k) = (b.count(1)? + 1, b.count(1)? + 1); let mut cp = vec![]; for _ in 0..n { let (x, y) = (b.f64()?, b.f64()?); let z = if d3 { b.f64()? } else { 0. }; let w = if rat { b.f64()? } else { 1. }; cp.push([x, y, z, w]) } let mut u = vec![]; for _ in 0..k { u.push(b.f64()?) } b.u32()?; b.u32()?;
            if k == n + deg + 1 && deg > 0 && deg < 32 && n > deg { let (a, c) = (u[deg], u[n]); let m = ((n - deg) * 8).clamp(1, 512); self.dom = (a, c); self.last = Some((0..=m).map(|i| { let q = nurbs1(&cp, &u, deg, a + (c - a) * i as f64 / m as f64); DVec3::new(q[0], q[1], q[2]) / q[3] }).collect()) } self.depth -= 1; return Ok(()) }
        let m = xf(b, d3)?; if ty == 23 || ty == 26 { if ty == 23 { self.pcurve(b, at)?; b.v3()?; b.f64()?; } else { self.pcurve(b, at)? } self.depth -= 1; self.last = None; return Ok(()) }
        let (lo, hi, pa, pb) = (b.f64()?, b.f64()?, b.f64()?, b.f64()?); let arc = |r1: f64, r2: f64| Some((0..=64).map(|i| { let t = lo + (hi - lo) * i as f64 / 64.; let t = pa * t + pb; m.transform_point3(DVec3::new(r1 * t.cos(), r2 * t.sin(), 0.)) }).collect::<Vec<_>>()); let mut out = None;
        match ty {
            14 => { let r = b.f64()?; out = arc(r, r) } 17 => { let (x, y) = (b.f64()?, b.f64()?); out = arc(x, y) } 22 => { let f = |t: f64| m.transform_point3(DVec3::X * (pa * t + pb)); if lo.abs() < 1e9 && hi.abs() < 1e9 { out = Some(vec![f(lo), f(hi)]) } }
            25 => { let n = b.count(2)?; let mut v = vec![]; for _ in 0..n { v.push(m.transform_point3(if d3 { b.v3()? } else { b.v2()?.extend(0.) })) } out = Some(v) }
            15 => { let n = b.count(2)?; let mut v: Vec<DVec3> = vec![]; for _ in 0..n { self.pcurve(b, at)?; let same = b.bit()?; if let Some(mut c) = self.last.take() { if !same { c.reverse() } v.extend(c.into_iter().map(|p| m.transform_point3(p))) } } b.bit()?; out = Some(v) }
            16 => { b.f64()?; self.pcurve(b, at)?; self.psurf(b, at)?; b.v2()?; b.v2()?; } 20 => { b.f64()?; b.f64()?; b.u8()?; } 24 => { b.f64()?; b.u8()?; }
            18 => { b.f64()?; b.f64()?; math(b, 0)?; math(b, 0)?; if d3 { math(b, 0)? } }
            19 => { let k = b.u8()?; b.bit()?; b.v3()?; for _ in 0..if k == 0 { 8 } else { 10 } { b.f64()?; } if k != 0 { for _ in 0..3 { math(b, 0)? } } }
            21 => { self.psurf(b, at)?; self.psurf(b, at)?; for _ in 0..3 { b.bit()?; } let n = b.count(20)?; for _ in 0..n { b.v3()?; b.v2()?; b.v2()?; b.v3()?; b.f64()?; b.f64()?; b.u8()?; } for _ in 0..2 { b.v3()?; b.u32()?; } b.f64()?; b.f64()?; b.bit()?; }
            12 => { self.psurf(b, at)?; b.i32()?; let n = b.count(6)?; for _ in 0..n { b.v3()?; } b.f64()?; b.f64()?; self.psurf(b, at)?; for _ in 0..3 { b.bit()?; } b.f64()?; b.f64()?; for _ in 0..2 { b.v3()?; b.u32()?; } }
            _ => return err(format!("지원하지 않는 곡선({ty})입니다")),
        }
        self.dom = (lo, hi); self.last = out; self.depth -= 1; Ok(())
    }
    fn psurf(&mut self, b: &mut Bits, at: At) -> R<Option<usize>> { if b.bit()? { b.u32()?; return Ok(None) } self.surf(b, at) }
    pub fn surf(&mut self, b: &mut Bits, at: At) -> R<Option<usize>> {
        self.deep()?; let ty = b.u32()?; if ty == 0 { self.depth -= 1; return Ok(None) } base(b, at)?; b.u32()?; let mut s = SurfD { m: DMat4::IDENTITY, shape: Shape::Other, swap: false, dom: [DVec2::ZERO; 2], a: DVec2::ONE, b: DVec2::ZERO };
        if ty == 80 {
            let rat = b.bit()?; let (du, dv) = (b.u32()? as usize, b.u32()? as usize); let v = [b.count(1)?, b.count(1)?, b.count(1)?, b.count(1)?].map(|x| x + 1); let [nu, nv, ku, kv] = v; if du == 0 || dv == 0 || du > 31 || dv > 31 || nu.saturating_mul(nv) > b.left() || ku != nu + du + 1 || kv != nv + dv + 1 || nu <= du || nv <= dv { return err("자유 곡면 자료가 잘못됐습니다") }
            let mut cp = Vec::with_capacity(nu * nv); for _ in 0..nu * nv { let p = b.v3()?; cp.push([p.x, p.y, p.z, if rat { b.f64()? } else { 1. }]) } let mut k = |n: usize| -> R<Vec<f64>> { (0..n).map(|_| b.f64()).collect() }; let (ku, kv) = (k(ku)?, k(kv)?); b.u32()?; b.u32()?;
            s.dom = [DVec2::new(ku[du], kv[dv]), DVec2::new(ku[nu], kv[nv])]; s.shape = Shape::Nurbs(Box::new(Nurbs { du, dv, nu, nv, cp, ku, kv }));
        } else {
            s.m = xf(b, true)?; if ty != 86 { s.swap = b.bit()? } s.dom = [b.v2()?, b.v2()?]; let v = [b.f64()?, b.f64()?, b.f64()?, b.f64()?]; s.a = DVec2::new(v[0], v[1]); s.b = DVec2::new(v[2], v[3]);
            match ty {
                86 => s.shape = Shape::Plane, 82 => s.shape = Shape::Cyl(b.f64()?), 81 => s.shape = Shape::Cone(b.f64()?, b.f64()?), 88 => s.shape = Shape::Sphere(b.f64()?), 92 => s.shape = Shape::Torus(b.f64()?, b.f64()?),
                77 => for _ in 0..3 { self.pcurve(b, at)? }, 87 => if let (Some(x), Some(y)) = (self.cv(b, at)?, self.cv(b, at)?) { s.shape = Shape::Ruled(x, y) }, 83 | 84 => { self.psurf(b, at)?; b.f64()?; } 85 => { self.pcurve(b, at)?; self.pcurve(b, at)?; b.f64()?; } 89 => { b.f64()?; let (o, x, y) = (b.v3()?, b.v3()?, b.v3()?); if let Some(c) = self.cv(b, at)? { s.shape = Shape::Rev(o, x.cross(y).normalize_or(DVec3::Z), c) } } 90 => { let d = b.v3()?; if let Some(c) = self.cv(b, at)? { s.shape = Shape::Ext(d, c) } } 91 => { let o = b.v3()?; if let (Some(x), Some(y)) = (self.cv(b, at)?, self.cv(b, at)?) { s.shape = Shape::Sum(o, x, y) } } 93 => { self.psurf(b, at)?; }
                78 => { for _ in 0..2 { self.psurf(b, at)?; self.pcurve(b, at)? } self.pcurve(b, at)?; for _ in 0..3 { b.bit()?; } b.f64()?; b.f64()?; self.psurf(b, at)?; self.psurf(b, at)?; b.u8()?; }
                _ => return err(format!("지원하지 않는 곡면({ty})입니다")),
            }
        }
        self.surfs.push(s); self.depth -= 1; Ok(Some(self.surfs.len() - 1))
    }
    fn topo(&mut self, b: &mut Bits, at: At, body: &mut Body) -> R<()> {
        if b.bit()? { b.u32()?; return Ok(()) } self.deep()?; let ty = b.u32()?; if ty == 0 { self.depth -= 1; return Ok(()) } base(b, at)?;
        match ty {
            143 => { let n = b.count(6)?; for _ in 0..n { b.v3()?; } } 144 => { b.v3()?; if b.bit()? { b.f64()?; } }
            145 | 146 => { self.pcurve(b, at)?; if ty == 145 { body.wire = self.last.take() } if ty == 146 { self.edge = self.last.take() } if b.bit()? { let (x, y) = (b.f64()?, b.f64()?); if let Some(e) = self.edge.take() { self.edge = Some(cut(e, self.dom, x, y)) } } if ty == 146 { self.topo(b, at, body)?; self.topo(b, at, body)?; if b.bit()? { b.f64()?; } } }
            147 => { self.edge = None; self.topo(b, at, body)?; let e = self.edge.take(); self.pcurve(b, at)?; let o = b.u8()?; b.u8()?; if let Some(mut e) = e { if o == 0 { e.reverse() } if let (Some(l), Some(a), Some(z)) = (self.ring.last().copied(), e.first().copied(), e.last().copied()) { if l.distance(z) < l.distance(a) * 0.5 { e.reverse() } } self.ring.extend(e) } } 148 => { b.u8()?; let n = b.count(2)?; for _ in 0..n { self.topo(b, at, body)?; b.u32()?; } }
            149 => { let surf = self.psurf(b, at)?; let dom = if b.bit()? { Some([b.v2()?, b.v2()?]) } else { None }; if b.bit()? { b.f64()?; } let n = b.count(1)?; b.i32()?; body.faces.push(FaceD { surf, dom, loops: n, rings: vec![], gfx: None }); for _ in 0..n { self.ring.clear(); self.topo(b, at, body)?; let g = std::mem::take(&mut self.ring); if g.len() > 2 { if let Some(f) = body.faces.last_mut() { f.rings.push(g) } } } }
            150 => { b.bit()?; let n = b.count(9)?; for _ in 0..n { self.topo(b, at, body)?; b.u8()?; } } 151 => { let n = b.count(1)?; for _ in 0..n { self.topo(b, at, body)? } } _ => return err(format!("지원하지 않는 위상({ty})입니다")),
        }
        self.depth -= 1; Ok(())
    }
    pub fn body(&mut self, b: &mut Bits, at: At) -> R<()> {
        let ty = b.u32()?; base(b, at)?; let beh = b.u8()?; let mut bd = Body::default(); self.depth = 0;
        let r = (|| -> R<()> { match ty {
            153 => self.topo(b, at, &mut bd), 154 => { let n = b.count(1)?; for _ in 0..n { self.topo(b, at, &mut bd)? } if beh != 0 { b.v3()?; b.v3()?; } Ok(()) }
            156 => { let tol = b.f64()?; self.packed(b, tol, &mut bd)?; for _ in 0..bd.faces.len() { base(b, at)? } Ok(()) } _ => err(format!("지원하지 않는 정밀 형상({ty})입니다")) } })();
        bd.ok = r.is_ok(); self.bodies.push(bd); r
    }
    /// 압축 정밀 형상 가운데 자르지 않은 자유 곡면 조각만 읽는다 (Asymptote가 쓰는 꼴)
    fn packed(&mut self, b: &mut Bits, tol: f64, bd: &mut Body) -> R<()> {
        let no = || Err::<(), String>("압축된 정밀 형상 가운데 지원하지 않는 꼴입니다".into()); let cnt = |b: &mut Bits| -> R<u32> { let n = b.bits(5)?; b.bits(n) }; let nr = cnt(b)?; if b.bits(nr)? != 0 || b.bits(nr)? != 0 || !b.bit()? { return no() }
        let n = if b.bit()? { 1 } else { cnt(b)? }; for _ in 0..n {
            if b.bit()? || b.bits(4)? != 13 { return no() } b.bit()?; if b.bit()? { return no() } let t = tol * 0.2; let d = [b.bits(5)? as usize, b.bits(5)? as usize]; let mut kn: [Vec<f64>; 2] = Default::default();
            for i in 0..2 { if b.bits(16)? != 2 { return no() } let nb = if d[i] > 0 { usize::BITS - (d[i] + 1).leading_zeros() } else { 2 }; if b.bit()? || b.bits(nb)? as usize != d[i] + 1 || !b.bit()? { return no() } kn[i] = (0..2 * (d[i] + 1)).map(|k| (k > d[i]) as u32 as f64).collect() }
            b.bit()?; b.bit()?; let (nu, nv) = (d[0] + 1, d[1] + 1); let (iso, rest) = (b.bits(20)? + 1, b.bits(20)? + 1); let o = b.v3()?; let mut p = vec![DVec3::ZERO; nu * nv]; p[0] = o; let var = |b: &mut Bits, n: u32| -> R<f64> { let s = b.bit()?; let v = b.bits(n - 1)? as f64 * t; Ok(if s { -v } else { v }) }; if iso > 32 || rest > 32 { return no() }
            for j in 1..nv { p[j] = p[j - 1] + DVec3::new(var(b, iso)?, var(b, iso)?, var(b, iso)?) } for i in 1..nu { p[i * nv] = p[(i - 1) * nv] + DVec3::new(var(b, iso)?, var(b, iso)?, var(b, iso)?) }
            for i in 1..nu { for j in 1..nv { let c = p[(i - 1) * nv + j - 1]; let (v, u) = (p[(i - 1) * nv + j] - c, p[i * nv + j - 1] - c); let k = b.bits(2)?; let ne = u.cross(v).normalize_or_zero(); let ue = u.normalize_or_zero(); p[i * nv + j] = c + u + v + match k { 0 => DVec3::ZERO, 1 => ne * var(b, rest)?, 2 => { let (x, y) = (var(b, rest)?, var(b, rest)?); ue * x + ne.cross(ue) * y } _ => DVec3::new(var(b, rest)?, var(b, rest)?, var(b, rest)?) } } }
            if !b.bit()? || !b.bit()? || b.bit()? { return no() } let [ku, kv] = kn; self.surfs.push(SurfD { m: DMat4::IDENTITY, shape: Shape::Nurbs(Box::new(Nurbs { du: d[0], dv: d[1], nu, nv, cp: p.iter().map(|p| [p.x, p.y, p.z, 1.]).collect(), ku, kv })), swap: false, dom: [DVec2::ZERO, DVec2::ONE], a: DVec2::ONE, b: DVec2::ZERO });
            bd.faces.push(FaceD { surf: Some(self.surfs.len() - 1), dom: None, loops: 0, rings: vec![], gfx: None });
        }
        for _ in 0..n { if b.bit()? { return no() } } Ok(())
    }
}
fn math(b: &mut Bits, d: u32) -> R<()> { if d > 30 { return err("수식이 너무 깊습니다") } match b.u32()? { 902 => { b.f64s()?; } 903 => for _ in 0..4 { b.f64()?; }, 904 => { math(b, d + 1)?; math(b, d + 1)? } 905 => for _ in 0..5 { b.f64()?; }, 906 => { let n = b.count(3)?; for _ in 0..n { b.f64()?; math(b, d + 1)? } } k => return err(format!("알 수 없는 수식({k})입니다")) } Ok(()) }
/// 제어점은 가중치를 이미 곱한 동차 좌표로 저장돼 있다
fn nurbs1(cp: &[[f64; 4]], k: &[f64], d: usize, u: f64) -> [f64; 4] {
    let n = cp.len(); let mut s = d; while s + 1 < n && u >= k[s + 1] { s += 1 } let mut q: Vec<[f64; 4]> = (0..=d).map(|j| { cp[s - d + j] }).collect();
    for r in 1..=d { for j in (r..=d).rev() { let i = s - d + j; let w = k[i + d + 1 - r] - k[i]; let a = if w.abs() < 1e-300 { 0. } else { (u - k[i]) / w }; for c in 0..4 { q[j][c] = q[j - 1][c] * (1. - a) + q[j][c] * a } } } q[d]
}
impl SurfD {
    fn at(&self, uv: DVec2) -> DVec3 {
        let uv = if self.swap { DVec2::new(uv.y, uv.x) } else { uv }; let q = self.a * uv + self.b; let (u, v) = (q.x, q.y); let p = match &self.shape { Shape::Plane | Shape::Other => DVec3::new(u, v, 0.), Shape::Cyl(r) => DVec3::new(r * u.cos(), r * u.sin(), v), Shape::Cone(r, a) => { let r = r + v * a.tan(); DVec3::new(r * u.cos(), r * u.sin(), v) } Shape::Sphere(r) => DVec3::new(r * v.cos() * u.cos(), r * v.cos() * u.sin(), r * v.sin()), Shape::Torus(a, c) => { let r = a + c * v.cos(); DVec3::new(r * u.cos(), r * u.sin(), c * v.sin()) }
            Shape::Ruled(x, y) => x.at(v).lerp(y.at(v), u), Shape::Ext(d, c) => c.at(u) + *d * v, Shape::Sum(o, x, y) => x.at(u) + y.at(v) - *o, Shape::Rev(o, d, c) => { let q = c.at(v); let a = *o + *d * (q - *o).dot(*d); let x = q - a; a + x * u.cos() + d.cross(x) * u.sin() }
            Shape::Nurbs(n) => { let row: Vec<[f64; 4]> = (0..n.nu).map(|i| nurbs1(&n.cp[i * n.nv..(i + 1) * n.nv], &n.kv, n.dv, v)).collect(); let q = nurbs1(&row, &n.ku, n.du, u); DVec3::new(q[0], q[1], q[2]) / q[3] } }; self.m.transform_point3(p)
    }
    /// 매개변수 범위를 격자로 나눠 삼각형을 만든다
    pub fn grid(&self, dom: Option<[DVec2; 2]>, out: &mut Tri3, face: u32, style: Option<u32>) -> bool {
        let [a, c] = dom.unwrap_or(self.dom); if matches!(self.shape, Shape::Other) || !(a.is_finite() && c.is_finite()) || a.abs().max_element().max(c.abs().max_element()) > 1e8 { return false } let sp = (c - a) * if self.swap { DVec2::new(self.a.y, self.a.x) } else { self.a }; let sp = if self.swap { DVec2::new(sp.y, sp.x) } else { sp }; let ang = |x: f64| ((x.abs() / 0.1).ceil() as usize).clamp(2, 128);
        let (mut nu, mut nv) = match &self.shape { Shape::Plane => (1, 1), Shape::Cyl(_) | Shape::Cone(..) => (ang(sp.x), 1), Shape::Sphere(_) | Shape::Torus(..) => (ang(sp.x), ang(sp.y)), Shape::Nurbs(n) => (if n.du == 1 { n.nu - 1 } else { ((n.nu - n.du) * 24).min(240) }, if n.dv == 1 { n.nv - 1 } else { ((n.nv - n.dv) * 24).min(240) }), Shape::Ruled(x, y) => (1, x.seg().max(y.seg())), Shape::Ext(_, c) => (c.seg(), 1), Shape::Sum(_, x, y) => (x.seg(), y.seg()), Shape::Rev(_, _, c) => (ang(sp.x), c.seg()), Shape::Other => return false }; if self.swap { std::mem::swap(&mut nu, &mut nv) }
        let base = out.pos.len() as u32; let mut nm = vec![]; let e = (c - a) * 1e-4; for i in 0..=nu { for j in 0..=nv { let q = a + (c - a) * DVec2::new(i as f64 / nu as f64, j as f64 / nv as f64); let p = self.at(q); out.pos.push(p); let f = |d: DVec2| self.at((q + d).clamp(a.min(c), a.max(c))) - self.at((q - d).clamp(a.min(c), a.max(c))); let mut n = f(DVec2::new(e.x, 0.)).cross(f(DVec2::new(0., e.y))); if n.length() < 1e-14 * p.length_squared().max(1e-20) { let q2 = q + ((a + c) * 0.5 - q) * 0.01; let g = |d: DVec2| self.at(q2 + d) - self.at(q2 - d); n = g(DVec2::new(e.x, 0.)).cross(g(DVec2::new(0., e.y))) } nm.push(n.normalize_or(DVec3::Z).as_vec3()) } }
        let id = |i: usize, j: usize| (i * (nv + 1) + j) as u32; let mut put = |t: [u32; 3]| { let q = t.map(|k| out.pos[(base + k) as usize]); if (q[1] - q[0]).cross(q[2] - q[0]).length_squared() > 0. { out.tris.push(t.map(|k| Corner { p: base + k, n: Some(nm[k as usize]), uv: None, c: None })); out.face.push(face); out.style.push(style) } };
        for i in 0..nu { for j in 0..nv { put([id(i, j), id(i + 1, j), id(i + 1, j + 1)]); put([id(i, j), id(i + 1, j + 1), id(i, j + 1)]) } } true
    }
    pub fn exact(&self) -> Surf { let s = self.m.x_axis.truncate().length(); let (o, d) = (self.m.w_axis.truncate(), self.m.z_axis.truncate().normalize_or(DVec3::Z)); match self.shape { Shape::Plane => Surf::Plane { o, n: d }, Shape::Cyl(r) => Surf::Cyl { o, d, r: r.abs() * s }, Shape::Sphere(r) => Surf::Sphere { o, r: r.abs() * s }, Shape::Cone(r, a) => Surf::Cone { o, d, r: r * s, half: a }, Shape::Torus(a, c) => Surf::Torus { o, d, r1: a * s, r2: c * s }, _ => Surf::Other } }
}
/// 점이 곡면에서 떨어진 거리. 정밀 정보가 표시 형상과 맞는지 확인할 때 쓴다.
pub fn off(s: &Surf, p: Vec3) -> f64 { let p = p.as_dvec3(); let ax = |o: DVec3, d: DVec3| { let q = p - o; let h = q.dot(d); (h, (q - d * h).length()) }; match s { Surf::Plane { o, n } => (p - *o).dot(*n).abs(), Surf::Cyl { o, d, r } => (ax(*o, *d).1 - r).abs(), Surf::Sphere { o, r } => (p.distance(*o) - r).abs(), Surf::Cone { o, d, r, half } => { let (h, q) = ax(*o, *d); (q - (r + h * half.tan()).abs()).abs() * half.cos() } Surf::Torus { o, d, r1, r2 } => { let (h, q) = ax(*o, *d); ((q - r1).hypot(h) - r2).abs() } Surf::Other => 0. } }

/// 매개변수 [x, y] 부분만 남긴다
fn cut(e: Vec<DVec3>, d: (f64, f64), x: f64, y: f64) -> Vec<DVec3> { let n = e.len() - 1; let w = d.1 - d.0; if n == 0 || w.abs() < 1e-12 || !(x.is_finite() && y.is_finite()) { return e } let f = |t: f64| ((t - d.0) / w * n as f64).clamp(0., n as f64); let (a, b) = (f(x.min(y)), f(x.max(y))); if b - a < 1e-9 { return e } let at = |t: f64| { let i = (t as usize).min(n - 1); e[i].lerp(e[i + 1], t - i as f64) }; let mut o = vec![at(a)]; o.extend((a.floor() as usize + 1..=n).take_while(|i| (*i as f64) < b).map(|i| e[i])); o.push(at(b)); o }
/// 경계선이 있는 평면을 삼각형으로 나눈다 (가장 큰 고리가 바깥, 나머지는 구멍)
pub fn flat(s: &SurfD, rings: &[Vec<DVec3>], out: &mut Tri3, face: u32, style: Option<u32>) -> bool {
    if !matches!(s.shape, Shape::Plane) || rings.is_empty() { return false } let inv = s.m.inverse(); let mut rs: Vec<Vec<DVec2>> = rings.iter().map(|r| { let mut v: Vec<DVec2> = r.iter().map(|p| inv.transform_point3(*p).truncate()).collect(); v.dedup_by(|a, b| a.distance(*b) < 1e-9); while v.len() > 1 && v[0].distance(v[v.len() - 1]) < 1e-9 { v.pop(); } v }).filter(|r| r.len() > 2).collect(); let area = |r: &[DVec2]| (0..r.len()).map(|i| r[i].perp_dot(r[(i + 1) % r.len()])).sum::<f64>().abs(); rs.sort_by(|a, b| area(b).total_cmp(&area(a))); if rs.is_empty() || area(&rs[0]) < 1e-18 { return false }
    let (mut d, mut h) = (vec![], vec![]); for (i, r) in rs.iter().enumerate() { if i > 0 { h.push(d.len() / 2) } for p in r { d.extend([p.x, p.y]) } } let Ok(ix) = earcutr::earcut(&d, &h, 2) else { return false }; if ix.is_empty() { return false } let base = out.pos.len() as u32; let n = s.m.z_axis.truncate().normalize_or(DVec3::Z).as_vec3(); out.pos.extend(d.chunks_exact(2).map(|p| s.m.transform_point3(DVec3::new(p[0], p[1], 0.))));
    for t in ix.chunks_exact(3) { let mut t = [t[0], t[1], t[2]]; let q = t.map(|k| DVec2::new(d[k * 2], d[k * 2 + 1])); if (q[1] - q[0]).perp_dot(q[2] - q[0]) < 0. { t.swap(1, 2) } out.tris.push(t.map(|k| Corner { p: base + k as u32, n: Some(n), uv: None, c: None })); out.face.push(face); out.style.push(style) } true
}
