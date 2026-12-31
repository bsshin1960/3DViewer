//! 경계선으로 잘린 곡면 한 개를 삼각형으로 나눈다.
//! 경계의 점은 받은 좌표를 그대로 쓰므로 이웃한 면과 틈이 생기지 않는다.
use crate::step_geom::Sf;
use glam::{DVec2, DVec3, Vec3};
use spade::{ConstrainedDelaunayTriangulation, HasPosition, Point2, Triangulation};
use std::{collections::{HashMap, HashSet}, f64::consts::TAU};

type Pt = (DVec2, DVec3);
#[derive(Default, Debug)]
pub struct Patch { pub pos: Vec<DVec3>, pub nrm: Vec<Vec3>, pub tris: Vec<[u32; 3]>, /// 경계선끼리 엇갈림(더 촘촘히 뽑아 다시 할 것)
    pub cross: bool, /// 곡면을 따르지 못하고 경계만 이음
    pub rough: bool, /// 넓이가 없는 면(더 촘촘히 뽑아 볼 것)
    pub thin: bool, /// 측정에 쓸 정확한 곡면
    pub surf: Option<crate::scene::Surf> }

/// 매개변수를 "나눌 칸 수"로 바꾸는 눈금. 많이 휜 곳일수록 칸이 넓다.
struct Scale { t: Vec<f64>, c: Vec<f64> }
impl Scale {
    fn line(a: f64, b: f64, n: f64) -> Scale { let b = if b > a { b } else { a + 1. }; Scale { t: vec![a, b], c: vec![0., n] } }
    fn f(&self, x: f64) -> f64 { lerp(&self.t, &self.c, x) }
    fn inv(&self, x: f64) -> f64 { lerp(&self.c, &self.t, x) }
    fn len(&self) -> f64 { self.c[self.c.len() - 1] }
}
fn lerp(a: &[f64], b: &[f64], x: f64) -> f64 { let i = a.partition_point(|t| *t <= x).clamp(1, a.len() - 1); let w = a[i] - a[i - 1]; b[i - 1] + (b[i] - b[i - 1]) * if w > 0. { (x - a[i - 1]) / w } else { 0. } }

struct V { p: Point2<f64>, id: u32 }
impl HasPosition for V { type Scalar = f64; fn position(&self) -> Point2<f64> { self.p } }

