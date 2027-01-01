//! 측정: 집은 곳에서 점·모서리·원·평면을 알아내고 거리·각도·반지름을 계산한다.
use crate::{geom::*, scene::*};
use glam::{DMat3, DMat4, DVec3, Vec3};

#[derive(Clone, Copy, Debug, PartialEq)] pub struct Snaps { pub vertex: bool, pub edge: bool, pub circle: bool, pub silhouette: bool, pub face: bool }
impl Default for Snaps { fn default() -> Self { Snaps { vertex: true, edge: true, circle: true, silhouette: true, face: true } } }
#[derive(Clone, Copy, Debug, PartialEq)] pub enum Ent { Point, Line { a: DVec3, b: DVec3 }, Circle { c: DVec3, n: DVec3, r: f64, cyl: bool, exact: bool }, Plane { n: DVec3 }, Face { n: DVec3 } }
#[derive(Clone, Copy, Debug, PartialEq)] pub struct Pick { pub p: DVec3, pub node: usize, pub ent: Ent }

fn circle_fit(p: &[DVec3], ax: Option<DVec3>) -> Option<(DVec3, DVec3, f64, f64)> { // 중심, 축, 반지름, 최대 오차
    if p.len() < 4 { return None } let c = p.iter().sum::<DVec3>() / p.len() as f64; let n = match ax { Some(n) => n, None => { let mut m = DMat3::ZERO; for q in p { let d = *q - c; m += DMat3::from_cols(d * d.x, d * d.y, d * d.z) } eig_min(m) } };
    let u = n.any_orthonormal_vector(); let v = n.cross(u); let (mut sx, mut sy, mut sxx, mut syy, mut sxy, mut sz, mut szx, mut szy) = (0., 0., 0., 0., 0., 0., 0., 0.); let k = p.len() as f64; for q in p { let d = *q - c; let (x, y) = (d.dot(u), d.dot(v)); let z = x * x + y * y; sx += x; sy += y; sxx += x * x; syy += y * y; sxy += x * y; sz += z; szx += z * x; szy += z * y }
    let m = DMat3::from_cols(DVec3::new(sxx, sxy, sx), DVec3::new(sxy, syy, sy), DVec3::new(sx, sy, k)); let tr = (sxx + syy).max(1e-300); if (sxx * syy - sxy * sxy).abs() < tr * tr * 1e-7 { return None } let s = m.inverse() * DVec3::new(szx, szy, sz); let (a, b) = (s.x * 0.5, s.y * 0.5); let r = (s.z + a * a + b * b).sqrt(); if !r.is_finite() { return None }
    let ce = c + u * a + v * b; let e = p.iter().map(|q| { let d = *q - ce; let ra = d - n * d.dot(n); let off = if ax.is_none() { d.dot(n).abs() } else { 0. }; (ra.length() - r).abs().max(off) }).fold(0., f64::max); Some((ce, n, r, e)) }
/// 대칭 행렬의 가장 작은 고윳값 방향(야코비 회전)
fn eig_min(m: DMat3) -> DVec3 { let mut a = [[m.x_axis.x, m.y_axis.x, m.z_axis.x], [m.x_axis.y, m.y_axis.y, m.z_axis.y], [m.x_axis.z, m.y_axis.z, m.z_axis.z]]; let mut v = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    for _ in 0..24 { for (p, q) in [(0, 1), (0, 2), (1, 2)] { if a[p][q] == 0. { continue } let t: f64 = (a[q][q] - a[p][p]) / (2. * a[p][q]); let t = t.signum() / (t.abs() + (t * t + 1.).sqrt()); let t = if t == 0. { 1. } else { t }; let c = 1. / (t * t + 1.).sqrt(); let s = t * c; for k in 0..3 { let (x, y) = (a[k][p], a[k][q]); a[k][p] = c * x - s * y; a[k][q] = s * x + c * y } for k in 0..3 { let (x, y) = (a[p][k], a[q][k]); a[p][k] = c * x - s * y; a[q][k] = s * x + c * y } for r in v.iter_mut() { let (x, y) = (r[p], r[q]); r[p] = c * x - s * y; r[q] = s * x + c * y } } }
    let i = if a[0][0] <= a[1][1] && a[0][0] <= a[2][2] { 0 } else if a[1][1] <= a[2][2] { 1 } else { 2 }; DVec3::new(v[0][i], v[1][i], v[2][i]).normalize_or(DVec3::Z) }
