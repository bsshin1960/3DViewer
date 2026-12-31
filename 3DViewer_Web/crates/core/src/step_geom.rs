//! STEP 곡선과 곡면의 수식 계산: 점·접선 구하기, 가까운 매개변수 찾기, 곡선을 휜 정도에 맞춰 점으로 뽑기.
use crate::scene::Surf;
use glam::{DVec2, DVec3};
use std::{f64::consts::{FRAC_PI_2, PI, TAU}, sync::OnceLock};

const MAXD: usize = 26;

/// 위치와 직교 축
#[derive(Clone, Copy, Debug)]
pub struct Fr { pub o: DVec3, pub x: DVec3, pub y: DVec3, pub z: DVec3 }
impl Fr {
    pub fn new(o: DVec3, z: Option<DVec3>, x: Option<DVec3>) -> Fr {
        let z = z.unwrap_or(DVec3::Z).normalize_or(DVec3::Z);
        let r = x.unwrap_or(if z.x.abs() < 0.999_999 { DVec3::X } else { DVec3::Y });
        let mut x = r - z * r.dot(z);
        if x.length_squared() < 1e-20 { x = z.any_orthonormal_vector() }
        let x = x.normalize();
        Fr { o, x, y: z.cross(x), z }
    }
    pub fn loc(&self, p: DVec3) -> DVec3 { let q = p - self.o; DVec3::new(q.dot(self.x), q.dot(self.y), q.dot(self.z)) }
    pub fn at(&self, x: f64, y: f64, z: f64) -> DVec3 { self.o + self.x * x + self.y * y + self.z * z }
    pub fn mat(&self) -> glam::DMat4 { glam::DMat4::from_cols(self.x.extend(0.), self.y.extend(0.), self.z.extend(0.), self.o.extend(1.)) }
}

fn span(k: &[f64], n: usize, p: usize, t: f64) -> usize {
    let mut i = p + k[p..=n].partition_point(|x| *x <= t);
    i = i.saturating_sub(1).clamp(p, n - 1);
    while i > p && k[i] >= k[i + 1] { i -= 1 }
    i
}
/// B-스플라인 기저 함수와 1차 미분
fn basis(k: &[f64], i: usize, p: usize, t: f64) -> ([f64; MAXD], [f64; MAXD]) {
    let (mut n, mut d, mut l, mut r) = ([0.; MAXD], [0.; MAXD], [0.; MAXD], [0.; MAXD]);
    n[0] = 1.;
    let mut low = n;
    for j in 1..=p {
        if j == p { low = n }
        l[j] = t - k[i + 1 - j];
        r[j] = k[i + j] - t;
        let mut s = 0.;
        for q in 0..j { let w = r[q + 1] + l[j - q]; let x = if w != 0. { n[q] / w } else { 0. }; n[q] = s + r[q + 1] * x; s = l[j - q] * x }
        n[j] = s;
    }
    for j in 0..=p {
        let a = if j > 0 { let w = k[i + j] - k[i + j - p]; if w != 0. { low[j - 1] / w } else { 0. } } else { 0. };
        let b = if j < p { let w = k[i + j + 1] - k[i + j + 1 - p]; if w != 0. { low[j] / w } else { 0. } } else { 0. };
        d[j] = p as f64 * (a - b);
    }
    (n, d)
}
fn xyz(q: [f64; 4]) -> DVec3 { DVec3::new(q[0], q[1], q[2]) }

/// B-스플라인 곡선. 제어점은 가중치를 곱한 동차 좌표다.
#[derive(Clone, Debug)]
pub struct Bs { pub p: usize, pub cp: Vec<[f64; 4]>, pub k: Vec<f64>, pub closed: bool }
impl Bs {
    pub fn new(p: usize, cp: Vec<[f64; 4]>, k: Vec<f64>) -> Option<Bs> {
        let n = cp.len();
        if p < 1 || p + 2 > MAXD || n < p + 1 || k.len() != n + p + 1 || k.windows(2).any(|w| w[1] < w[0]) || k[n] <= k[p] || cp.iter().any(|c| c[3] <= 0. || c.iter().any(|x| !x.is_finite())) || k.iter().any(|x| !x.is_finite()) { return None }
        let mut b = Bs { p, cp, k, closed: false };
        let (a, c) = b.range();
        let (lo, hi) = b.cp.iter().map(|c| xyz(*c) / c[3]).fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(l, h), q| (l.min(q), h.max(q)));
        b.closed = b.ev(a).0.distance(b.ev(c).0) < 1e-6 * (hi - lo).length();
        Some(b)
    }
    pub fn range(&self) -> (f64, f64) { (self.k[self.p], self.k[self.cp.len()]) }
    fn ev(&self, t: f64) -> (DVec3, DVec3) {
        let i = span(&self.k, self.cp.len(), self.p, t);
        let (n, d) = basis(&self.k, i, self.p, t);
        let (mut a, mut b) = ([0.; 4], [0.; 4]);
        for j in 0..=self.p { let c = &self.cp[i - self.p + j]; for q in 0..4 { a[q] += c[q] * n[j]; b[q] += c[q] * d[j] } }
        let p = xyz(a) / a[3];
        (p, (xyz(b) - p * b[3]) / a[3])
    }
}

#[derive(Clone, Debug)]
pub enum Cv { Line(DVec3, DVec3), Circ(Fr, f64), Ell(Fr, f64, f64), Hyp(Fr, f64, f64), Par(Fr, f64), Bs(Bs), Poly(Vec<DVec3>), /// 바탕 곡선의 일부. 매개변수는 0~1
    Trim(Box<Cv>, f64, f64), /// 이어 붙인 곡선 (0~개수)
    Comp(Vec<Cv>) }
