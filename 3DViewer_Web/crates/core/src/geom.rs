//! 광선 검사, 외곽선 추출, 단면 곡선, 면적·부피 같은 형상 계산.
use crate::scene::Mesh;
use glam::{DVec3, Vec3};
use std::collections::HashMap;

#[derive(Clone, Copy)] struct Bn { a: Vec3, b: Vec3, /// 잎이면 시작 번호, 가지면 오른쪽 자식
    i: u32, n: u32 }
pub struct Bvh { nodes: Vec<Bn>, order: Vec<u32> }
#[derive(Clone, Copy, Debug)] pub struct Hit { pub t: f32, pub tri: u32, pub n: Vec3 }
impl Bvh {
    pub fn build(m: &Mesh) -> Bvh {
        let n = m.tris.len(); let bb: Vec<(Vec3, Vec3)> = (0..n).map(|i| { let [a, b, c] = m.tri(i); (a.min(b).min(c), a.max(b).max(c)) }).collect(); let mut order: Vec<u32> = (0..n as u32).collect(); let mut nodes = Vec::with_capacity(n / 3 + 1); if n == 0 { return Bvh { nodes, order } }
        nodes.push(Bn { a: Vec3::ZERO, b: Vec3::ZERO, i: 0, n: 0 }); let mut st = vec![(0usize, 0usize, n)];
        while let Some((ni, s, e)) = st.pop() { let (mut a, mut b, mut ca, mut cb) = (Vec3::INFINITY, Vec3::NEG_INFINITY, Vec3::INFINITY, Vec3::NEG_INFINITY); for &t in &order[s..e] { let x = bb[t as usize]; a = a.min(x.0); b = b.max(x.1); let c = x.0 + x.1; ca = ca.min(c); cb = cb.max(c) }
            let d = cb - ca; let ax = if d.x >= d.y && d.x >= d.z { 0 } else if d.y >= d.z { 1 } else { 2 }; let cnt = e - s;
            if cnt <= 6 || !(d[ax] > 0.) { nodes[ni] = Bn { a, b, i: s as u32, n: cnt as u32 }; continue }
            // 16칸으로 나눠 비용이 가장 작은 곳에서 자른다
            const K: usize = 16; let f = K as f32 / d[ax] * 0.9999; let bin = |t: u32| { let x = bb[t as usize]; (((x.0[ax] + x.1[ax] - ca[ax]) * f) as usize).min(K - 1) }; let mut bn = [(0usize, Vec3::INFINITY, Vec3::NEG_INFINITY); K]; for &t in &order[s..e] { let k = bin(t); let x = bb[t as usize]; bn[k].0 += 1; bn[k].1 = bn[k].1.min(x.0); bn[k].2 = bn[k].2.max(x.1) }
            let area = |a: Vec3, b: Vec3| { let d = (b - a).max(Vec3::ZERO); d.x * d.y + d.y * d.z + d.z * d.x }; let mut r = [0f32; K]; let (mut c, mut x, mut y) = (0, Vec3::INFINITY, Vec3::NEG_INFINITY); for k in (1..K).rev() { c += bn[k].0; x = x.min(bn[k].1); y = y.max(bn[k].2); r[k] = c as f32 * area(x, y) }
            let (mut c, mut x, mut y) = (0, Vec3::INFINITY, Vec3::NEG_INFINITY); let mut best = (f32::MAX, 0); for k in 0..K - 1 { c += bn[k].0; x = x.min(bn[k].1); y = y.max(bn[k].2); if c > 0 && c < cnt { let v = c as f32 * area(x, y) + r[k + 1]; if v < best.0 { best = (v, k) } } }
            let mut mid = s; if best.0 < f32::MAX { let mut j = e; while mid < j { if bin(order[mid]) <= best.1 { mid += 1 } else { j -= 1; order.swap(mid, j) } } } if mid == s || mid == e { mid = (s + e) / 2; order[s..e].select_nth_unstable_by(cnt / 2, |&p, &q| { let c = |t: u32| bb[t as usize].0[ax] + bb[t as usize].1[ax]; c(p).total_cmp(&c(q)) }); }
            let l = nodes.len(); nodes[ni] = Bn { a, b, i: l as u32, n: 0 }; nodes.push(Bn { a, b, i: 0, n: 0 }); nodes.push(Bn { a, b, i: 0, n: 0 }); st.push((l, s, mid)); st.push((l + 1, mid, e)); }
        Bvh { nodes, order }
    }
    /// 가장 가까운 삼각형. `ok`가 거짓인 교점(잘려 나간 부분 등)은 건너뛴다.
    pub fn ray(&self, m: &Mesh, o: Vec3, d: Vec3, tmin: f32, tmax: f32, ok: impl Fn(f32) -> bool) -> Option<Hit> {
        if self.nodes.is_empty() { return None } let inv = d.recip(); let mut best = tmax; let mut hit = None; let bx = |n: &Bn, best: f32| { let (x, y) = ((n.a - o) * inv, (n.b - o) * inv); let (l, h) = (x.min(y), x.max(y)); let (a, b) = (l.x.max(l.y).max(l.z).max(tmin), h.x.min(h.y).min(h.z).min(best)); if a <= b * 1.0000004 { Some(a) } else { None } };
        let mut st = Vec::with_capacity(64); st.push(0u32);
        while let Some(i) = st.pop() { let n = self.nodes[i as usize]; if bx(&n, best).is_none() { continue }
            if n.n > 0 { for &t in &self.order[n.i as usize..(n.i + n.n) as usize] { let [a, b, c] = m.tri(t as usize); let (e1, e2) = (b - a, c - a); let p = d.cross(e2); let det = e1.dot(p); if det == 0. { continue } let q = 1. / det; let s = o - a; let u = s.dot(p) * q; if !(-1e-6..=1.000001).contains(&u) { continue } let r = s.cross(e1); let v = d.dot(r) * q; if v < -1e-6 || u + v > 1.000001 { continue } let x = e2.dot(r) * q; if x > tmin && x < best && ok(x) { best = x; hit = Some(Hit { t: x, tri: t, n: e1.cross(e2).normalize_or_zero() }) } } }
            else { let (l, r) = (n.i, n.i + 1); match (bx(&self.nodes[l as usize], best), bx(&self.nodes[r as usize], best)) { (Some(a), Some(b)) => if a < b { st.push(r); st.push(l) } else { st.push(l); st.push(r) }, (Some(_), None) => st.push(l), (None, Some(_)) => st.push(r), _ => {} } } }
        hit
    }
    /// 상자와 겹치는 삼각형 후보
    pub fn overlap(&self, f: impl Fn(Vec3, Vec3) -> bool, mut each: impl FnMut(u32)) { if self.nodes.is_empty() { return } let mut st = vec![0u32]; while let Some(i) = st.pop() { let n = self.nodes[i as usize]; if !f(n.a, n.b) { continue } if n.n > 0 { for &t in &self.order[n.i as usize..(n.i + n.n) as usize] { each(t) } } else { st.push(n.i); st.push(n.i + 1) } } }
    pub fn nodes_len(&self) -> usize { self.nodes.len() }
    /// 두 BVH를 함께 내려가며 겹칠 수 있는 삼각형 쌍을 찾는다. `xf`는 다른 쪽 상자를 이쪽 좌표로 옮긴다. each가 참이면 멈춘다.
    pub fn pairs(&self, o: &Bvh, xf: impl Fn(Vec3, Vec3) -> (Vec3, Vec3), mut each: impl FnMut(u32, u32) -> bool) {
        if self.nodes.is_empty() || o.nodes.is_empty() { return } let ob: Vec<(Vec3, Vec3)> = o.nodes.iter().map(|n| xf(n.a, n.b)).collect(); let mut st = vec![(0u32, 0u32)];
        while let Some((i, j)) = st.pop() { let (a, b) = (self.nodes[i as usize], o.nodes[j as usize]); let bb = ob[j as usize]; if a.a.cmpgt(bb.1).any() || bb.0.cmpgt(a.b).any() { continue }
            match (a.n > 0, b.n > 0) { (true, true) => for &t in &self.order[a.i as usize..(a.i + a.n) as usize] { for &u in &o.order[b.i as usize..(b.i + b.n) as usize] { if each(t, u) { return } } }, (true, false) => { st.push((i, b.i)); st.push((i, b.i + 1)) } (false, true) => { st.push((a.i, j)); st.push((a.i + 1, j)) } _ => { let (sa, sb) = ((a.b - a.a).length_squared(), (bb.1 - bb.0).length_squared()); if sa > sb { st.push((a.i, j)); st.push((a.i + 1, j)) } else { st.push((i, b.i)); st.push((i, b.i + 1)) } } } }
    }
}