fn seg_near(p: DVec3, a: DVec3, b: DVec3) -> DVec3 { let d = b - a; let t = ((p - a).dot(d) / d.length_squared().max(1e-300)).clamp(0., 1.); a + d * t }
/// 이어진 모서리를 따라가며 원호인지 확인한다. 원호면 (Circle, 열린 원호의 양 끝점)을 돌려준다.
fn edge_circle(m: &Mesh, t: &Topo, e: u32, w: &DMat4) -> Option<(Ent, Option<[DVec3; 2]>)> {
    let q = |i: u32| w.transform_point3(m.pos[i as usize].as_dvec3()); let [a, b] = t.sharp[e as usize]; let l0 = q(a).distance(q(b)); let mut chain = std::collections::VecDeque::from([a, b]); let mut closed = false;
    for fwd in [true, false] { loop { if chain.len() > 720 { break } let n = chain.len(); let (cur, prev) = if fwd { (chain[n - 1], chain[n - 2]) } else { (chain[0], chain[1]) }; let d = (q(cur) - q(prev)).normalize_or_zero(); let mut best = None; for &i in t.at.get(&cur)? { let [x, y] = t.sharp[i as usize]; let nx = if x == cur { y } else { x }; if nx == prev { continue } let s = q(nx) - q(cur); let c = s.normalize_or_zero().dot(d); let l = s.length(); if c > 0.7 && l < l0 * 2.2 && l > l0 * 0.4 && best.map(|b: (f64, u32)| c > b.0).unwrap_or(true) { best = Some((c, nx)) } } let Some((_, nx)) = best else { break }; if nx == chain[0] || nx == chain[n - 1] { closed = true; break } if chain.contains(&nx) { break } if fwd { chain.push_back(nx) } else { chain.push_front(nx) } } if closed { break } }
    // 원호가 직선으로 이어지면 끝을 줄여 가며 맞춘다
    let mut p: Vec<DVec3> = chain.iter().map(|&i| q(i)).collect(); let k0 = chain.iter().position(|&x| x == a).unwrap_or(0); let (mut lo, mut hi) = (0, p.len()); for _ in 0..12 { let s = &p[lo..hi]; if s.len() < 5 { return None } let (c, n, r, er) = circle_fit(s, None)?; if er < r * 0.012 && r < l0 * 200. { let ends = if closed { None } else { Some([s[0], s[s.len() - 1]]) }; return Some((Ent::Circle { c, n, r, cyl: false, exact: false }, ends)) } let mid = k0.clamp(lo, hi - 1); let (x, y) = (mid - lo, hi - mid); if x > y { lo += (x + 1) / 2 } else { hi -= (y + 1) / 2 } } p.clear(); None }
/// 곡선 중간의 분할 꼭짓점이 아닌, 진짜 끝점(분기점·꺾임점·모서리 끝)인지 판별한다.
fn is_corner(m: &Mesh, t: &Topo, v: u32, w: &DMat4) -> bool {
    let Some(es) = t.at.get(&v) else { return true };
    if es.len() != 2 { return true }
    let q = |i: u32| w.transform_point3(m.pos[i as usize].as_dvec3());
    let p = q(v);
    let o = |e: u32| { let [x, y] = t.sharp[e as usize]; q(if x == v { y } else { x }) };
    let d0 = (o(es[0]) - p).normalize_or_zero();
    let d1 = (p - o(es[1])).normalize_or_zero();
    d0.dot(d1) < 0.85
}
/// 집은 면에서 이어진 매끄러운 영역
pub fn region(m: &Mesh, t: &Topo, tri: u32, max: usize) -> Vec<u32> { let mut seen = std::collections::HashSet::from([tri]); let mut st = std::collections::VecDeque::from([tri]); let mut o = vec![]; while let Some(i) = st.pop_front() { o.push(i); if o.len() >= max { break } for j in t.adj[i as usize] { if j != u32::MAX && (j as usize) < m.tris.len() && seen.insert(j) { st.push_back(j) } } } o }
fn face_ent(m: &Mesh, t: &Topo, tri: u32, w: &DMat4) -> Ent {
    let wn = |i: u32| { let q = m.tri(i as usize).map(|p| w.transform_point3(p.as_dvec3())); (q[1] - q[0]).cross(q[2] - q[0]).normalize_or_zero() }; let n0 = wn(tri); let s = w.x_axis.truncate().length();
    if let Some(e) = &m.exact { if let Some(sf) = e.tri_surf.get(tri as usize).and_then(|&i| e.surfs.get(i as usize)) { match sf { Surf::Plane { .. } => return Ent::Plane { n: n0 }, Surf::Cyl { o, d, r } => return Ent::Circle { c: w.transform_point3(*o), n: w.transform_vector3(*d).normalize_or(DVec3::Z), r: r * s, cyl: true, exact: true }, Surf::Sphere { o, r } => return Ent::Circle { c: w.transform_point3(*o), n: n0, r: r * s, cyl: false, exact: true }, _ => {} } } }
    let rg = region(m, t, tri, 4000); let ns: Vec<DVec3> = rg.iter().map(|&i| wn(i)).filter(|n| *n != DVec3::ZERO).collect(); if ns.iter().all(|n| n.dot(n0) > 0.99995) { return Ent::Plane { n: n0 } }
    // 원통: 법선들이 한 축에 수직
    let mut c = DMat3::ZERO; for n in &ns { c += DMat3::from_cols(*n * n.x, *n * n.y, *n * n.z) } let ax = eig_min(c); if ns.iter().map(|n| n.dot(ax).abs()).fold(0., f64::max) < 0.03 { let mut v: Vec<u32> = rg.iter().flat_map(|&i| m.tri_p(i as usize)).collect(); v.sort_unstable(); v.dedup(); let p: Vec<DVec3> = v.iter().map(|&i| w.transform_point3(m.pos[i as usize].as_dvec3())).collect(); if let Some((ce, n, r, e)) = circle_fit(&p, Some(ax)) { if e < r * 0.015 { return Ent::Circle { c: ce, n, r, cyl: true, exact: false } } } }
    Ent::Face { n: n0 } }