/// 경계선(여러 고리)을 만족하는 삼각형. 고리 안쪽인지는 경계를 지난 횟수로 정한다.
/// 돌려주는 값: 삼각형, 엇갈려서 새로 생긴 점, 엇갈렸는지
fn cdt(pts: &[DVec2], rings: &[Vec<u32>], extra: &[DVec2]) -> Option<(Vec<[u32; 3]>, Vec<DVec2>, bool)> {
    let z = |x: f64| if x.abs() < 1e-30 { 0. } else { x }; let base = pts.len() + extra.len();
    let mut at: HashMap<(u64, u64), usize> = HashMap::with_capacity(base); let mut vs: Vec<(DVec2, u32)> = Vec::with_capacity(base);
    fn put(at: &mut HashMap<(u64, u64), usize>, vs: &mut Vec<(DVec2, u32)>, q: DVec2, id: u32) -> usize { *at.entry((q.x.to_bits(), q.y.to_bits())).or_insert_with(|| { vs.push((q, id)); vs.len() - 1 }) }
    let mut odd: HashSet<(usize, usize)> = HashSet::new(); let flip = |s: &mut HashSet<(usize, usize)>, a: usize, b: usize| if a != b { let k = (a.min(b), a.max(b)); if !s.remove(&k) { s.insert(k); } };
    for r in rings { let v: Vec<usize> = r.iter().map(|&i| { let p = pts[i as usize]; put(&mut at, &mut vs, DVec2::new(z(p.x) + 0., z(p.y) + 0.), i) }).collect(); for i in 0..v.len() { flip(&mut odd, v[i], v[(i + 1) % v.len()]) } }
    for (i, p) in extra.iter().enumerate() { put(&mut at, &mut vs, DVec2::new(z(p.x) + 0., z(p.y) + 0.), (pts.len() + i) as u32); }
    if vs.len() < 3 || vs.iter().any(|v| !v.0.is_finite()) { return None }
    // 엇갈리는 선이 있으면 만나는 자리에서 나눈 뒤 다시 한다
    let mut new = vec![]; let mut cross = false; let mut round = 0;
    let t = loop {
        let mut es: Vec<[usize; 2]> = odd.iter().map(|e| [e.0, e.1]).collect(); es.sort_unstable(); let mut bad: Vec<[usize; 2]> = vec![];
        let t = ConstrainedDelaunayTriangulation::<V>::try_bulk_load_cdt(vs.iter().map(|v| V { p: Point2::new(v.0.x, v.0.y), id: v.1 }).collect(), es.clone(), |e| bad.push(e)).ok()?; if bad.is_empty() { break t } cross = true; round += 1; if round > 4 { break t }
        let mut cut: HashMap<(usize, usize), Vec<(f64, usize)>> = HashMap::new(); bad.truncate(1500);
        for [a, b] in bad { let (p, q) = (vs[a].0, vs[b].0); let d = q - p; let (lo, hi) = (p.min(q), p.max(q)); for &[c, e] in &es { if (c, e) == (a.min(b), a.max(b)) { continue } let (r, s) = (vs[c].0, vs[e].0); if r.min(s).cmpgt(hi).any() || r.max(s).cmplt(lo).any() { continue } let f = s - r; let w = d.perp_dot(f); if w.abs() < 1e-14 * d.length() * f.length() {
                // 겹쳐 놓인 선: 서로의 끝점에서 나눈다
                for (x, y, o, g, k) in [(a, b, c, d, p), (a, b, e, d, p), (c, e, a, f, r), (c, e, b, f, r)] { let h = vs[o].0 - k; let l = g.length_squared(); let u = h.dot(g) / l; if u > 1e-12 && u < 1. - 1e-12 && g.perp_dot(h).abs() < 1e-12 * l { cut.entry((x.min(y), x.max(y))).or_default().push((if x < y { u } else { 1. - u }, o)) } } continue }
            let (u, v) = ((r - p).perp_dot(f) / w, (r - p).perp_dot(d) / w); if !(-1e-12..=1. + 1e-12).contains(&u) || !(-1e-12..=1. + 1e-12).contains(&v) { continue } let n = if u < 1e-12 { a } else if u > 1. - 1e-12 { b } else if v < 1e-12 { c } else if v > 1. - 1e-12 { e } else { let x = p + d * u; let k = vs.len(); let i = put(&mut at, &mut vs, DVec2::new(z(x.x) + 0., z(x.y) + 0.), (base + new.len()) as u32); if i == k { new.push(x) } i };
            if n != a && n != b { cut.entry((a.min(b), a.max(b))).or_default().push((if a < b { u } else { 1. - u }, n)) } if n != c && n != e { cut.entry((c.min(e), c.max(e))).or_default().push((if c < e { v } else { 1. - v }, n)) } } if vs.len() > 200_000 { return None } }
        if cut.is_empty() { break t } let mut ks: Vec<_> = cut.into_iter().collect(); ks.sort_by_key(|k| k.0); for ((a, b), mut l) in ks { if !odd.remove(&(a, b)) { continue } l.sort_by(|x, y| x.0.total_cmp(&y.0)); let mut p = a; for (_, n) in l { flip(&mut odd, p, n); p = n } flip(&mut odd, p, b) }
    };
    let nf = t.num_all_faces(); let mut side = vec![u8::MAX; nf]; let out = t.outer_face().fix().index(); side[out] = 0; let mut st = vec![];
    for e in t.directed_edges() { if e.face().is_outer() { let f = e.rev().face(); if let Some(f) = f.as_inner() { let s = e.is_constraint_edge() as u8; if side[f.fix().index()] == u8::MAX { side[f.fix().index()] = s; st.push(f.fix()) } } } }
    while let Some(f) = st.pop() { let f = t.face(f); let s = side[f.fix().index()]; for e in f.adjacent_edges() { if let Some(g) = e.rev().face().as_inner() { let k = g.fix().index(); if side[k] == u8::MAX { side[k] = s ^ e.is_constraint_edge() as u8; st.push(g.fix()) } } } }
    let tr = t.inner_faces().filter(|f| side[f.fix().index()] == 1).map(|f| f.vertices().map(|v| v.data().id)).collect();
    Some((tr, new, cross))
}

fn area(r: &[Pt]) -> f64 { let o = r[0].0; (0..r.len()).map(|i| (r[i].0 - o).perp_dot(r[(i + 1) % r.len()].0 - o)).sum::<f64>() * 0.5 }
fn inside(r: &[Pt], p: DVec2) -> bool { let mut k = false; for i in 0..r.len() { let (a, b) = (r[i].0, r[(i + 1) % r.len()].0); if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) { k = !k } } k }
fn tidy(l: Vec<DVec3>, e: f64) -> Vec<DVec3> { let mut o: Vec<DVec3> = Vec::with_capacity(l.len()); for p in l { if o.last().is_none_or(|q| q.distance(p) > e) { o.push(p) } } while o.len() > 1 && o[0].distance(o[o.len() - 1]) <= e { o.pop(); } o }

