//! U3D(ECMA-363) 해독기.
use crate::scene::*;
use glam::{DMat4, Quat, Vec2, Vec3, Vec4};
use std::collections::HashMap;

const ST: u32 = 0x400; const MAXR: u32 = 0x400 + 0x3FFF;
/// 압축 문맥 번호. 규격의 이름 하나가 번호 하나다.
#[allow(non_upper_case_globals, dead_code)]
mod c { macro_rules! ids { ($($n:ident),*) => { ids!(@ 1u32; $($n),*); }; (@ $v:expr; $h:ident $(, $t:ident)*) => { pub const $h: u32 = $v; ids!(@ $v + 1; $($t),*); }; (@ $v:expr;) => {}; }
    ids!(Shading, Zero, DiffCnt, DiffSign, ColR, ColG, ColB, ColA, SpecCnt, SpecSign, TcCnt, TcSign, TcU, TcV, TcS, TcT, FaceCnt, Ornt, ThirdType, Local3, StayMove0, StayMove1, StayMove2, StayMove3, StayMove4, DKeep, DType, DNew, DLocal, DGlobal, SKeep, SType, SNew, SLocal, SGlobal, TKeep, TType, TNew, TLocal, TGlobal, ColDup, ColIdxType, ColIdxLocal, ColIdxGlobal, TexDup, TexIdxType, TexIdxLocal, TexIdxGlobal, PosSign, PosX, PosY, PosZ, NCnt, NSign, NX, NY, NZ, NIdx, PointCnt, LineCnt, DiffDup, SpecDup, BwCnt, BIdx, BQ, TimeSign, TimeDiff, DispSign, DispDiff, RotSign, RotDiff, ScalSign, ScalDiff); }

struct Hist { f: Vec<u32>, tot: u32 }
struct Bs<'a> { d: &'a [u8], pos: usize, low: u32, high: u32, uf: u32, h: Vec<Option<Hist>>, raw: bool }
impl<'a> Bs<'a> {
    fn new(d: &'a [u8], raw: bool) -> Self { Bs { d, pos: 0, low: 0, high: 0xFFFF, uf: 0, h: (0..96).map(|_| None).collect(), raw } }
    fn over(&self) -> bool { self.pos > self.d.len() * 8 + 64 }
    #[inline] fn peek(&self, p: usize) -> u64 { let b = p >> 3; if let Some(s) = self.d.get(b..b + 8) { return u64::from_le_bytes(s.try_into().unwrap()) >> (p & 7) } let mut v = [0u8; 8]; if b < self.d.len() { let e = self.d.len(); v[..e - b].copy_from_slice(&self.d[b..e]) } u64::from_le_bytes(v) >> (p & 7) }
    fn sym(&mut self, ctx: u32) -> u32 {
        let bit = (self.peek(self.pos) & 1) as u32; let p2 = self.pos + 1 + self.uf as usize; let r15 = ((self.peek(p2) & 0x7FFF) as u16).reverse_bits() as u32 >> 1; let code = (bit << 15) | r15;
        let range = self.high + 1 - self.low; let stat = ctx == 0 || ctx > ST; let (total, val, cum, fr); let of = |t: u32, s: &Self| ((t as u64 * (1 + code as u64).saturating_sub(s.low as u64)).saturating_sub(1) / range as u64) as u32;
        if stat { total = if ctx == 0 { 256 } else { ctx - ST }; let c = of(total, self).min(total - 1); val = c + 1; cum = c; fr = 1 }
        else { if self.h[ctx as usize].is_none() { self.h[ctx as usize] = Some(Hist { f: vec![1], tot: 1 }) } let h = self.h[ctx as usize].as_ref().unwrap(); total = h.tot; let c = of(total, self).min(total - 1); let (mut a, mut s) = (0, 0usize); while a + h.f[s] <= c { a += h.f[s]; s += 1 } val = s as u32; cum = a; fr = h.f[s] }
        let l0 = self.low; self.high = l0.wrapping_add((range as u64 * (cum + fr) as u64 / total as u64) as u32).wrapping_sub(1) & 0xFFFF; self.low = l0 + (range as u64 * cum as u64 / total as u64) as u32;
        if !stat { self.add(ctx, val) }
        let mut n = 0u32; while (self.low ^ self.high) & 0x8000 == 0 && n < 16 { self.low = (self.low & 0x7FFF) << 1; self.high = ((self.high & 0x7FFF) << 1) | 1; n += 1 }
        if n > 0 { n += self.uf; self.uf = 0 } let (sl, sh) = (self.low & 0x8000, self.high & 0x8000);
        while self.low & 0x4000 != 0 && self.high & 0x4000 == 0 { self.low = (self.low & 0x3FFF) << 1; self.high = ((self.high & 0x3FFF) << 1) | 1; self.uf += 1 }
        self.low = (self.low & 0x7FFF) | sl; self.high = (self.high & 0x7FFF) | sh; if self.high < self.low { self.low = 0; self.high = 0xFFFF } self.pos += n as usize; val
    }
    fn add(&mut self, c: u32, v: u32) { if v > 0xFFFF { return } let h = self.h[c as usize].get_or_insert_with(|| Hist { f: vec![1], tot: 1 }); if h.tot >= 0x1FFF { let mut t = 0; for x in h.f.iter_mut() { *x >>= 1; t += *x } h.f[0] += 1; h.tot = t + 1 } if h.f.len() <= v as usize { h.f.resize(v as usize + 1, 0) } h.f[v as usize] += 1; h.tot += 1 }
    #[inline] fn idle(&self) -> bool { self.low == 0 && self.high == 0xFFFF && self.uf == 0 }
    #[inline] fn u8(&mut self) -> u32 { if self.idle() { let v = self.peek(self.pos) as u32 & 255; self.pos += 8; return v } ((self.sym(0) - 1) as u8).reverse_bits() as u32 }
    #[inline] fn u16(&mut self) -> u32 { self.u8() | self.u8() << 8 }
    #[inline] fn u32(&mut self) -> u32 { if self.idle() { let v = self.peek(self.pos) as u32; self.pos += 32; return v } self.u16() | self.u16() << 16 }
    #[inline] fn f32(&mut self) -> f32 { f32::from_bits(self.u32()) }
    fn comp(&mut self, ctx: u32) -> Option<u32> { let s = self.sym(ctx); if s != 0 { Some(s - 1) } else { None } }
    fn cu32(&mut self, ctx: u32) -> u32 { if self.raw || ctx == 0 || ctx >= MAXR { return self.u32() } if ctx == ST { return self.cu32(c::Zero) } match self.comp(ctx) { Some(v) => v, None => { let v = self.u32(); if ctx < ST { self.add(ctx, v.wrapping_add(1)) } v } } }
    fn cu16(&mut self, ctx: u32) -> u32 { if self.raw { return self.u16() } match self.comp(ctx) { Some(v) => v, None => { let v = self.u16(); self.add(ctx, v + 1); v } } }
    fn cu8(&mut self, ctx: u32) -> u32 { if self.raw { return self.u8() } match self.comp(ctx) { Some(v) => v, None => { let v = self.u8(); self.add(ctx, v + 1); v } } }
    fn st(&mut self) -> String { let n = self.u16(); if n as usize > self.d.len() { self.pos = usize::MAX / 2; return String::new() } let v: Vec<u8> = (0..n).map(|_| self.u8() as u8).collect(); String::from_utf8_lossy(&v).into() }
    fn v3(&mut self) -> Vec3 { Vec3::new(self.f32(), self.f32(), self.f32()) }
    fn v4(&mut self) -> Vec4 { Vec4::new(self.f32(), self.f32(), self.f32(), self.f32()) }
    fn mat(&mut self) -> DMat4 { let mut a = [0f64; 16]; for x in a.iter_mut() { *x = self.f32() as f64 } let m = DMat4::from_cols_array(&a); if m.is_finite() { m } else { DMat4::IDENTITY } }
}
#[inline] fn iq(p: f32, neg: bool, d: u32, q: f32) -> f32 { let v = d as f32 * q; if neg { p - v } else { p + v } }

struct Blk<'a> { t: u32, d: &'a [u8], chain: Option<(usize, u32)> }
fn u32a(b: &[u8], i: usize) -> u32 { b.get(i..i + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap())).unwrap_or(0) }
fn blocks<'a>(b: &'a [u8], chain: Option<(usize, u32)>, out: &mut Vec<Blk<'a>>, chains: &mut Vec<(String, u32)>, warn: &mut Vec<String>) {
    let mut i = 0; while i + 12 <= b.len() { let (t, n, m) = (u32a(b, i), u32a(b, i + 4) as usize, u32a(b, i + 8) as usize); let s = i + 12; let e = s.saturating_add(n); if e > b.len() && t != 0x00443355 { warn.push("파일 뒷부분이 잘려 있어 읽을 수 있는 곳까지만 표시합니다.".into()) } let d = &b[s..e.min(b.len())];
        if t == 0xFFFFFF14 { if d.len() >= 14 { let l = u16::from_le_bytes([d[0], d[1]]) as usize; let mut q = 2 + l; if q + 8 <= d.len() { let name = String::from_utf8_lossy(&d[2..q]).to_string(); let ty = u32a(d, q); q += 4; let a = u32a(d, q); q += 4; if a & 1 != 0 { q += 16 } if a & 2 != 0 { q += 24 } q = (q + 3) & !3; q += 4; chains.push((name, ty)); let id = chains.len() - 1; if q <= d.len() { blocks(&d[q..], Some((id, ty)), out, chains, warn) } } } }
        else { out.push(Blk { t, d, chain }) }
        i = match e.checked_add(3).map(|x| x & !3).and_then(|x| x.checked_add((m + 3) & !3)) { Some(x) => { let off = (s + n).wrapping_sub(e); x + off } None => break }; let _ = i; } }