/// 광선이 맞은 곳 `hit`(월드)에서 가장 알맞은 대상을 고른다. `tol`은 화면 허용 거리를 월드 길이로 바꾼 값.
pub fn snap(m: &Mesh, t: &Topo, w: &DMat4, node: usize, tri: u32, hit: DVec3, tol: f64, s: &Snaps) -> Pick {
    let iw = w.inverse(); let lp = iw.transform_point3(hit).as_vec3(); let sc = (w.x_axis.truncate().length()).max(1e-300); let lt = (tol / sc) as f32; let mut be: Option<(f32, u32)> = None; let mut bv: Option<(f32, u32)> = None;
    for (i, e) in t.sharp.iter().enumerate() { let (a, b) = (m.pos[e[0] as usize], m.pos[e[1] as usize]); let d = b - a; let k = ((lp - a).dot(d) / d.length_squared().max(1e-30)).clamp(0., 1.); let q = (a + d * k).distance(lp); if q < lt { if be.map(|x| q < x.0).unwrap_or(true) { be = Some((q, i as u32)) } for v in e { let q = m.pos[*v as usize].distance(lp); if q < lt && bv.map(|x| q < x.0).unwrap_or(true) { bv = Some((q, *v)) } } } }
    let q = |i: u32| w.transform_point3(m.pos[i as usize].as_dvec3());
    if s.vertex { if let Some((_, v)) = bv { // 진짜 끝점(분기점·꺾임점)은 우선 선택하고, 부드러운 곡선 중간 분할점은 곡선/모서리를 먼저 고른다
        let corner = is_corner(m, t, v, w);
        let arc = s.circle && be.and_then(|e| edge_circle(m, t, e.1, w)).is_some();
        if corner && (!arc || !s.circle) { return Pick { p: q(v), node, ent: Ent::Point } }
    } }
    if let Some((_, e)) = be { let [a, b] = t.sharp[e as usize]; let (a, b) = (q(a), q(b)); let sp = seg_near(hit, a, b); if s.circle { if let Some((c, ends)) = edge_circle(m, t, e, w) {
        if s.vertex { if let Some([e0, e1]) = ends { let d0 = sp.distance(e0); let d1 = sp.distance(e1); if d0 <= tol && d0 <= d1 { return Pick { p: e0, node, ent: Ent::Point } } else if d1 <= tol { return Pick { p: e1, node, ent: Ent::Point } } } }
        return Pick { p: sp, node, ent: c }
    } } if s.edge { // 같은 방향으로 이어진 조각을 한 모서리로 합친다
        let d = (b - a).normalize_or_zero(); let grow = |mut cur: u32, d: DVec3| { let mut p = q(cur); for _ in 0..4096 { let Some(n) = t.at.get(&cur).and_then(|v| v.iter().map(|&i| t.sharp[i as usize]).map(|[x, y]| if x == cur { y } else { x }).find(|&n| (q(n) - p).normalize_or_zero().dot(d) > 0.99999)) else { break }; cur = n; p = q(n) } p }; let [i, j] = t.sharp[e as usize]; return Pick { p: sp, node, ent: Ent::Line { a: grow(i, -d), b: grow(j, d) } } } }
    if s.face || s.circle { let f = face_ent(m, t, tri, w); if matches!(f, Ent::Circle { .. }) || s.face { return Pick { p: hit, node, ent: f } } } Pick { p: hit, node, ent: Ent::Point } }

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)] pub enum Kind { Dist, Perp, Radius, Angle, Faces }
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)] pub struct Res { pub kind: Kind, pub value: f64, /// 화면에 그릴 점들
    pub pts: Vec<DVec3>, pub exact: bool, pub angle: Option<f64> }