/// 고리를 매개변수 평면에 펼친다. 이음매를 넘어가면 이어서 세고, 한 점으로 모이는 곳에서는 그 변을 따라간다.
fn unroll(s: &Sf, poles: &[(usize, f64, DVec3)], l: &[DVec3], left: bool, tol: f64, step: f64) -> Option<(Vec<Pt>, [i32; 2])> {
    let per = s.per(); let n = l.len(); let pole = |p: DVec3| poles.iter().find(|q| q.2.distance(p) <= tol); let first = l.iter().position(|p| pole(*p).is_none())?; let mut hint = None;
    let raw: Vec<Option<DVec2>> = { let mut r = vec![None; n]; for j in 0..n { let i = (first + j) % n; if pole(l[i]).is_none() { let q = s.inv(l[i], hint); if !q.is_finite() { return None } hint = Some(q); r[i] = Some(q) } } r };
    let start = raw[first]?; let mut cur = start; let mut o = vec![(cur, l[first])]; let mut w = [0; 2]; let mut j = 1;
    while j <= n {
        let i = (first + j) % n;
        if let Some(r) = raw[i] { let mut r = r; for a in 0..2 { if let Some(p) = per[a] { r[a] += p * ((cur[a] - r[a]) / p).round() } } cur = r; if j < n { o.push((r, l[i])) } else { for a in 0..2 { if let Some(p) = per[a] { w[a] = ((cur[a] - start[a]) / p).round() as i32 } } } j += 1; continue }
        let &(ax, mut val, _) = pole(l[i])?; let at = l[i]; let fr = 1 - ax; if let Some(p) = per[ax] { val += p * ((cur[ax] - val) / p).round() } let top = val > cur[ax]; let mut q = cur; q[ax] = val; o.push((q, l[i])); while j <= n && raw[(first + j) % n].is_none() { j += 1 }
        let next = raw[(first + j) % n]?[fr]; let mut d = next - q[fr];
        if let Some(p) = per[fr] { let sg = if (top == (ax == 0)) == left { 1. } else { -1. }; d = sg * (sg * d).rem_euclid(p); if d.abs() < 1e-6 * p || d.abs() > p * (1. - 1e-6) { d = sg * p } }
        let m = if per[fr] == Some(TAU) { (d.abs() / step).ceil().max(1.) as usize } else { 12 }; for k in 1..=m { let mut x = q; x[fr] += d * k as f64 / m as f64; o.push((x, at)) } cur = o[o.len() - 1].0;
    }
    Some((o, w))
}

/// 곡면이 끝나는 변. 뾰족한 끝이면 그 점을 함께 준다.
fn border(s: &Sf, poles: &[(usize, f64, DVec3)], ax: usize, from: f64, up: bool) -> Option<(f64, Option<DVec3>)> {
    let ok = |v: f64| if up { v > from } else { v < from }; let near = |a: f64, b: f64| (a - from).abs() < (b - from).abs();
    let mut r: Option<(f64, Option<DVec3>)> = None; for p in poles.iter().filter(|p| p.0 == ax) { let mut v = p.1; if let Some(w) = s.per()[ax] { v = if up { from + (v - from).rem_euclid(w) } else { from - (from - v).rem_euclid(w) } } if ok(v) && r.is_none_or(|r| near(v, r.0)) { r = Some((v, Some(p.2))) } }
    if r.is_none() && s.per()[ax].is_none() { if let Some((a, b)) = s.lim()[ax] { let v = if up { b } else { a }; if ok(v) { r = Some((v, None)) } } } r
}