/// 같은 좌표의 점을 하나로 묶은 번호
pub fn weld(pos: &[Vec3]) -> Vec<u32> { #[derive(Default)] struct H(u64); impl std::hash::Hasher for H { fn finish(&self) -> u64 { self.0 ^ self.0 >> 29 } fn write(&mut self, b: &[u8]) { for x in b { self.0 = (self.0 ^ *x as u64).wrapping_mul(0x100000001b3) } } fn write_u32(&mut self, v: u32) { self.0 = (self.0 ^ v as u64).wrapping_mul(0x9E3779B97F4A7C15).rotate_left(23) } }
    let mut h: HashMap<[u32; 3], u32, std::hash::BuildHasherDefault<H>> = HashMap::with_capacity_and_hasher(pos.len(), Default::default()); pos.iter().enumerate().map(|(i, p)| *h.entry([(p.x + 0.).to_bits(), (p.y + 0.).to_bits(), (p.z + 0.).to_bits()]).or_insert(i as u32)).collect() }
#[derive(Clone, Copy, Debug)] pub struct Edge { pub a: u32, pub b: u32, pub n0: Vec3, pub n1: Vec3, /// 꺾인 모서리나 열린 경계
    pub sharp: bool, pub t0: u32, pub t1: u32 }
pub fn edges(m: &Mesh, crease_deg: f32) -> Vec<Edge> {
    let w = weld(&m.pos); let mut e: Vec<(u64, u32)> = Vec::with_capacity(m.tris.len() * 3); for i in 0..m.tris.len() { let t = m.tri_p(i).map(|p| w[p as usize]); for k in 0..3 { let (a, b) = (t[k], t[(k + 1) % 3]); if a != b { e.push(((a.min(b) as u64) << 32 | a.max(b) as u64, i as u32)) } } }
    e.sort_unstable(); let fnm = |t: u32| { let [a, b, c] = m.tri(t as usize); (b - a).cross(c - a).normalize_or_zero() }; let c = crease_deg.to_radians().cos(); let mut out = Vec::with_capacity(e.len() / 2); let mut i = 0;
    while i < e.len() { let mut j = i + 1; while j < e.len() && e[j].0 == e[i].0 { j += 1 } let n0 = fnm(e[i].1); let (n1, sharp) = if j == i + 1 { (n0, true) } else { let mut n1 = fnm(e[i + 1].1); if n0 == Vec3::ZERO || n1 == Vec3::ZERO { n1 = n0 } (n1, j > i + 2 || n0.dot(n1) < c) }; out.push(Edge { a: (e[i].0 >> 32) as u32, b: e[i].0 as u32, n0, n1, sharp, t0: e[i].1, t1: if j > i + 1 { e[i + 1].1 } else { u32::MAX } }); i = j } out }