fn dir(e: &Ent) -> Option<(DVec3, bool)> { match e { Ent::Line { a, b } => Some(((*b - *a).normalize_or_zero(), true)), Ent::Plane { n } | Ent::Face { n } => Some((*n, false)), Ent::Circle { n, cyl, .. } => Some((*n, *cyl)), Ent::Point => None } }
/// 원을 집었으면 중심을 대표점으로 쓴다.
pub fn rep(p: &Pick, center: bool) -> DVec3 { match p.ent { Ent::Circle { c, n, cyl, .. } if center => if cyl { c + n * (p.p - c).dot(n) } else { c }, _ => p.p } }
pub fn calc(k: Kind, p: &[Pick], center: bool) -> Result<Option<Res>, &'static str> {
    let ex = |a: &Pick| !matches!(a.ent, Ent::Circle { exact: false, .. }) || !center;
    Ok(match (k, p) { (Kind::Radius, [a, ..]) => match a.ent { Ent::Circle { c, n, r, cyl, exact } => { let c = if cyl { c + n * (a.p - c).dot(n) } else { c }; let d = a.p - c; let d = if d.length() > r * 0.2 { d.normalize() } else { n.any_orthonormal_vector() }; Some(Res { kind: k, value: r, pts: vec![c, c + d * r, n], exact, angle: None }) } _ => return Err("둥근 모서리나 원통 면을 선택하세요.") },
        (_, [_]) | (_, []) => None, (Kind::Dist, [a, b, ..]) => { let (x, y) = (rep(a, center), rep(b, center)); Some(Res { kind: k, value: x.distance(y), pts: vec![x, y], exact: ex(a) && ex(b), angle: None }) }
        (Kind::Perp, [a, b, ..]) => { let q = rep(b, center); let f = match a.ent { Ent::Line { a: o, b: e } => { let d = (e - o).normalize_or_zero(); o + d * (q - o).dot(d) } Ent::Circle { c, n, cyl: true, .. } => c + n * (q - c).dot(n), Ent::Plane { n } | Ent::Face { n } | Ent::Circle { n, .. } => q - n * (q - a.p).dot(n), Ent::Point => return Err("먼저 모서리나 평면을 선택하세요.") }; Some(Res { kind: k, value: f.distance(q), pts: vec![f, q, a.p], exact: true, angle: None }) }
        (Kind::Angle, [a, b, ..]) => { let (Some((u, lu)), Some((v, lv))) = (dir(&a.ent), dir(&b.ent)) else { return Err("모서리나 면을 두 개 선택하세요.") }; let c = u.dot(v).clamp(-1., 1.).abs().acos().to_degrees(); let an = if lu == lv { if !lu { 180. - u.dot(v).clamp(-1., 1.).acos().to_degrees() } else { c } } else { 90. - c }; Some(Res { kind: k, value: an, pts: vec![a.p, b.p, u, v], exact: true, angle: Some(an) }) }
        (Kind::Faces, [a, b, ..]) => { let (Some((u, false)), Some((v, false))) = (dir(&a.ent), dir(&b.ent)) else { return Err("평평한 면을 두 개 선택하세요.") }; let an = u.dot(v).abs().clamp(0., 1.).acos().to_degrees(); let d = (b.p - a.p).dot(u); Some(Res { kind: k, value: d.abs(), pts: vec![b.p - u * d, b.p, a.p], exact: true, angle: Some(an) }) } }) }