/// 휜 정도에 맞춘 눈금
fn scales(s: &Sf, lo: DVec2, hi: DVec2, step: f64) -> [Scale; 2] {
    let ang = |a: f64, b: f64| Scale::line(a, b, ((b - a) / step).max(0.5)); let flat = |a: f64, b: f64| Scale::line(a, b, 0.5);
    let num = |ax: usize| -> Scale {
        let (a, b) = (lo[ax], hi[ax]); if b <= a { return flat(a, b) }
        let mut k: Vec<f64> = match s { Sf::Bs(x) => { let (kn, d, n) = if ax == 0 { (&x.ku, x.p, x.nu) } else { (&x.kv, x.q, x.nv) }; let mut u = kn[d..=n].to_vec(); u.dedup(); let w = u[u.len() - 1] - u[0]; let q = if u.len() > 60 { 1 } else { d.clamp(1, 4) }; let mut o = vec![]; for z in ((a - u[0]) / w).floor() as i64..=((b - u[0]) / w).floor() as i64 { for y in u.windows(2) { for i in 0..q { let t = y[0] + (y[1] - y[0]) * i as f64 / q as f64 + z as f64 * w; if t > a && t < b { o.push(t) } } } } o } _ => (1..24).map(|i| a + (b - a) * i as f64 / 24.).collect() };
        k.insert(0, a); k.push(b); k.dedup_by(|x, y| (*x - *y).abs() < (b - a) * 1e-9); if k.len() < 5 { k = k.windows(2).flat_map(|w| (0..4).map(move |i| w[0] + (w[1] - w[0]) * i as f64 / 4.)).chain([b]).collect() }
        let mut need = vec![0f64; k.len() - 1]; for j in 0..5 { let o = lo[1 - ax] + (hi[1 - ax] - lo[1 - ax]) * (0.04 + 0.23 * j as f64); let g = |t: f64| { let q = if ax == 0 { DVec2::new(t, o) } else { DVec2::new(o, t) }; let e = s.ev(q); (s.normal(q), if ax == 0 { e.1 } else { e.2 }) }; let mut p = g(a + (k[1] - a) * 1e-3); for i in 0..need.len() { let q = g(if i + 1 == need.len() { b - (b - k[i]) * 1e-3 } else { k[i + 1] }); need[i] = need[i].max(p.0.angle_between(q.0) / step); if p.1.length_squared() > 1e-20 && q.1.length_squared() > 1e-20 { need[i] = need[i].max(p.1.angle_between(q.1) * 0.7 / step) } p = q } }
        let tot: f64 = need.iter().sum(); let mut c = vec![0.]; for (i, n) in need.iter().enumerate() { c.push(c[i] + n + (k[i + 1] - k[i]) / (b - a) * (0.5 + 0.05 * tot)) } Scale { t: k, c } };
    let mut r = match s { Sf::Plane(_) => [flat(lo.x, hi.x), flat(lo.y, hi.y)], Sf::Cyl(..) | Sf::Cone(..) => [ang(lo.x, hi.x), flat(lo.y, hi.y)], Sf::Sph(..) | Sf::Tor(..) => [ang(lo.x, hi.x), ang(lo.y, hi.y)], Sf::Rev(..) => [ang(lo.x, hi.x), num(1)], Sf::Ext(..) => [num(0), flat(lo.y, hi.y)], Sf::Bs(_) | Sf::Off(..) => [num(0), num(1)] };
    for x in &mut r { let l = x.len(); if l > 400. { for c in &mut x.c { *c *= 400. / l } } } let m = r[0].len().max(1.) * r[1].len().max(1.); if m > 30_000. { let k = (30_000. / m).sqrt(); for x in &mut r { if x.len() > 2. { for c in &mut x.c { *c *= k } } } } r
}

/// 면 하나. `loops`는 면의 바깥 방향에서 볼 때 안쪽이 왼쪽에 오는 고리, `sense`는 면과 곡면의 방향이 같은지.
pub fn face(s: &Sf, loops: Vec<Vec<DVec3>>, sense: bool, step: f64) -> Patch { face_seam(s, loops, sense, step, false) }
/// `seam`: 경계가 이음매를 따라 오가므로 둘러싼 안쪽이 곧 면이다
pub fn face_seam(s: &Sf, loops: Vec<Vec<DVec3>>, sense: bool, step: f64, seam: bool) -> Patch {
    let (lo, hi) = loops.iter().flatten().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(a, b), p| (a.min(*p), b.max(*p))); let size = if lo.x <= hi.x { (hi - lo).length() } else { 0. };
    let had = !loops.is_empty(); let loops: Vec<Vec<DVec3>> = loops.into_iter().map(|l| tidy(l, size * 1e-10)).filter(|l| l.len() > 1).collect();
    let thin = had && loops.iter().all(|l| l.len() < 3) && !matches!(s, Sf::Sph(..) | Sf::Tor(..)); if thin { return Patch { cross: true, thin, ..Default::default() } }
    if let Sf::Plane(_) = s { return plane(s, &loops, sense) }
    match curved(s, &loops, sense, step, size, seam) { Some(p) if !p.tris.is_empty() => p, _ if had && !loops.is_empty() => rough(&loops), _ => Patch { rough: true, ..Default::default() } }
}
fn finish(mut p: Patch, sense: bool) -> Patch { if !sense { for t in &mut p.tris { t.swap(1, 2) } for n in &mut p.nrm { *n = -*n } } p.tris.retain(|t| { let q = t.map(|i| p.pos[i as usize]); q[0] != q[1] && q[1] != q[2] && q[0] != q[2] }); p }
fn plane(s: &Sf, loops: &[Vec<DVec3>], sense: bool) -> Patch {
    let n = s.normal(DVec2::ZERO).as_vec3(); let mut p = Patch { pos: loops.iter().flatten().copied().collect(), ..Default::default() }; let q: Vec<DVec2> = p.pos.iter().map(|x| s.inv(*x, None)).collect(); if q.len() < 3 { return p } p.nrm = vec![n; q.len()];
    let o = q[0]; let k = q.iter().fold(0f64, |a, b| a.max((*b - o).abs().max_element())); if k <= 0. { return p } let q: Vec<DVec2> = q.iter().map(|x| (*x - o) / k).collect();
    // 볼록한 고리 하나는 부채꼴로 바로 나눈다
    if loops.len() == 1 && q.len() <= 64 { let m = q.len(); let c: Vec<f64> = (0..m).map(|i| { let (a, b, c) = (q[i], q[(i + 1) % m], q[(i + 2) % m]); (b - a).perp_dot(c - b) }).collect(); let turn: f64 = (0..m).map(|i| (q[(i + 1) % m] - q[i]).angle_to(q[(i + 2) % m] - q[(i + 1) % m])).sum(); for sg in [1., -1.] { if c.iter().all(|c| c * sg > 1e-12) && (turn * sg - TAU).abs() < 0.1 { p.tris = (1..m as u32 - 1).map(|i| if sg > 0. { [0, i, i + 1] } else { [0, i + 1, i] }).collect(); return finish(p, sense) } } }
    let mut at = 0; let rings: Vec<Vec<u32>> = loops.iter().map(|l| { let r = (at..at + l.len() as u32).collect(); at += l.len() as u32; r }).collect(); let Some((t, new, x)) = cdt(&q, &rings, &[]) else { return p };
    for v in new { p.pos.push(s.at(o + v * k)); p.nrm.push(n) } p.tris = t; p.cross = x; finish(p, sense)
}
/// 곡면에 맞추지 못할 때: 경계를 가장 잘 맞는 평면에 눌러 나눈다
fn rough(loops: &[Vec<DVec3>]) -> Patch {
    let nw = |l: &[DVec3]| (0..l.len()).map(|i| (l[i] - l[0]).cross(l[(i + 1) % l.len()] - l[0])).sum::<DVec3>(); let Some(n) = loops.iter().map(|l| nw(l)).max_by(|a, b| a.length_squared().total_cmp(&b.length_squared())).filter(|n| n.length_squared() > 0.) else { return Patch { rough: true, ..Default::default() } };
    let mut p = plane(&Sf::Plane(crate::step_geom::Fr::new(loops[0][0], Some(n), None)), loops, true); p.rough = true; p.cross = false; p
}