/// 평면(n·p = d)과 메시가 만나는 선분. 좌표는 메시 기준.
pub fn section(m: &Mesh, bvh: Option<&Bvh>, n: Vec3, d: f32, out: &mut Vec<[Vec3; 2]>) {
    let mut one = |i: u32| { let t = m.tri(i as usize); let s = t.map(|p| n.dot(p) - d); if (s[0] > 0. && s[1] > 0. && s[2] > 0.) || (s[0] < 0. && s[1] < 0. && s[2] < 0.) { return } let mut q = [Vec3::ZERO; 2]; let mut k = 0; for a in 0..3 { let b = (a + 1) % 3; if (s[a] >= 0.) != (s[b] >= 0.) && k < 2 { q[k] = t[a] + (t[b] - t[a]) * (s[a] / (s[a] - s[b])); k += 1 } } if k == 2 && q[0] != q[1] { if (t[1] - t[0]).cross(t[2] - t[0]).cross(q[1] - q[0]).dot(n) < 0. { q.swap(0, 1) } out.push(q) } };
    match bvh { Some(b) => b.overlap(|a, b| { let c = (a + b) * 0.5; let h = (b - a) * 0.5; (n.dot(c) - d).abs() <= n.abs().dot(h) * 1.0001 + f32::EPSILON }, |t| one(t)), None => for i in 0..m.tris.len() { one(i as u32) } } }