impl Cv {
    pub fn range(&self) -> Option<(f64, f64)> {
        match self { Cv::Circ(..) | Cv::Ell(..) => Some((0., TAU)), Cv::Bs(b) => Some(b.range()), Cv::Poly(v) => Some((0., v.len() as f64 - 1.)), Cv::Trim(..) => Some((0., 1.)), Cv::Comp(v) => Some((0., v.len() as f64)), _ => None }
    }
    pub fn per(&self) -> Option<f64> {
        match self { Cv::Circ(..) | Cv::Ell(..) => Some(TAU), Cv::Line(..) | Cv::Hyp(..) | Cv::Par(..) => None, Cv::Bs(b) => { let (x, y) = b.range(); b.closed.then_some(y - x) }
            _ => { let (x, y) = self.range()?; let (a, b) = (self.ev(x).0, self.ev(y).0); let m = self.ev((x + y) * 0.5).0; (a.distance(b) < 1e-6 * a.distance(m).max(1e-9)).then_some(y - x) } }
    }
    fn wrap(&self, t: f64) -> f64 { let Some((a, b)) = self.range() else { return t }; if t >= a && t <= b { return t } if self.per().is_some() { a + (t - a).rem_euclid(b - a) } else { t.clamp(a, b) } }
    /// 점과 미분
    pub fn ev(&self, t: f64) -> (DVec3, DVec3) {
        match self {
            Cv::Line(p, d) => (*p + *d * t, *d),
            Cv::Circ(f, r) => { let (s, c) = t.sin_cos(); (f.at(r * c, r * s, 0.), (f.y * c - f.x * s) * *r) }
            Cv::Ell(f, a, b) => { let (s, c) = t.sin_cos(); (f.at(a * c, b * s, 0.), f.y * (b * c) - f.x * (a * s)) }
            Cv::Hyp(f, a, b) => { let t = t.clamp(-50., 50.); let (s, c) = (t.sinh(), t.cosh()); (f.at(a * c, b * s, 0.), f.x * (a * s) + f.y * (b * c)) }
            Cv::Par(f, k) => (f.at(k * t * t, 2. * k * t, 0.), f.x * (2. * k * t) + f.y * (2. * k)),
            Cv::Bs(b) => b.ev(if t.is_finite() { let (x, y) = b.range(); if t >= x && t <= y { t } else if b.closed { x + (t - x).rem_euclid(y - x) } else { t.clamp(x, y) } } else { b.range().0 }),
            Cv::Poly(v) => { let n = v.len() - 1; if n == 0 { return (v[0], DVec3::ZERO) } let t = t.clamp(0., n as f64); let i = (t as usize).min(n - 1); (v[i].lerp(v[i + 1], t - i as f64), v[i + 1] - v[i]) }
            Cv::Trim(c, a, b) => { let (p, d) = c.ev(a + (b - a) * t); (p, d * (b - a)) }
            Cv::Comp(v) => { let i = (t.max(0.) as usize).min(v.len() - 1); let (x, y) = v[i].range().unwrap_or((0., 1.)); let (p, d) = v[i].ev(x + (y - x) * (t - i as f64).clamp(0., 1.)); (p, d * (y - x)) }
        }
    }
    /// 곡선이 꺾이거나 식이 바뀌는 자리
    fn knots(&self, a: f64, b: f64) -> Vec<f64> {
        let Some((x, y)) = self.range() else { return (1..4).map(|i| a + (b - a) * i as f64 / 4.).collect() };
        let base: Vec<f64> = match self {
            Cv::Bs(s) => { let q = s.p.saturating_sub(1).clamp(1, 4); let u: Vec<f64> = { let mut u = s.k[s.p..=s.cp.len()].to_vec(); u.dedup(); u }; u.windows(2).flat_map(|w| (0..q).map(move |i| w[0] + (w[1] - w[0]) * i as f64 / q as f64)).chain([y]).collect() }
            Cv::Poly(v) => (0..v.len()).map(|i| i as f64).collect(), Cv::Comp(v) => (0..=v.len() * 4).map(|i| i as f64 / 4.).collect(),
            Cv::Trim(c, p, q) => { let (l, h) = (p.min(*q), p.max(*q)); if h > l { let mut v: Vec<f64> = c.knots(l, h).into_iter().map(|t| (t - p) / (q - p)).collect(); v.sort_by(f64::total_cmp); v } else { vec![] } }
            _ => (0..=8).map(|i| x + (y - x) * i as f64 / 8.).collect() };
        let mut o = vec![]; let w = y - x; let e = (b - a).abs() * 1e-9;
        for k in ((a - x) / w).floor() as i64..=((b - x) / w).floor() as i64 { for t in &base { let t = t + k as f64 * w; if t > a + e && t < b - e { o.push(t) } } }
        o.sort_by(f64::total_cmp); o.dedup_by(|p, q| (*p - *q).abs() <= e); o
    }
    /// a~b를 휜 각도가 `step`을 넘지 않게 나눈 매개변수 (양 끝 포함, a < b)
    pub fn cut(&self, a: f64, b: f64, step: f64) -> Vec<f64> {
        match self { Cv::Line(..) => return vec![a, b], Cv::Circ(..) => { let n = (((b - a) / step) - 1e-6).ceil().clamp(1., 2000.) as usize; return (0..=n).map(|i| a + (b - a) * i as f64 / n as f64).collect() } _ => {} }
        let mut k = vec![a]; k.extend(self.knots(a, b)); k.push(b);
        let ang = |x: DVec3, y: DVec3| if x.length_squared() == 0. || y.length_squared() == 0. { 0. } else { x.angle_between(y) };
        // 구간마다 필요한 만큼 반으로 나눈다
        let mut v: Vec<(f64, DVec3, DVec3)> = vec![]; let e = |t: f64| { let (p, d) = self.ev(t); (t, p, d) };
        let mut st: Vec<((f64, DVec3, DVec3), (f64, DVec3, DVec3), u32)> = vec![];
        for w in k.windows(2) {
            // 꺾인 점에서 다음 구간의 접선을 쓰도록 아주 조금 안쪽에서 미분한다
            let h = (w[1] - w[0]) * 1e-6; let (mut x, mut y) = (e(w[0]), e(w[1])); x.2 = self.ev(w[0] + h).1; y.2 = self.ev(w[1] - h).1; st.push((x, y, 0));
            while let Some((x, y, d)) = st.pop() {
                let m = e((x.0 + y.0) * 0.5); let c = y.1 - x.1; let l = c.length(); let off = if l > 0. { (m.1 - x.1).cross(c).length() / l } else { m.1.distance(x.1) };
                if d < 9 && (ang(x.2, m.2) + ang(m.2, y.2) > step || off > 0.03 * l) && (l > 0. || off > 0.) && v.len() < 20_000 { st.push((m, y, d + 1)); st.push((x, m, d + 1)) } else { v.push(x); v.push(y) }
            }
        }
        // 거의 곧은 구간은 합친다
        let mut o = vec![a]; let mut acc = 0.; let mut i = 0; let mut from = v[0].1;
        while i + 1 < v.len() {
            let here = ang(v[i].2, v[i + 1].2); let kink = if i > 0 { ang(v[i - 1].2, v[i].2) } else { 0. };
            let far = if i > 0 { let c = v[i + 1].1 - from; let l = c.length(); l == 0. || (v[i].1 - from).cross(c).length() > 0.02 * l * step.min(1.) } else { false };
            if i > 0 && (acc + here + kink > step || kink > 0.05 || far) { o.push(v[i].0); from = v[i].1; acc = here } else { acc += here + kink }
            i += 2;
        }
        o.push(b); o
    }
    /// 점에 가장 가까운 매개변수
    pub fn inv(&self, p: DVec3) -> f64 {
        match self {
            Cv::Line(o, d) => (p - *o).dot(*d) / d.length_squared().max(1e-300),
            Cv::Circ(f, _) => { let q = f.loc(p); q.y.atan2(q.x).rem_euclid(TAU) }
            Cv::Ell(f, a, b) => { let q = f.loc(p); let t = (q.y / b).atan2(q.x / a); self.newton(p, t).rem_euclid(TAU) }
            Cv::Hyp(f, _, b) => (f.loc(p).y / b).asinh(),
            Cv::Par(f, k) => f.loc(p).y / (2. * k),
            _ => { let (a, b) = self.range().unwrap(); let (pa, pb) = (self.ev(a).0, self.ev(b).0); let e = 1e-7 * pa.distance(pb).max(1e-9); if p.distance(pa) <= e { return a } if p.distance(pb) <= e { return b }
                let mut k = vec![a]; k.extend(self.knots(a, b)); k.push(b); let mut c: Vec<(f64, f64)> = k.windows(2).flat_map(|w| [w[0], (w[0] + w[1]) * 0.5]).chain([b]).map(|t| (self.ev(t).0.distance_squared(p), t)).collect(); c.sort_by(|x, y| x.0.total_cmp(&y.0));
                c.iter().take(3).map(|c| { let t = self.newton(p, c.1); (self.ev(t).0.distance_squared(p), t) }).min_by(|x, y| x.0.total_cmp(&y.0)).unwrap().1 }
        }
    }
    fn newton(&self, p: DVec3, mut t: f64) -> f64 {
        let mut b = (self.ev(t).0.distance_squared(p), t); let w = self.range().map(|r| r.1 - r.0).unwrap_or(1.);
        for _ in 0..25 { let (q, d) = self.ev(t); let l = d.length_squared(); if l < 1e-300 { break } let s = ((p - q).dot(d) / l).clamp(-w * 0.1, w * 0.1); t = self.wrap(t + s); let e = self.ev(t).0.distance_squared(p); if e < b.0 { b = (e, t) } if s.abs() < 1e-13 * w { break } }
        b.1
    }
    /// 모서리: 시작점에서 끝점까지 뽑은 점. 두 끝은 꼭짓점 좌표를 그대로 써서 이웃 면과 맞춘다.
    pub fn edge(&self, a: DVec3, b: DVec3, sense: bool, step: f64) -> Vec<DVec3> {
        let (s, e) = if sense { (a, b) } else { (b, a) };
        let mut v = if let Cv::Line(..) = self { vec![s, e] } else {
            let (mut t0, mut t1) = (self.inv(s), self.inv(e)); let same = s.distance(e) <= 1e-9 * (1. + s.abs().max_element());
            if let Some(w) = self.per() { if same { t1 = t0 + w } else { while t1 <= t0 { t1 += w } while t1 - t0 > w * (1. + 1e-9) { t1 -= w } } } else if same { if let Some(r) = self.range() { (t0, t1) = r } }
            let rev = t1 < t0; if rev { std::mem::swap(&mut t0, &mut t1) }
            let mut v: Vec<DVec3> = if t1 - t0 > 1e-14 * (1. + t0.abs()) { self.cut(t0, t1, step).into_iter().map(|t| self.ev(t).0).collect() } else { vec![s, e] };
            if rev { v.reverse() } let n = v.len(); v[0] = s; v[n - 1] = e; v };
        if !sense { v.reverse() } v
    }
}