fn curved(s: &Sf, loops: &[Vec<DVec3>], left: bool, step: f64, size: f64, seam: bool) -> Option<Patch> {
    let per = s.per(); let poles = s.poles(); let tol = (size * 1e-6).max(1e-9); let mut plain: Vec<Vec<Pt>> = vec![]; let mut wind: Vec<(Vec<Pt>, [i32; 2])> = vec![];
    for l in loops { let (r, w) = unroll(s, &poles, l, left, tol, step)?; if w == [0, 0] { if r.len() > 2 { plain.push(r) } } else { wind.push((r, w)) } }
    let eval = |q: DVec2| (q, s.at(q)); let cells = |ax: usize, d: f64| -> usize { match (s, ax) { (Sf::Cyl(..) | Sf::Cone(..), 1) | (Sf::Ext(..), 1) => 1, (Sf::Sph(..) | Sf::Tor(..), _) | (Sf::Rev(..), 0) => (d.abs() / step).ceil().clamp(1., 200.) as usize, _ => 24 } };
    let mut poly: Vec<Vec<Pt>> = vec![];
    if !wind.is_empty() {
        // 한 바퀴 도는 고리: 아래쪽과 위쪽 고리를 이음매로 이어 한 개의 다각형으로 만든다
        let ax = if wind[0].1[0] != 0 { 0 } else { 1 }; let bx = 1 - ax; let p = per[ax]?; let lf = left == (ax == 0); let (mut lower, mut upper) = (vec![], vec![]);
        for (r, w) in wind { if w[ax].abs() != 1 || w[bx] != 0 { return None } let mut r = r; let low = (w[ax] > 0) == lf; if w[ax] < 0 { r.reverse() } if low { lower.push(r) } else { upper.push(r) } }
        // 같은 쪽 고리가 여러 개면(여러 띠) 높이 순서대로 짝짓는다
        let mean = |r: &[Pt]| r.iter().map(|x| x.0[bx]).sum::<f64>() / r.len() as f64; lower.sort_by(|a, b| mean(a).total_cmp(&mean(b))); upper.sort_by(|a, b| mean(a).total_cmp(&mean(b)));
        let n = lower.len().max(upper.len()); if n > 1 && lower.len() != upper.len() { return None }
        for i in 0..n {
            let edge = |from: f64, a0: f64, up: bool| -> Option<Vec<Pt>> { let (v, at) = border(s, &poles, bx, from, up)?; let m = cells(ax, p); Some((0..m).map(|k| { let mut q = DVec2::ZERO; q[ax] = a0 + p * k as f64 / m as f64; q[bx] = v; at.map(|x| (q, x)).unwrap_or_else(|| eval(q)) }).collect()) };
            let (a, b) = match (lower.get(i).cloned(), upper.get(i).cloned()) { (Some(a), Some(b)) => (a, b), (Some(a), None) => { let b = edge(a.iter().map(|x| x.0[bx]).fold(f64::MIN, f64::max), a[0].0[ax], true)?; (a, b) } (None, Some(b)) => { let a = edge(b.iter().map(|x| x.0[bx]).fold(f64::MAX, f64::min), b[0].0[ax], false)?; (a, b) } _ => return None };
            let a0 = a[0].0[ax]; let off = |x: &Pt| { let d = x.0[ax] - a0; d - p * (d / p).round() }; let k = (0..b.len()).min_by(|x, y| off(&b[*x]).abs().total_cmp(&off(&b[*y]).abs()))?;
            // b를 a와 같은 자리에서 시작하게 돌린다
            let sh = a0 + off(&b[k]) - b[k].0[ax]; let mut bb: Vec<Pt> = (0..b.len()).map(|j| { let (mut q, x) = b[(k + j) % b.len()]; q[ax] += sh + if k + j >= b.len() { p } else { 0. }; (q, x) }).collect();
            if let Some(q) = per[bx] { let d = mean(&bb) - mean(&a); let z = d.rem_euclid(q) - d; for x in &mut bb { x.0[bx] += z } }
            let (ea, eb) = (a[0], bb[0]); let m = cells(bx, eb.0[bx] - ea.0[bx]).max(cells(ax, eb.0[ax] - ea.0[ax])); let side: Vec<Pt> = (1..m).map(|j| eval(ea.0.lerp(eb.0, j as f64 / m as f64))).collect(); let mv = |x: &Pt| { let mut q = x.0; q[ax] += p; (q, x.1) };
            let mut r = a.clone(); r.push(mv(&ea)); r.extend(side.iter().map(mv)); r.push(mv(&eb)); r.extend(bb.iter().skip(1).rev().copied()); r.push(eb); r.extend(side.iter().rev().copied()); poly.push(r);
        }
    } else {
        let big = plain.iter().enumerate().max_by(|a, b| area(a.1).abs().total_cmp(&area(b.1).abs())).map(|x| x.0); let whole = |ax: usize| per[ax].is_some() || s.lim()[ax].is_some_and(|(a, b)| [a, b].iter().all(|v| poles.iter().any(|p| p.0 == ax && (p.1 - v).abs() < 1e-9)));
        let all = whole(0) && whole(1); let none = big.is_none(); if none && !(s.lim()[0].is_some() || per[0].is_some()) { return None } if none && !(s.lim()[1].is_some() || per[1].is_some()) { return None }
        let span = |a: usize| per[a].or(s.lim()[a].map(|l| l.1 - l.0)).unwrap_or(f64::MAX); let full = seam || big.is_some_and(|b| area(&plain[b]).abs() > 0.998 * span(0) * span(1)); // 이음매를 따라 전체를 두른 고리
        if none || (all && !full && (area(&plain[big.unwrap()]) > 0.) != left) {
            // 닫힌 곡면 전체, 또는 구멍만 있는 닫힌 곡면
            let c = big.map(|b| plain[b].iter().map(|x| x.0).sum::<DVec2>() / plain[b].len() as f64); let r = [0, 1].map(|a| match (per[a], s.lim()[a]) { (Some(p), _) => { let m = c.map(|c| c[a]).unwrap_or(p * 0.5 + s.lim()[a].map(|l| l.0).unwrap_or(0.)); (m - p * 0.5, m + p * 0.5) } (_, Some(l)) => l, _ => (0., 0.) });
            let n = [0, 1].map(|a| cells(a, r[a].1 - r[a].0)); let g = |i: usize, j: usize| { let f = |a: usize, k: usize| if k == n[a] { r[a].1 } else { r[a].0 + (r[a].1 - r[a].0) * k as f64 / n[a] as f64 }; let q = DVec2::new(f(0, i), f(1, j)); let w = |a: usize, k: usize| if per[a].is_some() && k == n[a] { r[a].0 } else { q[a] }; let e = DVec2::new(w(0, i), w(1, j)); let at = poles.iter().find(|p| (q[p.0] - p.1).abs() < 1e-9).map(|p| p.2).unwrap_or_else(|| s.at(e)); (q, at) };
            let mut o = vec![]; for i in 0..n[0] { o.push(g(i, 0)) } for j in 0..n[1] { o.push(g(n[0], j)) } for i in (1..=n[0]).rev() { o.push(g(i, n[1])) } for j in (1..=n[1]).rev() { o.push(g(0, j)) } poly.push(o);
        } else { poly.push(plain.swap_remove(big.unwrap())) }
    }
    // 나머지 고리를 바깥 고리 안으로 옮긴다
    for mut r in plain { let mut best = None; 'a: for i in [0, 1, -1, 2, -2] { for j in [0, 1, -1, 2, -2] { if (i != 0 && per[0].is_none()) || (j != 0 && per[1].is_none()) { continue } let d = DVec2::new(i as f64 * per[0].unwrap_or(0.), j as f64 * per[1].unwrap_or(0.)); let k = r.iter().step_by(r.len().div_ceil(5)).filter(|x| poly.iter().take(1).any(|p| inside(p, x.0 + d))).count(); if k * 2 > r.len().div_ceil(r.len().div_ceil(5)) { best = Some(d); break 'a } } } if let Some(d) = best { for x in &mut r { x.0 += d } } poly.push(r) }
    let (lo, hi) = poly.iter().flatten().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(a, b), p| (a.min(p.0), b.max(p.0))); let sc = scales(s, lo, hi, step); let to = |q: DVec2| DVec2::new(sc[0].f(q.x), sc[1].f(q.y));
    let mut p = Patch::default(); let mut uv = vec![]; let mut q = vec![]; let mut rings = vec![]; for r in &poly { let b = q.len() as u32; for (u, x) in r { uv.push(*u); q.push(to(*u)); p.pos.push(*x) } rings.push((b..q.len() as u32).collect::<Vec<_>>()) }
    // 안쪽 점: 눈금이 만나는 자리 가운데 경계에서 떨어진 곳
    let mut ex = vec![]; let (nu, nv) = (sc[0].len(), sc[1].len());
    if nu > 1. && nv > 1. {
        let (du, dv) = (nu / nu.ceil(), nv / nv.ceil()); let mut near: HashSet<(i32, i32)> = HashSet::new(); let c = 0.4; let key = |x: DVec2| ((x.x / c).floor() as i32, (x.y / c).floor() as i32);
        for r in &rings { for i in 0..r.len() { let (a, b) = (q[r[i] as usize], q[r[(i + 1) % r.len()] as usize]); let m = (a.distance(b) / (c * 0.7)).ceil().clamp(1., 4000.) as usize; for k in 0..m { near.insert(key(a.lerp(b, k as f64 / m as f64))); } } }
        for j in 1..nv.ceil() as usize { let y = j as f64 * dv; let mut xs: Vec<f64> = vec![]; for r in &rings { for i in 0..r.len() { let (a, b) = (q[r[i] as usize], q[r[(i + 1) % r.len()] as usize]); if (a.y > y) != (b.y > y) { xs.push(a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y)) } } } xs.sort_by(f64::total_cmp);
            for w in xs.chunks_exact(2) { let mut i = (w[0] / du).ceil(); while i * du < w[1] { let x = DVec2::new(i * du, y); let k = key(x); if !(-1..=1).any(|a| (-1..=1).any(|b| (a == 0 || b == 0) && near.contains(&(k.0 + a, k.1 + b)))) { ex.push(x) } i += 1. } } }
    }
    let back = |x: DVec2| DVec2::new(sc[0].inv(x.x), sc[1].inv(x.y)); for x in &ex { let u = back(*x); uv.push(u); p.pos.push(s.at(u)) } let (t, new, cross) = cdt(&q, &rings, &ex)?; for x in &new { let u = back(*x); uv.push(u); p.pos.push(s.at(u)) }
    p.nrm = uv.iter().map(|u| s.normal(*u).as_vec3()).collect(); p.tris = t; p.cross = cross; if p.pos.iter().any(|x| !x.is_finite()) { return None } Some(finish(p, left))
}