/// 두 삼각형이 만나는지(간섭 확인). 면이 살짝 닿은 것은 제외하도록 `eps`만큼 여유를 둔다.
pub fn tri_tri(a: &[Vec3; 3], b: &[Vec3; 3], eps: f32) -> Option<[Vec3; 2]> {
    let pl = |t: &[Vec3; 3]| { let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero(); (n, n.dot(t[0])) }; let (na, da) = pl(a); let (nb, db) = pl(b); if na == Vec3::ZERO || nb == Vec3::ZERO { return None } let sb = b.map(|p| na.dot(p) - da); let sa = a.map(|p| nb.dot(p) - db); let side = |s: &[f32; 3]| s.iter().any(|x| *x > eps) && s.iter().any(|x| *x < -eps); if !side(&sa) || !side(&sb) { return None }
    let l = na.cross(nb); if l.length_squared() < 1e-10 { return None } let l = l.normalize(); let iv = |t: &[Vec3; 3], s: &[f32; 3]| { let mut o: Vec<Vec3> = vec![]; for i in 0..3 { let j = (i + 1) % 3; if (s[i] > 0.) != (s[j] > 0.) { o.push(t[i] + (t[j] - t[i]) * (s[i] / (s[i] - s[j]))) } } if o.len() < 2 { None } else if l.dot(o[0]) <= l.dot(o[1]) { Some((o[0], o[1])) } else { Some((o[1], o[0])) } }; let (x, y) = (iv(a, &sa)?, iv(b, &sb)?); let lo = if l.dot(x.0) > l.dot(y.0) { x.0 } else { y.0 }; let hi = if l.dot(x.1) < l.dot(y.1) { x.1 } else { y.1 }; if l.dot(hi) - l.dot(lo) > eps { Some([lo, hi]) } else { None } }