#[derive(Clone, Copy, Debug, Default)] pub struct Mass { pub area: f64, pub volume: f64, pub center: DVec3, pub closed: bool }
/// 월드 변환을 적용한 표면적·부피·무게중심. 부피는 닫힌 형상일 때만 뜻이 있다.
pub fn mass(m: &Mesh, x: &glam::DMat4) -> Mass { let w = weld(&m.pos); let p: Vec<DVec3> = m.pos.iter().map(|p| x.transform_point3(p.as_dvec3())).collect(); let o = p.first().copied().unwrap_or(DVec3::ZERO); let mut r = Mass::default(); let mut c = DVec3::ZERO; let mut e: Vec<(u64, i8)> = Vec::with_capacity(m.tris.len() * 3);
    for i in 0..m.tris.len() { let ix = m.tri_p(i); let t = ix.map(|k| p[k as usize] - o); let cr = (t[1] - t[0]).cross(t[2] - t[0]); r.area += cr.length() * 0.5; let v = t[0].dot(t[1].cross(t[2])) / 6.; r.volume += v; c += (t[0] + t[1] + t[2]) * v * 0.25; for k in 0..3 { let (a, b) = (w[ix[k] as usize], w[ix[(k + 1) % 3] as usize]); if a != b { e.push(((a.min(b) as u64) << 32 | a.max(b) as u64, if a < b { 1 } else { -1 })) } } }
    r.center = if r.volume.abs() > 1e-300 { o + c / r.volume } else { let b = p.iter().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |a, q| (a.0.min(*q), a.1.max(*q))); (b.0 + b.1) * 0.5 }; e.sort_unstable(); r.closed = !e.is_empty() && e.chunk_by(|a, b| a.0 == b.0).all(|g| g.iter().map(|x| x.1 as i32).sum::<i32>() == 0); r.volume = r.volume.abs(); r }
/// 격자로 점을 묶어 삼각형 수를 줄인다(움직일 때 쓰는 간략 형상).
pub fn simplify(m: &Mesh, target: usize) -> Vec<[u32; 3]> { if m.tris.len() <= target { return m.tris.clone() } let Some((a, b)) = m.bbox() else { return vec![] }; let d = (b - a).max(Vec3::splat(1e-20)); let sz = d.max_element(); let mut lo = 16f32; let mut hi = 1024f32; let mut best = vec![];
    for _ in 0..5 { let g = (lo * hi).sqrt(); let q = |p: Vec3| { let k = ((p - a) / sz * g).as_uvec3(); (k.x as u64) << 40 | (k.y as u64) << 20 | k.z as u64 }; let mut rep: HashMap<u64, u32> = HashMap::new(); let vr: Vec<u64> = m.verts.iter().map(|v| { let nq = { let x = v.n; (if x.x.abs() >= x.y.abs() && x.x.abs() >= x.z.abs() { 0 } else if x.y.abs() >= x.z.abs() { 2 } else { 4 }) as u64 }; q(m.pos[v.p as usize]) | nq << 60 }).collect(); for (i, k) in vr.iter().enumerate() { rep.entry(*k).or_insert(i as u32); }
        let mut o: Vec<[u32; 3]> = vec![]; for t in &m.tris { let c = t.map(|i| vr[i as usize] & ((1 << 60) - 1)); if c[0] != c[1] && c[1] != c[2] && c[0] != c[2] { o.push(t.map(|i| rep[&vr[i as usize]])) } } o.sort_unstable(); o.dedup(); if o.len() > target { hi = g } else { lo = g; best = o } } best }