#[cfg(test)]
mod tests {
    use super::*; use crate::step_geom::{Cv, Fr}; use std::f64::consts::PI;
    const S: f64 = PI / 18.;
    fn sum(p: &Patch) -> (f64, f64) { let mut a = 0.; let mut v = 0.; for t in &p.tris { let q = t.map(|i| p.pos[i as usize]); let n = (q[1] - q[0]).cross(q[2] - q[0]); a += n.length() * 0.5; v += q[0].dot(n) / 6.; let m = p.nrm[t[0] as usize].as_dvec3() + p.nrm[t[1] as usize].as_dvec3() + p.nrm[t[2] as usize].as_dvec3(); assert!(n.dot(m) > 0., "면 방향이 뒤집힘") } (a, v) }
    fn circ(r: f64, z: f64, rev: bool) -> Vec<DVec3> { let a = DVec3::new(r, 0., z); let mut v = Cv::Circ(Fr::new(DVec3::new(0., 0., z), None, None), r).edge(a, a, true, S); v.pop(); if rev { v.reverse() } v }
    fn near(a: f64, b: f64, e: f64) { assert!((a / b - 1.).abs() < e, "{a} != {b}") }
    #[test] fn cylinder() {
        let c = Sf::Cyl(Fr::new(DVec3::ZERO, None, None), 5.);
        // 이음매 없이 위아래 고리 두 개
        let p = face(&c, vec![circ(5., 0., false), circ(5., 100., true)], true, S); near(sum(&p).0, TAU * 5. * 100., 0.005); assert!(!p.rough && !p.cross);
        // 이음매를 따라 오르내리는 고리 하나
        let mut l = circ(5., 0., false); l.push(DVec3::new(5., 0., 0.)); l.push(DVec3::new(5., 0., 100.)); let mut u = circ(5., 100., true); u.rotate_right(1); l.extend(u); l.push(DVec3::new(5., 0., 100.)); let p = face(&c, vec![l], true, S); near(sum(&p).0, TAU * 500., 0.005);
        // 안쪽 면(구멍)
        let p = face(&c, vec![circ(5., 0., true), circ(5., 100., false)], false, S); near(sum(&p).0, TAU * 500., 0.005);
        // 옆면에 뚫린 구멍
        let h: Vec<DVec3> = (0..40).map(|i| { let t = -(i as f64) / 40. * TAU; let (u, v) = (3. + 0.4 * t.cos(), 50. + 2. * t.sin()); DVec3::new(5. * u.cos(), 5. * u.sin(), v) }).collect(); let p = face(&c, vec![circ(5., 0., false), circ(5., 100., true), h], true, S); near(sum(&p).0, TAU * 500. - PI * 4., 0.005);
    }
    #[test] fn closed() {
        let s = Sf::Sph(Fr::new(DVec3::new(1., 2., 3.), None, None), 5.); let p = face(&s, vec![], true, S); near(sum(&p).0, 4. * PI * 25., 0.01); near(sum(&p).1, 4. / 3. * PI * 125., 0.02);
        let t = Sf::Tor(Fr::new(DVec3::ZERO, None, None), 10., 3.); let p = face(&t, vec![], true, S); near(sum(&p).0, 4. * PI * PI * 30., 0.01); near(sum(&p).1, 2. * PI * PI * 90., 0.02);
        let s = Sf::Sph(Fr::new(DVec3::ZERO, None, None), 5.); // 위쪽 뚜껑과 나머지
        let p = face(&s, vec![circ(3., 4., false)], true, S); near(sum(&p).0, TAU * 5. * 1., 0.02); let p = face(&s, vec![circ(3., 4., true)], true, S); near(sum(&p).0, TAU * 5. * 9., 0.01);
        // 옆구리에 구멍이 난 구
        let f = Fr::new(DVec3::new(4., 0., 0.), Some(DVec3::X), None); let a = f.at(3., 0., 0.); let mut h = Cv::Circ(f, 3.).edge(a, a, false, S); h.pop(); let p = face(&s, vec![h.clone()], true, S); near(sum(&p).0, TAU * 5. * 9., 0.01); h.reverse(); let p = face(&s, vec![h], true, S); near(sum(&p).0, TAU * 5. * 1., 0.02);
        // 자오선 이음매 하나로 된 구
        let f = Fr::new(DVec3::ZERO, Some(-DVec3::Y), Some(DVec3::X)); let mut m = Cv::Circ(f, 5.).edge(DVec3::new(0., 0., -5.), DVec3::new(0., 0., 5.), true, S); let mut b = m.clone(); b.reverse(); m.pop(); b.pop(); m.extend(b); let p = face(&s, vec![m], true, S); near(sum(&p).0, 100. * PI, 0.01);
    }
    #[test] fn cone_and_flat() {
        let h = 0.5f64; let c = Sf::Cone(Fr::new(DVec3::ZERO, None, None), 5., -h); let z = 5. / h.tan(); let p = face(&c, vec![circ(5., 0., false)], true, S); near(sum(&p).0, PI * 5. * (25. + z * z).sqrt(), 0.01);
        let f = Sf::Plane(Fr::new(DVec3::ZERO, None, None)); let p = face(&f, vec![circ(5., 0., false), circ(3., 0., true)], true, S); near(sum(&p).0, PI * 16., 0.01); let p = face(&f, vec![circ(5., 0., true)], false, S); near(sum(&p).0, PI * 25., 0.01);
        // 아주 얇은 고리는 엇갈림을 알려야 한다
        let mut i = circ(4.99, 0., true); for p in &mut i { let (s, c) = 0.087f64.sin_cos(); *p = DVec3::new(p.x * c - p.y * s, p.x * s + p.y * c, 0.) } assert!(face(&f, vec![circ(5., 0., false), i], true, S).cross);
    }
}