/// B-스플라인 곡면 (제어점은 u가 먼저)
#[derive(Clone, Debug)]
pub struct Bsf { pub p: usize, pub q: usize, pub nu: usize, pub nv: usize, pub cp: Vec<[f64; 4]>, pub ku: Vec<f64>, pub kv: Vec<f64>, pub size: f64, closed: [bool; 2], poles: Vec<(usize, f64, DVec3)>, grid: OnceLock<Vec<(DVec2, DVec3)>> }
impl Bsf {
    pub fn new(p: usize, q: usize, nu: usize, nv: usize, cp: Vec<[f64; 4]>, ku: Vec<f64>, kv: Vec<f64>) -> Option<Bsf> {
        let bad = |k: &[f64], n: usize, p: usize| p < 1 || p + 2 > MAXD || n < p + 1 || k.len() != n + p + 1 || k.windows(2).any(|w| w[1] < w[0]) || k[n] <= k[p] || k.iter().any(|x| !x.is_finite());
        if cp.len() != nu * nv || bad(&ku, nu, p) || bad(&kv, nv, q) || cp.iter().any(|c| c[3] <= 0. || c.iter().any(|x| !x.is_finite())) { return None }
        let pt = |i: usize, j: usize| { let c = cp[i * nv + j]; xyz(c) / c[3] };
        let (lo, hi) = (0..nu * nv).map(|i| pt(i / nv, i % nv)).fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(l, h), q| (l.min(q), h.max(q)));
        let size = (hi - lo).length().max(1e-12);
        let mut s = Bsf { p, q, nu, nv, cp, ku, kv, size, closed: [false; 2], poles: vec![], grid: OnceLock::new() };
        let [ru, rv] = s.range(); let e = 1e-6 * size; let f = |r: (f64, f64), i: usize| r.0 + (r.1 - r.0) * i as f64 / 12.;
        let same = |g: &dyn Fn(usize) -> (DVec3, DVec3)| (0..=12).all(|i| { let (a, b) = g(i); a.distance(b) < e });
        let cu = same(&|i| (s.ev(ru.0, f(rv, i)).0, s.ev(ru.1, f(rv, i)).0)); let cv = same(&|i| (s.ev(f(ru, i), rv.0).0, s.ev(f(ru, i), rv.1).0));
        let mut po = vec![]; for (ax, v) in [(0, ru.0), (0, ru.1), (1, rv.0), (1, rv.1)] { let g = |i| if ax == 0 { s.ev(v, f(rv, i)).0 } else { s.ev(f(ru, i), v).0 }; let o = g(0); if (1..=12).all(|i| g(i).distance(o) < e) { po.push((ax, v, o)) } }
        s.closed = [cu && po.iter().all(|p| p.0 != 0), cv && po.iter().all(|p| p.0 != 1)]; s.poles = po; Some(s)
    }
    pub fn range(&self) -> [(f64, f64); 2] { [(self.ku[self.p], self.ku[self.nu]), (self.kv[self.q], self.kv[self.nv])] }
    fn ev(&self, u: f64, v: f64) -> (DVec3, DVec3, DVec3) {
        let (i, j) = (span(&self.ku, self.nu, self.p, u), span(&self.kv, self.nv, self.q, v)); let ((a, da), (b, db)) = (basis(&self.ku, i, self.p, u), basis(&self.kv, j, self.q, v));
        let (mut s, mut su, mut sv) = ([0.; 4], [0.; 4], [0.; 4]);
        for x in 0..=self.p { let row = &self.cp[(i - self.p + x) * self.nv + j - self.q..]; let (mut r, mut rv) = ([0.; 4], [0.; 4]); for y in 0..=self.q { let c = &row[y]; for k in 0..4 { r[k] += c[k] * b[y]; rv[k] += c[k] * db[y] } } for k in 0..4 { s[k] += r[k] * a[x]; su[k] += r[k] * da[x]; sv[k] += rv[k] * a[x] } }
        let p = xyz(s) / s[3]; (p, (xyz(su) - p * su[3]) / s[3], (xyz(sv) - p * sv[3]) / s[3])
    }
    fn grid(&self) -> &Vec<(DVec2, DVec3)> {
        self.grid.get_or_init(|| { let (cu, cv) = { let (a, b) = (self.nu * 2, self.nv * 2); if a > b { (800, 12_000usize.div_ceil(a.min(800)).clamp(12, 80)) } else { (12_000usize.div_ceil(b.min(800)).clamp(12, 80), 800) } }; let f = |k: &[f64], p: usize, n: usize, cap: usize| { let mut u = k[p..=n].to_vec(); u.dedup(); let m = (48 / u.len()).clamp(1, 6); let mut o: Vec<f64> = u.windows(2).flat_map(|w| (0..m).map(move |i| w[0] + (w[1] - w[0]) * i as f64 / m as f64)).collect(); o.push(u[u.len() - 1]); let st = o.len().div_ceil(cap); if st > 1 { let l = o[o.len() - 1]; o = o.into_iter().step_by(st).collect(); o.push(l) } o };
            let (a, b) = (f(&self.ku, self.p, self.nu, cu), f(&self.kv, self.q, self.nv, cv)); a.iter().flat_map(|&u| b.iter().map(move |&v| (u, v))).map(|(u, v)| (DVec2::new(u, v), self.ev(u, v).0)).collect() })
    }
}