#[derive(Default)] struct Sh { attr: u32, layers: u32 }
#[derive(Default)] struct Clod { attr: u32, n: [u32; 6], min: u32, sh: Vec<Sh>, q: [f32; 5], pos: Vec<Vec3>, nrm: Vec<Vec3>, dif: Vec<Vec4>, spc: Vec<Vec4>, tc: Vec<Vec4>, f: Vec<Face>, ft: Vec<[u32; 3]>, lay: usize, bones: Vec<Bone>, weights: Vec<Vec<(u16, f32)>>, prog: bool, kind: u8, lines: Vec<Face>, order: usize, base_done: bool }
#[derive(Clone, Copy, Default)] struct Face { p: [u32; 3], n: [u32; 3], d: [u32; 3], s: [u32; 3], sh: u32 }
fn skeleton(s: &mut Bs) -> Vec<Bone> { let n = s.u32(); let mut v: Vec<Bone> = vec![]; if n > 65536 { return v } for _ in 0..n { let name = s.st(); let par = s.st(); let at = s.u32(); let len = s.f32(); let disp = s.v3(); let q = s.v4(); if at & 1 != 0 { s.u32(); s.f32(); } if at & 2 != 0 { for _ in 0..8 { s.f32(); } } for _ in 0..6 { s.f32(); } if s.over() { break } let parent = v.iter().position(|b| b.name == par); v.push(Bone { name, parent, len, disp, rot: Quat::from_xyzw(q.y, q.z, q.w, q.x).normalize() }) } v }
fn decl(s: &mut Bs, kind: u8, order: usize) -> Clod {
    let mut m = Clod { kind, order, ..Default::default() }; m.attr = s.u32(); for i in 0..6 { m.n[i] = s.u32() } let k = s.u32().min(1 << 20);
    for _ in 0..k { let a = s.u32(); let l = s.u32(); for _ in 0..l.min(8) { s.u32(); } s.u32(); if s.over() { break } m.lay = m.lay.max(l.min(8) as usize); m.sh.push(Sh { attr: a, layers: l.min(8) }) }
    if kind == 0 { m.min = s.u32(); s.u32(); } for _ in 0..3 { s.u32(); } for i in 0..5 { m.q[i] = s.f32() } for _ in 0..3 { s.u32(); } if kind == 0 { m.bones = skeleton(s) } m }