#[cfg(test)] mod t { use super::*;
    /// 반지름 10, 높이 30인 원통과 한 변 20인 상자로 측정값을 확인
    fn cyl(n: usize) -> Mesh { let mut pos = vec![]; for z in [0f32, 30.] { for i in 0..n { let a = i as f32 / n as f32 * std::f32::consts::TAU; pos.push(Vec3::new(10. * a.cos(), 10. * a.sin(), z)) } } pos.push(Vec3::ZERO); pos.push(Vec3::Z * 30.); let c = 2 * n as u32; let n = n as u32; let mut t = vec![]; for i in 0..n { let j = (i + 1) % n; t.push([i, j, n + j]); t.push([i, n + j, n + i]); t.push([c, j, i]); t.push([c + 1, n + i, n + j]) } let mut b = MeshBuilder::new("c", pos, 0); for x in &t { let v = x.map(|p| b.vert(Vert { p, n: Vec3::Z, c: [255; 4], uv: Default::default() })); b.m.tris.push(v) } let k = t.len(); b.finish(vec![0; k]) }
    #[test] fn cylinder() { let m = cyl(64); let es = edges(&m, 30.); let t = topo(&m, &es); assert_eq!(t.sharp.len(), 128); let w = DMat4::from_scale(DVec3::splat(2.)); let b = Bvh::build(&m); let h = b.ray(&m, Vec3::new(50., 0.3, 15.), Vec3::NEG_X, 0., 1e9, |_| true).unwrap(); let p = snap(&m, &t, &w, 0, h.tri, DVec3::new(20., 0.6, 30.), 0.5, &Snaps::default()); let Ent::Circle { r, n, .. } = p.ent else { panic!("{p:?}") }; assert!((r - 20.).abs() < 0.01, "{r}"); assert!(n.z.abs() > 0.9999); let r = calc(Kind::Radius, &[p], true).unwrap().unwrap(); assert!((r.pts[0].x).abs() < 0.01);
        let p = snap(&m, &t, &w, 0, h.tri, DVec3::new(20., 0.6, 60.), 0.5, &Snaps::default()); assert!(matches!(p.ent, Ent::Circle { cyl: false, .. }), "{p:?}"); let ms = mass(&m, &DMat4::IDENTITY); assert!(ms.closed); let ex = 64. * 0.5 * 100. * (std::f64::consts::TAU / 64.).sin() * 30.; assert!((ms.volume - ex).abs() / ex < 1e-5, "{} {ex}", ms.volume); let top = b.ray(&m, Vec3::new(1., 2., 90.), Vec3::NEG_Z, 0., 1e9, |_| true).unwrap(); assert!((top.t - 60.).abs() < 1e-4); let a = snap(&m, &t, &DMat4::IDENTITY, 0, top.tri, DVec3::new(1., 2., 30.), 0.5, &Snaps::default()); let bot = b.ray(&m, Vec3::new(1., 2., -90.), Vec3::Z, 0., 1e9, |_| true).unwrap(); let c = snap(&m, &t, &DMat4::IDENTITY, 0, bot.tri, DVec3::new(1., 2., 0.), 0.5, &Snaps::default()); let r = calc(Kind::Faces, &[a, c], true).unwrap().unwrap(); assert!((r.value - 30.).abs() < 1e-6 && r.angle.unwrap() < 1e-6);
        let mut o = vec![]; section(&m, Some(&b), Vec3::Z, 15., &mut o); let ar: f64 = o.iter().map(|s| s[0].as_dvec3().cross(s[1].as_dvec3()).z).sum::<f64>() * 0.5; assert!((ar.abs() - ex / 30.).abs() < 0.01, "{ar}"); }
    /// 20×30×10 상자를 기울이고 멀리 옮겨 놓고 다섯 가지 측정의 오차가 0.01% 이하인지 확인
    #[test] fn accuracy() {
        let v: Vec<Vec3> = (0..8).map(|i| Vec3::new((i & 1) as f32 * 20., (i >> 1 & 1) as f32 * 30., (i >> 2) as f32 * 10.)).collect(); let mut b = MeshBuilder::new("b", v, 24); for q in [[0u32, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] { let k = q.map(|p| b.vert(Vert { p, n: Vec3::Z, c: [255; 4], uv: glam::Vec2::ZERO })); b.m.tris.push([k[0], k[1], k[2]]); b.m.tris.push([k[0], k[2], k[3]]) } let m = b.finish(vec![]);
        let es = edges(&m, 30.); let t = topo(&m, &es); let w = DMat4::from_rotation_translation(glam::DQuat::from_euler(glam::EulerRot::XYZ, 0.3, 1.1, -0.7), DVec3::new(5000., -3000., 800.)); let bv = Bvh::build(&m); let ok = |v: f64, x: f64| assert!((v / x - 1.).abs() < 1e-4, "{v} {x}");
        let pick = |o: Vec3, d: Vec3, tol: f64| { let h = bv.ray(&m, o, d, 0., 1e9, |_| true).unwrap(); snap(&m, &t, &w, 0, h.tri, w.transform_point3((o + d * h.t).as_dvec3()), tol, &Snaps::default()) };
        let up = Vec3::NEG_Z; let (a, c) = (pick(Vec3::new(0.2, 0.2, 50.), up, 1.), pick(Vec3::new(19.8, 29.8, 50.), up, 1.)); assert!(matches!(a.ent, Ent::Point)); ok(calc(Kind::Dist, &[a, c], true).unwrap().unwrap().value, 1300f64.sqrt());
        let e = pick(Vec3::new(10., 0.2, 50.), up, 1.); assert!(matches!(e.ent, Ent::Line { .. }), "{e:?}"); ok(calc(Kind::Perp, &[e, c], true).unwrap().unwrap().value, 30.);
        let (f, g) = (pick(Vec3::new(9., 11., 50.), up, 0.5), pick(Vec3::new(7., 13., -50.), Vec3::Z, 0.5)); ok(calc(Kind::Faces, &[f, g], true).unwrap().unwrap().value, 10.); let s = pick(Vec3::new(50., 9., 4.), Vec3::NEG_X, 0.5); ok(calc(Kind::Angle, &[f, s], true).unwrap().unwrap().value, 90.);
        let ms = mass(&m, &w); assert!(ms.closed); ok(ms.volume, 6000.); ok(ms.area, 2200.); let m = cyl(24); let t = topo(&m, &edges(&m, 30.)); let h = Bvh::build(&m).ray(&m, Vec3::new(50., 0.3, 15.), Vec3::NEG_X, 0., 1e9, |_| true).unwrap(); let p = snap(&m, &t, &w, 0, h.tri, w.transform_point3(DVec3::new(10., 0.3, 15.)), 0.1, &Snaps::default()); ok(calc(Kind::Radius, &[p], true).unwrap().unwrap().value, 10.) }
    #[test] fn touch() { let a = [Vec3::ZERO, Vec3::X, Vec3::Y]; let b = [Vec3::new(0.2, 0.2, -1.), Vec3::new(0.2, 0.2, 1.), Vec3::new(0.9, 0.9, 1.)]; assert!(tri_tri(&a, &b, 1e-5).is_some()); let c = a.map(|p| p + Vec3::Z); assert!(tri_tri(&a, &c, 1e-5).is_none()) } }