/// 측정용 이웃 정보
pub struct Topo { pub sharp: Vec<[u32; 2]>, /// 매끄럽게 이어진 이웃 삼각형(없으면 MAX)
    pub adj: Vec<[u32; 3]>, pub at: HashMap<u32, Vec<u32>> }
pub fn topo(m: &Mesh, es: &[Edge]) -> Topo { let mut adj = vec![[u32::MAX; 3]; m.tris.len()]; let mut sharp = vec![]; let mut at: HashMap<u32, Vec<u32>> = HashMap::new(); for e in es { if e.sharp { let i = sharp.len() as u32; sharp.push([e.a, e.b]); at.entry(e.a).or_default().push(i); at.entry(e.b).or_default().push(i); } else if e.t1 != u32::MAX { for (a, b) in [(e.t0, e.t1), (e.t1, e.t0)] { if let Some(s) = adj[a as usize].iter_mut().find(|x| **x == u32::MAX) { *s = b } } } } Topo { sharp, adj, at } }
/// 면까지 가장 가까운 거리(최대 `max`)
impl Bvh { pub fn near(&self, m: &Mesh, p: Vec3, max: f32) -> f32 { if self.nodes.is_empty() { return max } let bd = |i: u32| { let n = &self.nodes[i as usize]; (n.a - p).max(p - n.b).max(Vec3::ZERO).length_squared() }; let mut best = max * max; let mut st = [(0u32, 0f32); 96]; let mut k = 1; st[0] = (0, bd(0));
    while k > 0 { k -= 1; let (i, d) = st[k]; if d >= best { continue } let n = self.nodes[i as usize]; if n.n > 0 { for &t in &self.order[n.i as usize..(n.i + n.n) as usize] { best = best.min(pt_tri(p, &m.tri(t as usize))) } } else { let (x, y) = ((n.i, bd(n.i)), (n.i + 1, bd(n.i + 1))); let (f, g) = if x.1 < y.1 { (x, y) } else { (y, x) }; if k + 2 <= 96 { st[k] = g; st[k + 1] = f; k += 2 } } } best.sqrt() } }
/// 점과 삼각형 사이 거리의 제곱
pub fn pt_tri(p: Vec3, t: &[Vec3; 3]) -> f32 { let [a, b, c] = *t; let (ab, ac, ap) = (b - a, c - a, p - a); let (d1, d2) = (ab.dot(ap), ac.dot(ap)); let q = if d1 <= 0. && d2 <= 0. { a } else { let bp = p - b; let (d3, d4) = (ab.dot(bp), ac.dot(bp)); let cp = p - c; let (d5, d6) = (ab.dot(cp), ac.dot(cp)); let (va, vb, vc) = (d3 * d6 - d5 * d4, d5 * d2 - d1 * d6, d1 * d4 - d3 * d2); if d3 >= 0. && d4 <= d3 { b } else if vc <= 0. && d1 >= 0. && d3 <= 0. { a + ab * (d1 / (d1 - d3).max(1e-30)) } else if d6 >= 0. && d5 <= d6 { c } else if vb <= 0. && d2 >= 0. && d6 <= 0. { a + ac * (d2 / (d2 - d6).max(1e-30)) } else if va <= 0. && d4 - d3 >= 0. && d5 - d6 >= 0. { b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)).max(1e-30)) } else { let k = 1. / (va + vb + vc); a + ab * (vb * k) + ac * (vc * k) } }; (p - q).length_squared() }