fn base(s: &mut Bs, m: &mut Clod) -> Result<(), ()> {
    let n: Vec<u32> = (0..6).map(|_| s.u32()).collect(); let lim = s.d.len() as u64 * 8; if n.iter().any(|&x| x as u64 > lim) { return Err(()) }
    m.pos = Vec::with_capacity(m.n[1].min(n[1].max(1) * 64) as usize); for _ in 0..n[1] { let v = s.v3(); m.pos.push(if v.is_finite() { v } else { Vec3::ZERO }) } m.nrm = (0..n[2]).map(|_| s.v3()).collect(); m.dif = (0..n[3]).map(|_| s.v4()).collect(); m.spc = (0..n[4]).map(|_| s.v4()).collect(); m.tc = (0..n[5]).map(|_| s.v4()).collect(); if s.over() { return Err(()) }
    m.f = Vec::with_capacity(n[0] as usize); let nn = m.attr & 1 == 0;
    for _ in 0..n[0] { let mut f = Face::default(); f.sh = s.cu32(c::Shading); let Some(h) = m.sh.get(f.sh as usize) else { return Err(()) }; let (a, l) = (h.attr, h.layers as usize); let t0 = m.ft.len(); m.ft.resize(t0 + m.lay, [0; 3]);
        for k in 0..3 { f.p[k] = s.cu32(ST + n[1]); if nn { f.n[k] = s.cu32(ST + n[2]) } if a & 1 != 0 { f.d[k] = s.cu32(ST + n[3]) } if a & 2 != 0 { f.s[k] = s.cu32(ST + n[4]) } for j in 0..l { m.ft[t0 + j][k] = s.cu32(ST + n[5]) } if f.p[k] >= n[1] || (nn && f.n[k] >= n[2]) { return Err(()) } } if s.over() { return Err(()) } m.f.push(f) } m.base_done = true; Ok(()) }