#[derive(Clone, Debug)]
pub enum Sf { Plane(Fr), Cyl(Fr, f64), /// 반지름, 반각
    Cone(Fr, f64, f64), Sph(Fr, f64), Tor(Fr, f64, f64), Bs(Box<Bsf>), /// 축 위의 점, 축 방향, 돌릴 곡선
    Rev(DVec3, DVec3, Box<Cv>), Ext(Box<Cv>, DVec3), Off(Box<Sf>, f64) }
impl Sf {
    pub fn per(&self) -> [Option<f64>; 2] {
        match self { Sf::Plane(_) => [None; 2], Sf::Cyl(..) | Sf::Cone(..) | Sf::Sph(..) => [Some(TAU), None], Sf::Tor(..) => [Some(TAU); 2], Sf::Bs(b) => { let r = b.range(); [0, 1].map(|i| b.closed[i].then_some(r[i].1 - r[i].0)) } Sf::Rev(_, _, c) => [Some(TAU), c.per()], Sf::Ext(c, _) => [c.per(), None], Sf::Off(s, _) => s.per() }
    }
    /// 매개변수가 끝나는 곳
    pub fn lim(&self) -> [Option<(f64, f64)>; 2] {
        match self { Sf::Sph(..) => [None, Some((-FRAC_PI_2, FRAC_PI_2))], Sf::Bs(b) => { let r = b.range(); [Some(r[0]), Some(r[1])] } Sf::Rev(_, _, c) => [None, c.range()], Sf::Ext(c, _) => [c.range(), None], Sf::Off(s, _) => s.lim(), _ => [None; 2] }
    }
    /// 한 점으로 모이는 곳: (고정된 매개변수, 그 값, 위치)
    pub fn poles(&self) -> Vec<(usize, f64, DVec3)> {
        match self {
            Sf::Sph(f, r) => vec![(1, -FRAC_PI_2, f.at(0., 0., -r)), (1, FRAC_PI_2, f.at(0., 0., *r))],
            Sf::Cone(f, r, a) => { let v = -r / a.tan(); if v.is_finite() { vec![(1, v, f.at(0., 0., v))] } else { vec![] } }
            Sf::Tor(f, a, b) if b > a => { let v = (-a / b).acos(); vec![(1, -v, f.at(0., 0., -b * v.sin())), (1, v, f.at(0., 0., b * v.sin()))] }
            Sf::Bs(b) => b.poles.clone(),
            Sf::Rev(o, d, c) => { let r = |p: DVec3| (p - *o).cross(*d).length(); if let Cv::Line(p, w) = &**c { let (x, y) = ((*p - *o).cross(*d), w.cross(*d)); if y.length_squared() < 1e-24 { return vec![] } let t = -x.dot(y) / y.length_squared(); let q = *p + *w * t; if r(q) < 1e-7 * w.length().max(r(*p)) { vec![(1, t, q)] } else { vec![] } }
                else if let Some((a, b)) = c.range() { let n = 64; let t = |i: f64| a + (b - a) * i / n as f64; let v: Vec<f64> = (0..=n).map(|i| r(c.ev(t(i as f64)).0)).collect(); let m = v.iter().copied().fold(0., f64::max); let mut o: Vec<(usize, f64, DVec3)> = vec![];
                    for i in 0..=n { if v[i] > 0.2 * m || (i > 0 && v[i - 1] < v[i]) || (i < n && v[i + 1] < v[i]) { continue } let (mut x, mut y) = (t((i as f64 - 1.).max(0.)), t((i as f64 + 1.).min(n as f64))); for _ in 0..70 { let (p, q) = (x + (y - x) * 0.381966, x + (y - x) * 0.618034); if r(c.ev(p).0) < r(c.ev(q).0) { y = q } else { x = p } }
                        let e = [t(i as f64), (x + y) * 0.5].into_iter().min_by(|p, q| r(c.ev(*p).0).total_cmp(&r(c.ev(*q).0))).unwrap(); let q = c.ev(e).0; if r(q) < 1e-6 * m && !o.iter().any(|w| (w.1 - e).abs() < 1e-6 * (b - a) || (c.per().is_some() && ((w.1 - e).abs() - (b - a)).abs() < 1e-6 * (b - a))) { o.push((1, e, q)) } } o } else { vec![] } }
            Sf::Off(s, _) => s.poles().into_iter().map(|(a, v, _)| { let u = s.lim()[1 - a].map(|l| (l.0 + l.1) * 0.5).unwrap_or(0.); (a, v, self.at(if a == 0 { DVec2::new(v, u) } else { DVec2::new(u, v) })) }).collect(),
            _ => vec![] }
    }
    pub fn fold(&self, mut q: DVec2) -> DVec2 { if let Sf::Bs(b) = self { let r = b.range(); for i in 0..2 { if q[i] < r[i].0 || q[i] > r[i].1 { q[i] = if b.closed[i] { r[i].0 + (q[i] - r[i].0).rem_euclid(r[i].1 - r[i].0) } else { q[i].clamp(r[i].0, r[i].1) } } } } q }
    pub fn ev(&self, q: DVec2) -> (DVec3, DVec3, DVec3) {
        let (u, v) = (q.x, q.y); let rot = |f: &Fr| { let (s, c) = u.sin_cos(); (f.x * c + f.y * s, f.y * c - f.x * s) };
        match self {
            Sf::Plane(f) => (f.at(u, v, 0.), f.x, f.y),
            Sf::Cyl(f, r) => { let (a, b) = rot(f); (f.o + a * *r + f.z * v, b * *r, f.z) }
            Sf::Cone(f, r, h) => { let (a, b) = rot(f); let k = r + v * h.tan(); (f.o + a * k + f.z * v, b * k, a * h.tan() + f.z) }
            Sf::Sph(f, r) => { let (a, b) = rot(f); let (s, c) = v.sin_cos(); (f.o + a * (r * c) + f.z * (r * s), b * (r * c), f.z * (r * c) - a * (r * s)) }
            Sf::Tor(f, r1, r) => { let (a, b) = rot(f); let (s, c) = v.sin_cos(); let k = r1 + r * c; (f.o + a * k + f.z * (r * s), b * k, f.z * (r * c) - a * (r * s)) }
            Sf::Bs(b) => { let q = self.fold(q); b.ev(q.x, q.y) }
            Sf::Rev(o, d, c) => { let (p, t) = c.ev(c.wrap(v)); let (s, k) = u.sin_cos(); let r = |x: DVec3| { let a = *d * x.dot(*d); let y = x - a; a + y * k + d.cross(y) * s }; let w = r(p - *o); (*o + w, d.cross(w), r(t)) }
            Sf::Ext(c, d) => { let (p, t) = c.ev(c.wrap(u)); (p + *d * v, t, *d) }
            Sf::Off(s, d) => { let (p, a, b) = s.ev(q); (p + s.normal(q) * *d, a, b) }
        }
    }
    pub fn at(&self, q: DVec2) -> DVec3 { self.ev(q).0 }
    pub fn normal(&self, q: DVec2) -> DVec3 {
        match self { Sf::Plane(f) => return f.z, Sf::Sph(f, r) => return (self.at(q) - f.o).normalize_or(f.z) * r.signum(), Sf::Cyl(f, r) => { let (s, c) = q.x.sin_cos(); return (f.x * c + f.y * s) * r.signum() } Sf::Tor(f, _, r) => { let ((s, c), (t, k)) = (q.x.sin_cos(), q.y.sin_cos()); return ((f.x * c + f.y * s) * k + f.z * t) * r.signum() } Sf::Off(s, _) => return s.normal(q), _ => {} }
        let (_, a, b) = self.ev(q); let n = a.cross(b); if n.length_squared() > 1e-16 * a.length_squared() * b.length_squared() && n.length_squared() > 1e-280 { return n.normalize() }
        // 뾰족한 곳에서는 조금 안쪽의 방향을 쓴다
        let l = self.lim(); let mut m = q; for i in 0..2 { if let Some((x, y)) = l[i] { m[i] += ((x + y) * 0.5 - q[i]).clamp(-1., 1.) * 1e-3 * (y - x) } } if let Sf::Cone(_, r, h) = self { let e = (r.abs() + 1.) * 1e-4; m.y += if r + q.y * h.tan() >= 0. { e * h.tan().signum() } else { -e * h.tan().signum() } } else if m == q { m += DVec2::splat(1e-4) }
        let (_, a, b) = self.ev(m); a.cross(b).normalize_or(DVec3::Z)
    }
    /// 공간의 점에 해당하는 매개변수
    pub fn inv(&self, p: DVec3, hint: Option<DVec2>) -> DVec2 {
        match self {
            Sf::Plane(f) => f.loc(p).truncate(),
            Sf::Cyl(f, r) => { let q = f.loc(p) * DVec3::new(r.signum(), r.signum(), 1.); DVec2::new(q.y.atan2(q.x), q.z) }
            Sf::Cone(f, r, h) => { let q = f.loc(p); let s = if r + q.z * h.tan() < 0. { -1. } else { 1. }; DVec2::new((q.y * s).atan2(q.x * s), q.z) }
            Sf::Sph(f, _) => { let q = f.loc(p); DVec2::new(q.y.atan2(q.x), q.z.atan2(q.x.hypot(q.y))) }
            Sf::Tor(f, r1, r) => { let q = f.loc(p); let k = q.x.hypot(q.y); DVec2::new(q.y.atan2(q.x), (q.z * r.signum()).atan2((k - r1) * r.signum())) }
            Sf::Rev(o, d, c) => {
                let g = |x: DVec3| { let w = x - *o; let h = w.dot(*d); DVec2::new((w - *d * h).length(), h) }; let t = g(p);
                let v = if let Cv::Line(a, w) = &**c { let r0 = g(*a); let h = w.dot(*d); if h.abs() > 1e-9 * w.length() { (t.y - r0.y) / h } else { let (x, y) = { let e = |k: f64| (g(*a + *w * k).x - t.x).abs(); let k = (t.x * t.x - (*a - *o - *d * r0.y).cross(w.normalize()).length_squared()).max(0.).sqrt() / w.length(); let m = -(*a - *o).dot(*w) / w.length_squared(); (if e(m + k) <= e(m - k) { m + k } else { m - k }, 0.) }; x + y } }
                else { let (a, b) = c.range().unwrap_or((-1e3, 1e3)); let mut k = vec![a]; k.extend(c.knots(a, b)); k.push(b); let f = |v: f64| g(c.ev(c.wrap(v)).0).distance_squared(t); let mut s: Vec<(f64, f64)> = k.windows(2).flat_map(|w| (0..4).map(|i| w[0] + (w[1] - w[0]) * i as f64 / 4.).collect::<Vec<_>>()).chain([b]).map(|v| (f(v), v)).collect(); let near = hint.map(|h| h.y); s.sort_by(|x, y| x.0.total_cmp(&y.0)); let h = (b - a) / (s.len() as f64);
                    let mut best = (f64::MAX, a); for (_, v0) in s.into_iter().take(3) { let (mut l, mut r) = (v0 - h * 4., v0 + h * 4.); if c.per().is_none() { l = l.max(a); r = r.min(b) } for _ in 0..60 { let (x, y) = (l + (r - l) * 0.381966, l + (r - l) * 0.618034); if f(x) < f(y) { r = y } else { l = x } } let v = (l + r) * 0.5; let e = [v, v0].into_iter().map(|v| (f(v), v)).min_by(|x, y| x.0.total_cmp(&y.0)).unwrap(); let tie = (e.0 - best.0).abs() <= 1e-14 * (1. + t.length_squared()) && near.is_some_and(|n| (e.1 - n).abs() < (best.1 - n).abs()); if e.0 < best.0 - 1e-14 * (1. + t.length_squared()) || tie { best = e } } best.1 };
                let q = c.ev(c.wrap(v)).0; let e = |x: DVec3| { let w = x - *o; w - *d * w.dot(*d) }; let (a, b) = (e(q), e(p)); DVec2::new(d.dot(a.cross(b)).atan2(a.dot(b)), v) }
            Sf::Ext(c, d) => { let n = d.normalize_or(DVec3::Z); let fl = |x: DVec3| x - n * x.dot(n);
                let u = match &**c { Cv::Line(a, w) => { let (x, y) = (fl(p - *a), fl(*w)); x.dot(y) / y.length_squared().max(1e-300) }
                    _ => { let (a, b) = c.range().unwrap_or((-1e3, 1e3)); let mut k = vec![a]; k.extend(c.knots(a, b)); k.push(b); let t = fl(p); let f = |u: f64| fl(c.ev(c.wrap(u)).0).distance_squared(t); let mut s: Vec<(f64, f64)> = k.windows(2).flat_map(|w| (0..4).map(|i| w[0] + (w[1] - w[0]) * i as f64 / 4.).collect::<Vec<_>>()).chain([b]).map(|v| (f(v), v)).collect(); s.sort_by(|x, y| x.0.total_cmp(&y.0));
                        let mut best = s[0]; for (_, mut u) in s.into_iter().take(3) { for _ in 0..20 { let (q, w) = c.ev(c.wrap(u)); let (r, w) = (t - fl(q), fl(w)); let l = w.length_squared(); if l < 1e-300 { break } let st = (r.dot(w) / l).clamp(-(b - a) * 0.1, (b - a) * 0.1); u = c.wrap(u + st); if st.abs() < 1e-13 * (b - a) { break } } let e = f(u); if e < best.0 { best = (e, u) } } best.1 } };
                DVec2::new(u, (p - c.ev(c.wrap(u)).0).dot(*d) / d.length_squared().max(1e-300)) }
            Sf::Off(s, d) => {
                let ok = 1e-8 * d * d; let mut best = (f64::MAX, DVec2::ZERO); if let Some(h) = hint { best = self.fit(p, h); if best.0 < ok { return best.1 } }
                let mut q = s.inv(p, hint); for _ in 0..4 { let e = self.fit(p, q); if e.0 < best.0 { best = e } if best.0 < ok { return best.1 } q = s.inv(p - s.normal(q) * *d, Some(q)) }
                for g in [-1., 1.] { let e = self.fit(p, s.inv(p + s.normal(best.1) * (g * d), None)); if e.0 < best.0 { best = e } } best.1 }
            Sf::Bs(b) => {
                let ok = 1e-10 * b.size * b.size; let mut best = (f64::MAX, DVec2::ZERO); if let Some(h) = hint { best = self.newton(p, h); if best.0 < ok { return best.1 } }
                let g = b.grid(); let mut c: Vec<(f64, DVec2)> = vec![]; for (q, x) in g { let e = x.distance_squared(p); if c.len() < 6 || e < c[c.len() - 1].0 { let i = c.partition_point(|y| y.0 < e); c.insert(i, (e, *q)); c.truncate(6) } }
                for (_, q) in c { let e = self.newton(p, q); if e.0 < best.0 * 0.25 || (e.0 < best.0 && best.0 > ok) { best = e } if best.0 < ok { break } } best.1 }
        }
    }
    /// 띄운 곡면에서 점에 가장 가까운 자리 (차분으로 기울기를 구한다)
    fn fit(&self, p: DVec3, q: DVec2) -> (f64, DVec2) {
        let l = self.lim(); let per = self.per(); let w = DVec2::new(l[0].map(|l| l.1 - l.0).or(per[0]).unwrap_or(1.), l[1].map(|l| l.1 - l.0).or(per[1]).unwrap_or(1.)); let lock = |mut q: DVec2| { for i in 0..2 { if let (Some((a, b)), None) = (l[i], per[i]) { q[i] = q[i].clamp(a, b) } } q };
        let mut q = lock(q); let mut e = self.at(q).distance_squared(p); let mut lam = 1e-6;
        for _ in 0..40 { let h = w * 1e-6; let g = |i: usize| { let mut a = q; let mut b = q; a[i] -= h[i]; b[i] += h[i]; let (a, b) = (lock(a), lock(b)); (self.at(b) - self.at(a)) / (b[i] - a[i]) }; let (a, b) = (g(0), g(1)); let r = p - self.at(q); let (aa, bb, ab) = (a.length_squared() * (1. + lam) + 1e-300, b.length_squared() * (1. + lam) + 1e-300, a.dot(b)); let det = aa * bb - ab * ab; if det <= 0. || !det.is_finite() { break }
            let (x, y) = (r.dot(a), r.dot(b)); let st = DVec2::new((x * bb - y * ab) / det, (y * aa - x * ab) / det).clamp(-w * 0.1, w * 0.1); let n = lock(q + st); let f = self.at(n).distance_squared(p); if f < e { let done = (n - q).abs().cmple(w * 1e-12).all(); q = n; e = f; lam *= 0.2; if done { break } } else { if st.abs().cmple(w * 1e-11).all() { break } lam = (lam * 10.).max(1e-6); if lam > 1e8 { break } } }
        (e, q)
    }
    fn newton(&self, p: DVec3, q: DVec2) -> (f64, DVec2) {
        let Sf::Bs(b) = self else { return (0., q) }; let r = b.range(); let w = DVec2::new(r[0].1 - r[0].0, r[1].1 - r[1].0); let mut q = self.fold(q); let mut c = b.ev(q.x, q.y); let mut e = c.0.distance_squared(p); let mut lam = 0.;
        for _ in 0..30 {
            let d = p - c.0; let (a, h, g) = (c.1.length_squared(), c.2.length_squared(), c.1.dot(c.2)); let (x, y) = (d.dot(c.1), d.dot(c.2)); let (a2, h2) = (a * (1. + lam) + 1e-300, h * (1. + lam) + 1e-300); let det = a2 * h2 - g * g;
            let mut s = if det > 1e-14 * a2 * h2 { DVec2::new((x * h2 - y * g) / det, (y * a2 - x * g) / det) } else { DVec2::new(x / a2, y / h2) * 0.5 }; s = s.clamp(-w * 0.2, w * 0.2);
            let n = self.fold(q + s); let c2 = b.ev(n.x, n.y); let e2 = c2.0.distance_squared(p); if e2 <= e { let small = (n - q).abs().cmple(w * 1e-12).all(); q = n; c = c2; e = e2; lam *= 0.2; if small || lam < 1e-9 { lam = 0. } if small || e < 1e-24 * b.size * b.size { break } } else { if s.abs().cmple(w * 1e-12).all() { break } lam = if lam == 0. { 1e-2 } else { lam * 8. }; if lam > 1e8 { break } }
        }
        (e, q)
    }
    pub fn exact(&self) -> Surf {
        match self { Sf::Plane(f) => Surf::Plane { o: f.o, n: f.z }, Sf::Cyl(f, r) => Surf::Cyl { o: f.o, d: f.z, r: r.abs() }, Sf::Sph(f, r) => Surf::Sphere { o: f.o, r: r.abs() }, Sf::Cone(f, r, a) => Surf::Cone { o: f.o, d: f.z, r: *r, half: *a }, Sf::Tor(f, a, b) => Surf::Torus { o: f.o, d: f.z, r1: *a, r2: b.abs() }, _ => Surf::Other }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn patch() -> Bsf { let mut cp = vec![]; for i in 0..5 { for j in 0..4 { let w = 1. + 0.3 * ((i + j) % 2) as f64; cp.push([i as f64 * 3. * w, j as f64 * 2. * w, ((i * 7 + j * 3) % 4) as f64 * 0.8 * w, w]) } } Bsf::new(3, 2, 5, 4, cp, vec![0., 0., 0., 0., 0.4, 1., 1., 1., 1.], vec![0., 0., 0., 0.5, 1., 1., 1.]).unwrap() }
    /// 미분을 차분과 비교하고, 점에서 매개변수를 되찾는지 확인
    #[test] fn nurbs() {
        let s = Sf::Bs(Box::new(patch())); let h = 1e-6;
        for i in 0..20 { for j in 0..20 { let q = DVec2::new(0.02 + i as f64 * 0.05, 0.02 + j as f64 * 0.05); let (p, a, b) = s.ev(q); let d = |e: DVec2| (s.at(q + e) - s.at(q - e)) / (2. * h); assert!((a - d(DVec2::new(h, 0.))).length() < 1e-4 * a.length()); assert!((b - d(DVec2::new(0., h))).length() < 1e-4 * b.length()); assert!(s.at(s.inv(p, None)).distance(p) < 1e-5, "{q}") } }
    }
    #[test] fn analytic() {
        let f = Fr::new(DVec3::new(3., -2., 5.), Some(DVec3::new(1., 2., 3.)), Some(DVec3::new(0., 1., 0.2)));
        let prof = Cv::Bs(Bs::new(2, vec![[5., 0., 0., 1.], [7., 0., 2., 1.], [4., 0., 5., 1.]], vec![0., 0., 0., 1., 1., 1.]).unwrap());
        for s in [Sf::Plane(f), Sf::Cyl(f, 4.), Sf::Cone(f, 4., 0.4), Sf::Sph(f, 4.), Sf::Tor(f, 9., 2.), Sf::Rev(DVec3::ZERO, DVec3::Z, Box::new(prof.clone())), Sf::Ext(Box::new(prof.clone()), DVec3::new(0., 2., 0.)), Sf::Off(Box::new(Sf::Sph(f, 4.)), 1.)] {
            for i in 0..12 { for j in 1..8 { let q = DVec2::new(if matches!(s, Sf::Ext(..)) { i as f64 / 13. + 0.04 } else { i as f64 * 0.5 - 3. }, j as f64 * 0.12); let (p, a, b) = s.ev(q); assert!(s.at(s.inv(p, None)).distance(p) < 1e-6, "{s:?} {q}"); let n = s.normal(q); assert!(n.dot(a.cross(b).normalize()) > 0.999, "{s:?} {q}"); let h = 1e-6; if !matches!(s, Sf::Off(..)) { assert!((a - (s.at(q + DVec2::new(h, 0.)) - s.at(q - DVec2::new(h, 0.))) / (2. * h)).length() < 1e-4 * a.length()); assert!((b - (s.at(q + DVec2::new(0., h)) - s.at(q - DVec2::new(0., h))) / (2. * h)).length() < 1e-4 * b.length()) } } }
        }
    }
    /// 뽑은 점들이 곡선에서 벗어나는 정도와 끝점
    #[test] fn curves() {
        let f = Fr::new(DVec3::ZERO, None, None); let c = Cv::Circ(f, 10.); let v = c.edge(DVec3::new(10., 0., 0.), DVec3::new(0., 10., 0.), true, PI / 18.); assert_eq!(v.len(), 10); let v = c.edge(DVec3::new(10., 0., 0.), DVec3::new(0., 10., 0.), false, PI / 18.); assert_eq!(v.len(), 28); assert!(v[1].y < 0.);
        let v = c.edge(DVec3::new(10., 0., 0.), DVec3::new(10., 0., 0.), true, PI / 18.); assert_eq!(v.len(), 37); let l: f64 = v.windows(2).map(|w| w[0].distance(w[1])).sum(); assert!((l / (20. * PI) - 1.).abs() < 0.002);
        let b = Cv::Bs(Bs::new(3, vec![[0., 0., 0., 1.], [0., 10., 0., 1.], [10., 10., 0., 1.], [10., 0., 0., 1.]], vec![0., 0., 0., 0., 1., 1., 1., 1.]).unwrap()); let v = b.edge(DVec3::ZERO, DVec3::new(10., 0., 0.), true, PI / 18.); assert!(v.len() > 15 && v.len() < 60, "{}", v.len());
    }
}