fn uniq_desc(mut v: Vec<u32>) -> Vec<u32> { v.sort_unstable_by(|a, b| b.cmp(a)); v.dedup(); v }
fn slerp(a: Vec3, b: Vec3, wa: f32, wb: f32) -> Vec3 { let d = a.dot(b).clamp(-1., 1.); let t = wb / (wa + wb); let th = d.acos(); if th < 1e-4 || th > 3.1414 { return (a * (1. - t) + b * t).normalize_or(a) } let s = th.sin(); (a * ((1. - t) * th).sin() / s + b * (t * th).sin() / s).normalize_or(a) }
/// 단계적 해상도 갱신(9.6.1.3).
fn progressive(s: &mut Bs, m: &mut Clod, adj: &mut Vec<Vec<u32>>) -> Result<(), ()> {
    let (a, b) = (s.u32(), s.u32()); if a > b || b > m.n[1].max(m.pos.len() as u32) { return Err(()) } let lay = m.lay; let nn = m.attr & 1 == 0; let q = m.q; let mut prev = [[0u32; 3]; 2]; let mut pt = vec![[0u32; 3]; lay.max(1)]; let mut res = m.pos.len() as u32; if a != res { return Err(()) }
    while res < b { if s.over() { return Err(()) }
        let sp = s.cu32(ST + res); if res > 0 && sp >= res { return Err(()) } let faces = if res > 0 { let mut f = adj[sp as usize].clone(); f.sort_unstable_by(|a, b| b.cmp(a)); f } else { vec![] };
        let corner = |f: &Face, p: u32| f.p.iter().position(|&x| x == p); let at = |f: usize, j: usize| f * lay + j;
        let coll = |m: &Clod, fs: &[u32], p: u32, w: usize| -> Vec<u32> { uniq_desc(fs.iter().filter_map(|&i| { let f = &m.f[i as usize]; let sh = &m.sh[f.sh as usize]; let k = corner(f, p)?; match w { 0 if sh.attr & 1 != 0 => Some(f.d[k]), 1 if sh.attr & 2 != 0 => Some(f.s[k]), w if w >= 2 && sh.layers as usize > w - 2 => Some(m.ft[at(i as usize, w - 2)][k]), _ => None } }).collect()) };
        let (n0, s0, t0) = (m.dif.len() as u32, m.spc.len() as u32, m.tc.len() as u32);
        for w in 0..3 { let (cc, cs, cx) = [(c::DiffCnt, c::DiffSign, [c::ColR, c::ColG, c::ColB, c::ColA]), (c::SpecCnt, c::SpecSign, [c::ColR, c::ColG, c::ColB, c::ColA]), (c::TcCnt, c::TcSign, [c::TcU, c::TcV, c::TcS, c::TcT])][w];
            let n = s.cu16(cc); if n > 0 { let l = coll(m, &faces, sp, w); let pool = match w { 0 => &m.dif, 1 => &m.spc, _ => &m.tc }; let mut p = Vec4::ZERO; for &i in &l { p += pool.get(i as usize).copied().unwrap_or(Vec4::ZERO) } if !l.is_empty() { p /= l.len() as f32 } let qq = [q[3], q[4], q[2]][w];
                for _ in 0..n { let g = s.cu8(cs); let mut v = p; for k in 0..4 { v[k] = iq(p[k], g >> k & 1 != 0, s.cu32(cx[k]), qq) } match w { 0 => m.dif.push(v), 1 => m.spc.push(v), _ => m.tc.push(v) } } } }
        let nf = s.cu32(c::FaceCnt); if nf > 1 << 20 { return Err(()) } let locals = uniq_desc(faces.iter().flat_map(|&i| m.f[i as usize].p).filter(|&p| p != sp).collect());
        let mut news: Vec<(u32, u32, u32)> = vec![]; // 음영, 방향, 세 번째 위치
        for _ in 0..nf { let sh = s.cu32(c::Shading); let o = s.cu8(c::Ornt); let ty = s.cu8(c::ThirdType); let t = if ty == 1 { *locals.get(s.cu32(c::Local3) as usize).ok_or(())? } else { s.cu32(ST + res) }; if t >= res || sh as usize >= m.sh.len() { return Err(()) } news.push((sh, o, t)) }
        // 남을지 옮길지 예측
        let mut pred = vec![0u8; faces.len()];
        for (i, &fi) in faces.iter().enumerate() { let f = &m.f[fi as usize]; let Some(k) = corner(f, sp) else { continue }; for &(_, o, t) in &news { if let Some(j) = corner(f, t) { let before = (k + 1) % 3 == j; let stay = if before { o == 2 } else { o == 1 }; pred[i] = if stay { 2 } else { 1 } } } }
        let base_pred = pred.clone(); for i in 0..faces.len() { if base_pred[i] != 0 { continue } let f = m.f[faces[i] as usize]; let (mut mv, mut st) = (false, false); for j in 0..faces.len() { if j != i && base_pred[j] != 0 { let g = &m.f[faces[j] as usize]; if f.p.iter().any(|x| *x != sp && g.p.contains(x)) { if base_pred[j] == 1 { mv = true } else { st = true } } } } pred[i] = match (mv, st) { (true, false) => 3, (false, true) => 4, _ => 0 } }
        let mut moved = vec![]; for (i, &fi) in faces.iter().enumerate() { if s.cu8(c::StayMove0 + pred[i] as u32) == 1 { moved.push(fi) } }
        let dl = coll(m, &faces, sp, 0); let sl = coll(m, &faces, sp, 1); let tl: Vec<Vec<u32>> = (0..lay).map(|j| coll(m, &faces, sp, 2 + j)).collect();
        for &fi in &moved { let k = corner(&m.f[fi as usize], sp).ok_or(())?; let (sa, sn) = { let h = &m.sh[m.f[fi as usize].sh as usize]; (h.attr, h.layers as usize) };
            let upd = |s: &mut Bs, w: usize, l: &[u32], n0: u32| -> Result<Option<u32>, ()> { let b = [c::DKeep, c::SKeep, c::TKeep][w]; if s.cu8(b) & 1 == 0 { return Ok(None) } Ok(Some(match s.cu8(b + 1) { 1 => n0 + s.cu32(b + 2), 2 => *l.get(s.cu32(b + 3) as usize).ok_or(())?, _ => s.cu32(b + 4) })) };
            if sa & 1 != 0 { if let Some(v) = upd(s, 0, &dl, n0)? { m.f[fi as usize].d[k] = v } } if sa & 2 != 0 { if let Some(v) = upd(s, 1, &sl, s0)? { m.f[fi as usize].s[k] = v } } for j in 0..sn { if let Some(v) = upd(s, 2, &tl[j], t0)? { m.ft[at(fi as usize, j)][k] = v } } }
        let first_new = m.f.len();
        for &(sh, o, t) in &news { let mut f = Face { sh, ..Default::default() }; f.p = if o == 1 { [sp, res, t] } else { [res, sp, t] }; let (ks, kn) = if o == 1 { (0, 1) } else { (1, 0) }; let h = &m.sh[sh as usize]; let (sa, sn) = (h.attr, h.layers as usize); let tf = adj[t as usize].clone(); let base = m.ft.len(); m.ft.resize(base + lay, [0; 3]);
            let pick = |s: &mut Bs, tex: bool, l: &[u32], l3: &[u32], pr: &mut [u32; 3]| -> Result<(), ()> { let (d, ty, lo, gl) = if tex { (c::TexDup, c::TexIdxType, c::TexIdxLocal, c::TexIdxGlobal) } else { (c::ColDup, c::ColIdxType, c::ColIdxLocal, c::ColIdxGlobal) }; let fl = s.cu8(d); for k in 0..3 { if fl >> k & 1 == 0 { pr[k] = if s.cu8(ty) == 2 { *(if k == 2 { l3 } else { l }).get(s.cu32(lo) as usize).ok_or(())? } else { s.cu32(gl) } } } Ok(()) };
            let put = |x: &mut [u32; 3], v: &[u32; 3]| { x[ks] = v[0]; x[kn] = v[1]; x[2] = v[2] };
            if sa & 1 != 0 { let l3 = coll(m, &tf, t, 0); pick(s, false, &dl, &l3, &mut prev[0])?; put(&mut f.d, &prev[0]) } if sa & 2 != 0 { let l3 = coll(m, &tf, t, 1); pick(s, false, &sl, &l3, &mut prev[1])?; put(&mut f.s, &prev[1]) } for j in 0..sn { let l3 = coll(m, &tf, t, 2 + j); pick(s, true, &tl[j], &l3, &mut pt[j])?; let v = pt[j]; put(&mut m.ft[base + j], &v) } m.f.push(f) }
        let g = s.cu8(c::PosSign); let b0 = if res > 0 { m.pos[sp as usize] } else { Vec3::ZERO }; let mut p = b0; for k in 0..3 { p[k] = iq(b0[k], g >> k & 1 != 0, s.cu32(c::PosX + k as u32), q[0]) } m.pos.push(p); adj.push(vec![]);
        for &fi in &moved { let k = corner(&m.f[fi as usize], sp).unwrap(); m.f[fi as usize].p[k] = res; adj[res as usize].push(fi) } if !moved.is_empty() { adj[sp as usize].retain(|f| !moved.contains(f)) } for fi in first_new..m.f.len() { for p in m.f[fi].p { adj[p as usize].push(fi as u32) } }
        if nn { let nb = uniq_desc(adj[res as usize].iter().flat_map(|&i| m.f[i as usize].p).chain([res]).collect());
            for p in nb { let cnt = s.cu32(c::NCnt); if cnt > 1 << 16 { return Err(()) } let mut fs = adj[p as usize].clone(); fs.sort_unstable_by(|a, b| b.cmp(a)); let mut arr: Vec<(Vec3, f32)> = fs.iter().map(|&i| { let t = m.f[i as usize].p.map(|x| m.pos[x as usize]); ((t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero(), 1.) }).collect();
                while arr.len() > cnt as usize && arr.len() > 1 { let mut bst = (0, 1, -2f32); for i in 0..arr.len() { for j in i + 1..arr.len() { let d = arr[i].0.dot(arr[j].0); if d > bst.2 { bst = (i, j, d) } } } let (a, b) = (arr[bst.0], arr[bst.1]); arr[bst.0] = (slerp(a.0, b.0, a.1, b.1), a.1 + b.1); arr.remove(bst.1); }
                let n0 = m.nrm.len() as u32; for i in 0..cnt as usize { let pr = arr.get(i).map(|x| x.0).unwrap_or(Vec3::ZERO); let g = s.cu8(c::NSign); let mut v = pr; for k in 0..3 { v[k] = iq(pr[k], g >> k & 1 != 0, s.cu32(c::NX + k as u32), q[1]) } m.nrm.push(v.normalize_or(Vec3::Z)) }
                for &i in &fs { let ix = s.cu32(c::NIdx); if let Some(k) = corner(&m.f[i as usize], p) { m.f[i as usize].n[k] = n0 + ix.min(cnt.saturating_sub(1)) } } } }
        res += 1; }
    Ok(()) }
/// 점·선 집합.
fn points_lines(s: &mut Bs, m: &mut Clod) -> Result<(), ()> {
    let (a, b) = (s.u32(), s.u32()); if a > b || b as u64 > s.d.len() as u64 * 8 { return Err(()) } let q = m.q; let mut at: Vec<Vec<(u32, u32)>> = vec![vec![]; m.pos.len()]; for (i, l) in m.lines.iter().enumerate() { for k in 0..if m.kind == 2 { 2 } else { 1 } { at[l.p[k] as usize].push((i as u32, k as u32)) } }
    for res in m.pos.len() as u32..b { if s.over() { return Err(()) } let sp = s.cu32(ST + res.max(1)); if res > 0 && sp >= res { return Err(()) } let g = s.cu8(c::PosSign); let b0 = if res > 0 { m.pos[sp as usize] } else { Vec3::ZERO }; let mut p = b0; for k in 0..3 { p[k] = iq(b0[k], g >> k & 1 != 0, s.cu32(c::PosX + k as u32), q[0]) } m.pos.push(p); at.push(vec![]);
        let us = at.get(sp as usize).cloned().unwrap_or_default(); let nc = s.cu32(c::NCnt); if nc > 1 << 16 { return Err(()) } let n0 = m.nrm.len() as u32; let mut pr = Vec3::ZERO; for &(i, k) in &us { pr += m.nrm[m.lines[i as usize].n[k as usize] as usize] } let pr = pr.normalize_or_zero();
        for _ in 0..nc { let g = s.cu8(c::NSign); let mut v = pr; for k in 0..3 { v[k] = iq(pr[k], g >> k & 1 != 0, s.cu32(c::NX + k as u32), q[1]) } m.nrm.push(v) }
        let avg = |m: &Clod, w: usize| { let mut v = Vec4::ZERO; let mut n = 0.; for &(i, k) in &us { let l = &m.lines[i as usize]; let pool = [&m.dif, &m.spc, &m.tc][w]; let ix = match w { 0 => l.d, 1 => l.s, _ => l.d }[k as usize]; if let Some(x) = pool.get(ix as usize) { v += *x; n += 1. } } if n > 0. { v / n } else { v } };
        let nl = s.cu32(if m.kind == 2 { c::LineCnt } else { c::PointCnt }); if nl > 1 << 22 { return Err(()) }
        for _ in 0..nl { let mut l = Face { sh: s.cu32(c::Shading), ..Default::default() }; let Some(h) = m.sh.get(l.sh as usize) else { return Err(()) }; let (sa, sn) = (h.attr, h.layers); let ends = if m.kind == 2 { let f = s.cu32(ST + res.max(1)); if f > res { return Err(()) } l.p = [f, res, 0]; 2 } else { l.p[0] = res; 1 };
            for e in 0..ends { l.n[e] = n0 + s.cu32(c::NIdx).min(nc.saturating_sub(1)); let col = |s: &mut Bs, m: &mut Clod, w: usize| { let (dup, sg, cx, qq) = [(c::DiffDup, c::DiffSign, c::ColR, q[3]), (c::SpecDup, c::SpecSign, c::ColR, q[4]), (c::TexDup, c::TcSign, c::TcU, q[2])][w]; if s.cu8(dup) & 2 == 0 { let p = avg(m, w); let g = s.cu8(sg); let mut v = p; for k in 0..4 { v[k] = iq(p[k], g >> k & 1 != 0, s.cu32(cx + k as u32), qq) } [&mut m.dif, &mut m.spc, &mut m.tc][w].push(v) } [m.dif.len(), m.spc.len(), m.tc.len()][w].saturating_sub(1) as u32 };
                if sa & 1 != 0 { l.d[e] = col(s, m, 0) } if sa & 2 != 0 { l.s[e] = col(s, m, 1) } for _ in 0..sn { col(s, m, 2); } }
            if m.nrm.is_empty() { m.nrm.push(Vec3::Z) } for e in 0..ends { l.n[e] = l.n[e].min(m.nrm.len() as u32 - 1) } let i = m.lines.len() as u32; for e in 0..ends { at[l.p[e] as usize].push((i, e as u32)) } m.lines.push(l) } }
    Ok(()) }
fn to_mesh(name: &str, m: Clod) -> Mesh {
    let col = |v: Option<&Vec4>| v.map(|c| [c.x, c.y, c.z, c.w].map(|x| (x.clamp(0., 1.) * 255. + 0.5) as u8)).unwrap_or([255; 4]); let any = m.sh.iter().any(|s| s.attr & 1 != 0) && !m.dif.is_empty(); let uv = m.lay > 0 && !m.tc.is_empty();
    if m.kind != 0 { let mut o = Mesh { name: name.into(), has_color: any, ..Default::default() }; for l in &m.lines { let n = if m.kind == 2 { 2 } else { 1 }; let b = o.verts.len() as u32; for k in 0..n { o.verts.push(Vert { p: l.p[k], n: m.nrm.get(l.n[k] as usize).copied().unwrap_or(Vec3::Z), c: if m.sh[l.sh as usize].attr & 1 != 0 { col(m.dif.get(l.d[k] as usize)) } else { [255; 4] }, uv: Vec2::ZERO }) } if n == 2 { o.lines.push([b, b + 1]) } else { o.points.push(b) } } o.pos = m.pos; return o }
    let calc = if m.attr & 1 != 0 || m.nrm.is_empty() { Some(smooth_normals(&m.pos, &m.f.iter().map(|f| f.p).collect::<Vec<_>>(), 40.)) } else { None };
    let mut b = MeshBuilder::new(name, m.pos, m.f.len()); let mut tm = Vec::with_capacity(m.f.len()); b.m.tris.reserve(m.f.len());
    for (i, f) in m.f.iter().enumerate() { if f.p[0] == f.p[1] || f.p[1] == f.p[2] || f.p[0] == f.p[2] { continue } let h = &m.sh[f.sh as usize]; let mut t = [0; 3]; for k in 0..3 { let mut n = calc.as_ref().map(|c| c[i][k]).unwrap_or_else(|| m.nrm.get(f.n[k] as usize).copied().unwrap_or(Vec3::Z)); if !n.is_finite() || n == Vec3::ZERO { let q = f.p.map(|x| b.m.pos[x as usize]); n = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or(Vec3::Z) }
            t[k] = b.vert(Vert { p: f.p[k], n, c: if h.attr & 1 != 0 { col(m.dif.get(f.d[k] as usize)) } else { [255; 4] }, uv: if h.layers > 0 { m.tc.get(m.ft[i * m.lay][k] as usize).map(|c| Vec2::new(c.x, c.y)).unwrap_or(Vec2::ZERO) } else { Vec2::ZERO } }) } b.m.tris.push(t); tm.push(f.sh) }
    let mut o = b.finish(tm); o.has_color = any; o.has_uv = uv; o.bones = m.bones; o.weights = m.weights; o }

enum NRef { Group, Model(String, u32), Light(String), View(f64, Option<f64>, f32, f32) }
struct NDef { name: String, par: Vec<(String, DMat4)>, r: NRef, chain: Option<usize> }
fn parents(s: &mut Bs) -> Vec<(String, DMat4)> { let n = s.u32(); if n > 1 << 16 { return vec![] } (0..n).map(|_| (s.st(), s.mat())).collect() }
struct AnimMod { motions: Vec<(String, u32, f32, f32)>, scale: f32 }

pub fn load(b: &[u8]) -> Result<Scene, String> {
    if u32a(b, 0) != 0x00443355 || b.len() < 36 { return Err("U3D 자료가 아니거나 앞부분이 손상되었습니다.".into()) } let prof = u32a(b, 16); let raw = prof & 4 != 0; let mut sc = Scene::default(); if prof & 8 != 0 && b.len() >= 44 { let u = f64::from_le_bytes(b[36..44].try_into().unwrap()); if u.is_finite() && u > 0. { sc.unit_m = Some(u) } }
    let (mut bl, mut chains) = (vec![], vec![]); blocks(b, None, &mut bl, &mut chains, &mut sc.warnings);
    let mut meshes: HashMap<String, Clod> = HashMap::new(); let mut conts: HashMap<String, Vec<(u32, &[u8])>> = HashMap::new(); let mut nodes: Vec<NDef> = vec![]; let mut shmod: HashMap<(usize, bool), Vec<Vec<String>>> = HashMap::new(); let mut shname: HashMap<(String, u32), Vec<Vec<String>>> = HashMap::new(); let mut shaders: HashMap<String, (String, Vec<String>, u32)> = HashMap::new(); let mut mats: HashMap<String, Material> = HashMap::new();
    let mut tdecl: HashMap<String, (u32, u32, Vec<(u8, u8)>)> = HashMap::new(); let mut tdata: HashMap<(String, u32), Vec<u8>> = HashMap::new(); let mut lights: HashMap<String, Light> = HashMap::new(); let mut anims: Vec<Anim> = vec![]; let mut amods: HashMap<(String, u32), AnimMod> = HashMap::new(); let mut weights: HashMap<String, Vec<Vec<(u16, f32)>>> = HashMap::new(); let mut unknown = 0; let mut order = vec![];
    for k in &bl { let mut s = Bs::new(k.d, raw); let ct = k.chain.map(|c| c.1).unwrap_or(0); match k.t {
        0xFFFFFF21 => { let name = s.st(); let par = parents(&mut s); nodes.push(NDef { name, par, r: NRef::Group, chain: k.chain.map(|c| c.0) }) }
        0xFFFFFF22 => { let name = s.st(); let par = parents(&mut s); let r = s.st(); let v = s.u32(); nodes.push(NDef { name, par, r: NRef::Model(r, v), chain: k.chain.map(|c| c.0) }) }
        0xFFFFFF23 => { let name = s.st(); let par = parents(&mut s); let r = s.st(); nodes.push(NDef { name, par, r: NRef::Light(r), chain: k.chain.map(|c| c.0) }) }
        0xFFFFFF24 => { let name = s.st(); let par = parents(&mut s); s.st(); let at = s.u32(); let (n, f) = (s.f32(), s.f32()); let v = s.f32() as f64; let or = at & 6 == 2; nodes.push(NDef { name, par, r: NRef::View(if or { 30. } else { v }, if or { Some(v) } else { None }, n, f), chain: k.chain.map(|c| c.0) }) }
        0xFFFFFF31 | 0xFFFFFF36 | 0xFFFFFF37 => { let name = s.st(); s.u32(); let kd = match k.t & 0xFF { 0x31 => 0, 0x36 => 1, _ => 2 }; let m = decl(&mut s, kd, order.len()); order.push(name.clone()); meshes.insert(name, m); }
        0xFFFFFF3B | 0xFFFFFF3C | 0xFFFFFF3E | 0xFFFFFF3F => { let name = s.st(); conts.entry(name).or_default().push((k.t, k.d)) }
        0xFFFFFF45 => { let name = s.st(); s.u32(); s.u32(); let n = s.u32().min(1 << 20); let mut v = vec![]; for _ in 0..n { let c = s.u32().min(64); v.push((0..c).map(|_| s.st()).collect()); if s.over() { break } } if let Some((c, _)) = k.chain { shmod.insert((c, ct == 0), v.clone()); } shname.insert((name, ct), v); }
        0xFFFFFF53 => { let name = s.st(); let at = s.u32(); s.f32(); s.u32(); s.u32(); s.u32(); let ch = s.u32(); s.u32(); let mat = s.st(); let mut tx = vec![]; for _ in 0..(ch & 255).count_ones() { tx.push(s.st()); s.f32(); s.u8(); s.u8(); s.f32(); s.u8(); for _ in 0..32 { s.f32(); } s.u8(); } shaders.insert(name, (mat, tx, at)); }
        0xFFFFFF54 => { let name = s.st(); let at = s.u32(); let mut c3 = || [s.f32(), s.f32(), s.f32()]; let (a, d, sp, e) = (c3(), c3(), c3(), c3()); let (r, o) = (s.f32(), s.f32()); let on = |b: u32, v: [f32; 3], z: [f32; 3]| if at & b != 0 { v } else { z };
            mats.insert(name.clone(), Material { name, ambient: on(1, a, [0.; 3]), diffuse: on(2, d, [0.; 3]), specular: on(4, sp, [0.; 3]), emissive: on(8, e, [0.; 3]), shininess: if at & 16 != 0 { r } else { 0. }, opacity: if at & 32 != 0 { o.clamp(0., 1.) } else { 1. }, tex: None, vertex_color: false }); }
        0xFFFFFF55 => { let name = s.st(); let (h, w) = (s.u32(), s.u32()); s.u8(); let n = s.u32().min(8); let mut v = vec![]; for _ in 0..n { let (c, ch) = (s.u8() as u8, s.u8() as u8); let a = s.u16(); if a & 1 == 0 { s.u32(); } else { let u = s.u32().min(64); for _ in 0..u { s.st(); } sc.warnings.push("외부 파일을 가리키는 그림(텍스처)은 불러오지 않았습니다.".into()) } v.push((c, ch)) } tdecl.insert(name, (w, h, v)); }
        0xFFFFFF5C => { let name = s.st(); let i = s.u32(); let p = (s.pos + 7) / 8; if p <= k.d.len() { tdata.entry((name, i)).or_default().extend(&k.d[p..]) } }
        0xFFFFFF51 => { let name = s.st(); let at = s.u32(); let ty = s.u8(); let col = [s.f32(), s.f32(), s.f32()]; s.f32(); let att = [s.f32(), s.f32(), s.f32()]; let ang = s.f32(); let int = s.f32(); if at & 1 != 0 { lights.insert(name, Light { kind: [LightKind::Ambient, LightKind::Dir, LightKind::Point, LightKind::Spot][ty.min(3) as usize], color: col, atten: att, angle: ang, intensity: int, node: 0 }); } }
        0xFFFFFF43 => { let name = s.st(); s.u32(); s.u32(); let ts = s.f32(); let n = s.u32().min(4096); let motions = (0..n).map(|_| (s.st(), s.u32(), s.f32(), s.f32())).collect(); amods.insert((name, ct), AnimMod { motions, scale: ts }); }
        0xFFFFFF44 => { let name = s.st(); s.u32(); s.u32(); let q = s.f32(); let n = s.u32(); let mut v = vec![]; for _ in 0..n { if s.over() { break } let c = s.cu32(c::BwCnt).min(64); let ix: Vec<u32> = (0..c).map(|_| s.cu32(c::BIdx)).collect(); let mut r = 1f32; let mut w = vec![]; for (j, b) in ix.iter().enumerate() { let x = if j + 1 < ix.len() { s.cu32(c::BQ) as f32 * q } else { r }; r -= x; w.push((*b as u16, x)) } v.push(w) } weights.insert(name, v); }
        0xFFFFFF56 => anims.push(motion(&mut s)),
        0x00443355 | 0xFFFFFF15 | 0xFFFFFF46 | 0xFFFFFF52 => {}
        _ => unknown += 1 } }
    if unknown > 0 { sc.warnings.push(format!("아직 지원하지 않는 U3D 항목 {unknown}개는 건너뛰었습니다.")) }
    // 재질
    let mut texid: HashMap<String, usize> = HashMap::new(); let mut tn: Vec<_> = tdecl.iter().collect(); tn.sort_by_key(|x| x.0.clone()); for (n, (w, h, v)) in tn { let imgs: Vec<_> = v.iter().enumerate().filter_map(|(i, (_, ch))| image::load_from_memory(tdata.get(&(n.clone(), i as u32))?).ok().map(|im| (*ch, im))).collect(); let Some(t) = compose(n, *w, *h, imgs) else { sc.warnings.push(format!("그림(텍스처) '{n}'을 읽지 못했습니다.")); continue }; texid.insert(n.clone(), sc.textures.len()); sc.textures.push(t) }
    sc.materials.push(Material::default()); let mut matid: HashMap<String, usize> = HashMap::new(); let mut sn: Vec<_> = shaders.iter().collect(); sn.sort_by_key(|x| x.0.clone()); for (n, (mat, tx, at)) in sn { let mut m = mats.get(mat).cloned().unwrap_or(Material { name: n.clone(), ..Default::default() }); m.tex = tx.iter().find_map(|t| texid.get(t)).copied(); m.vertex_color = at & 4 != 0; matid.insert(n.clone(), sc.materials.len()); sc.materials.push(m) }
    // 메시: 서로 독립이므로 동시에 해독
    for (n, w) in weights { if let Some(m) = meshes.get_mut(&n) { m.weights = w } } let mut jobs: Vec<(String, Clod, Vec<(u32, &[u8])>)> = meshes.into_iter().map(|(n, m)| { let c = conts.remove(&n).unwrap_or_default(); (n, m, c) }).collect(); jobs.sort_by_key(|j| j.1.order);
    let done = par_map(jobs, |(n, mut m, cs)| { let mut bad = false; let mut adj: Option<Vec<Vec<u32>>> = None; for (t, d) in cs { let mut s = Bs::new(d, raw); s.st(); s.u32(); let r = match t { 0xFFFFFF3B => base(&mut s, &mut m), 0xFFFFFF3C => { m.prog = true; let a = adj.get_or_insert_with(|| { let mut a = vec![vec![]; m.pos.len()]; for (i, f) in m.f.iter().enumerate() { for p in f.p { a[p as usize].push(i as u32) } } a }); progressive(&mut s, &mut m, a) } _ => points_lines(&mut s, &mut m) }; if r.is_err() { bad = true; break } }
        let np = m.pos.len() as u32; m.f.retain(|f| f.p.iter().all(|&p| p < np)); if m.ft.len() < m.f.len() * m.lay { m.ft.resize(m.f.len() * m.lay, [0; 3]) } let short = np < m.n[1]; (n.clone(), to_mesh(&n, m), bad || short) });
    let mut mid: HashMap<String, usize> = HashMap::new(); for (n, m, bad) in done { if bad { sc.warnings.push(format!("'{n}' 형상의 일부를 읽지 못해 읽은 곳까지만 표시합니다.")) } mid.insert(n, sc.meshes.len()); sc.meshes.push(m) }
    sc.anims = anims; let aid: HashMap<String, usize> = sc.anims.iter().enumerate().map(|(i, a)| (a.name.clone(), i)).collect();
    // 부모가 여럿이면 그만큼 복제해 트리로 펼친다
    let mut kids: HashMap<String, Vec<(usize, usize)>> = HashMap::new(); let names: std::collections::HashSet<&str> = nodes.iter().map(|n| n.name.as_str()).collect(); let mut roots = vec![]; for (i, n) in nodes.iter().enumerate() { if n.par.is_empty() { roots.push((i, usize::MAX)) } for (j, (p, _)) in n.par.iter().enumerate() { if p.is_empty() || p == &n.name || !names.contains(p.as_str()) { roots.push((i, j)) } else { kids.entry(p.clone()).or_default().push((i, j)) } } }
    let mut stack: Vec<(usize, usize, Option<usize>, Vec<usize>)> = roots.into_iter().rev().map(|(i, j)| (i, j, None, vec![])).collect();
    while let Some((i, j, par, path)) = stack.pop() { if path.contains(&i) || sc.nodes.len() > 2_000_000 { continue } let n = &nodes[i]; let m = n.par.get(j).map(|x| x.1).unwrap_or(DMat4::IDENTITY); let kd = match n.r { NRef::Group => NodeKind::Group, NRef::Model(..) => NodeKind::Model, NRef::Light(_) => NodeKind::Light, NRef::View(..) => NodeKind::Camera }; let id = sc.add_node(&n.name, par, m, kd);
        match &n.r { NRef::Model(r, v) => { sc.nodes[id].visible = *v != 0; if let Some(&mi) = mid.get(r) { sc.nodes[id].mesh = Some(mi); let sl = n.chain.and_then(|c| shmod.get(&(c, true))).or_else(|| shname.get(&(n.name.clone(), 0))).or_else(|| shname.get(&(r.clone(), 1))); let ng = sc.meshes[mi].groups.len().max(1);
                let ms: Vec<usize> = (0..ng).map(|g| { let sh = sc.meshes[mi].groups.get(g).map(|g| g.mat).unwrap_or(0); sl.and_then(|l| l.get(sh)).and_then(|l| l.first()).and_then(|s| matid.get(s)).copied().unwrap_or(0) }).collect(); sc.nodes[id].mats = ms } }
            NRef::Light(r) => if let Some(l) = lights.get(r) { let mut l = l.clone(); l.node = id; sc.lights.push(l) }, NRef::View(f, o, a, b) => sc.cameras.push(Camera { node: id, fov: *f, ortho: *o, near: *a, far: *b }), _ => {} }
        let am = amods.get(&(n.name.clone(), 0)).or(if let NRef::Model(r, _) = &n.r { amods.get(&(r.clone(), 1)) } else { None }); if let Some(a) = am { if let Some((nm, at, off, ts)) = a.motions.first() { if let Some(&k) = aid.get(nm) { sc.nodes[id].motion = Some(Motion { anim: k, looped: at & 1 != 0, scale: a.scale * ts, offset: *off / 1000. }) } } }
        if let Some(k) = kids.get(&n.name) { let mut p = path.clone(); p.push(i); for &(a, b) in k.iter().rev() { stack.push((a, b, Some(id), p.clone())) } } }
    sc.warnings.sort(); sc.warnings.dedup(); Ok(sc) }
fn compose(name: &str, w: u32, h: u32, imgs: Vec<(u8, image::DynamicImage)>) -> Option<Texture> { let f = imgs.first()?; let (w, h) = if w == 0 || h == 0 || w > 16384 || h > 16384 { (f.1.width(), f.1.height()) } else { (w, h) }; let mut o = vec![255u8; (w * h * 4) as usize];
    for (ch, im) in imgs { let alpha = im.color().has_alpha(); let im = if im.width() != w || im.height() != h { im.resize_exact(w, h, image::imageops::FilterType::Triangle) } else { im }.to_rgba8(); for (d, s) in o.chunks_exact_mut(4).zip(im.as_raw().chunks_exact(4)) { if ch & 0x10 != 0 { d[..3].copy_from_slice(&s[..3]) } if ch & 8 != 0 { d[0] = s[0] } if ch & 4 != 0 { d[1] = s[1] } if ch & 2 != 0 { d[2] = s[2] } if ch & 1 != 0 { d[3] = if alpha { s[3] } else { s[0] } } } } Some(Texture { name: name.into(), w, h, rgba: o }) }
fn motion(s: &mut Bs) -> Anim { let mut a = Anim { name: s.st(), tracks: vec![] }; let n = s.u32().min(1 << 16); let (tq, rq) = (s.f32(), s.f32());
    for _ in 0..n { let name = s.st(); let k = s.u32(); let (dq, sq) = (s.f32(), s.f32()); let mut v: Vec<Key> = vec![]; for i in 0..k { if s.over() { break } if i == 0 || i + 1 == k { let t = s.f32(); let disp = s.v3(); let q = s.v4(); let scale = s.v3(); v.push(Key { t, disp, rot: Quat::from_xyzw(q.y, q.z, q.w, q.x), scale }) } else { let p = v[i as usize - 1]; let g = s.cu8(c::TimeSign); let t = iq(p.t, g & 1 != 0, s.cu32(c::TimeDiff), tq); let mut d3 = |sg, cx, p: Vec3, q: f32| { let g = s.cu8(sg); let mut v = p; for j in 0..3 { v[j] = iq(p[j], g >> j & 1 != 0, s.cu32(cx), q) } v }; let disp = d3(c::DispSign, c::DispDiff, p.disp, dq); let g = s.cu8(c::RotSign); let mut r = [0f32; 3]; for j in 0..3 { r[j] = iq(0., g >> (j + 1) & 1 != 0, s.cu32(c::RotDiff), rq) } let w = (1. - r[0] * r[0] - r[1] * r[1] - r[2] * r[2]).max(0.).sqrt() * if g & 1 != 0 { -1. } else { 1. }; let rot = (p.rot * Quat::from_xyzw(r[0], r[1], r[2], w)).normalize(); let mut d3 = |sg, cx, p: Vec3, q: f32| { let g = s.cu8(sg); let mut v = p; for j in 0..3 { v[j] = iq(p[j], g >> j & 1 != 0, s.cu32(cx), q) } v }; let scale = d3(c::ScalSign, c::ScalDiff, p.scale, sq); v.push(Key { t, disp, rot, scale }) } } a.tracks.push((name, v)) } a }
pub fn par_map<T: Send, R: Send>(v: Vec<T>, f: impl Fn(T) -> R + Sync) -> Vec<R> {
    #[cfg(target_arch = "wasm32")] { v.into_iter().map(f).collect() }
    #[cfg(not(target_arch = "wasm32"))] { let n = v.len(); let th = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(4).min(8).min(n.max(1)); if th < 2 { return v.into_iter().map(f).collect() }
        let q = std::sync::Mutex::new(v.into_iter().enumerate().collect::<Vec<_>>().into_iter()); let out = std::sync::Mutex::new((0..n).map(|_| None).collect::<Vec<Option<R>>>()); std::thread::scope(|s| { for _ in 0..th { s.spawn(|| loop { let j = q.lock().unwrap().next(); let Some((i, t)) = j else { break }; let r = f(t); out.lock().unwrap()[i] = Some(r) }); } }); out.into_inner().unwrap().into_iter().map(|x| x.unwrap()).collect() } }
