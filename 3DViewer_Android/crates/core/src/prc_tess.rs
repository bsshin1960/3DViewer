//! PRC 비트 읽기와 삼각형 자료(일반·압축) 해독. 공개 규격 초안 SC2N570(PRC 8137)을 보고 직접 작성했다.
use glam::{DVec2, DVec3, Vec2, Vec3};
use std::sync::OnceLock;
pub type R<T> = Result<T, String>;
pub fn err<T>(s: impl Into<String>) -> R<T> { Err(s.into()) }

struct Codes { next: Vec<[i32; 2]>, val: Vec<(bool, u64)> }
/// 자주 쓰는 실수·지수의 부호표 (2077개)
fn codes() -> &'static Codes {
    static C: OnceLock<Codes> = OnceLock::new();
    C.get_or_init(|| {
        let mut c = Codes { next: vec![[0; 2]], val: vec![] };
        for e in include_bytes!("prc_double.bin").chunks_exact(14) {
            let w = |i: usize| u32::from_le_bytes(e[i..i + 4].try_into().unwrap());
            let (n, code) = (e[1], w(2)); let mut at = 0usize;
            for k in (0..n).rev() {
                let b = (code >> k & 1) as usize;
                if k == 0 { c.next[at][b] = -(c.val.len() as i32) - 1 } else { if c.next[at][b] == 0 { c.next.push([0; 2]); let l = c.next.len() as i32 - 1; c.next[at][b] = l } at = c.next[at][b] as usize }
            }
            c.val.push((e[0] == 1, (w(6) as u64) << 32 | w(10) as u64));
        }
        c
    })
}

#[derive(Clone)]
pub struct Bits<'a> { pub d: &'a [u8], pub p: usize, pub name: String, pub gfx: Gfx }
#[derive(Clone, Copy, Debug, PartialEq)] pub struct Gfx { pub layer: Option<u32>, pub style: Option<u32>, pub beh: u32 }
impl Default for Gfx { fn default() -> Self { Gfx { layer: None, style: None, beh: 1 } } }

impl<'a> Bits<'a> {
    pub fn new(d: &'a [u8]) -> Self { Bits { d, p: 0, name: String::new(), gfx: Gfx::default() } }
    pub fn left(&self) -> usize { (self.d.len() * 8).saturating_sub(self.p) }
    #[inline] pub fn bit(&mut self) -> R<bool> { let Some(b) = self.d.get(self.p >> 3) else { return err("자료가 중간에 끝납니다") }; let r = b >> (7 - (self.p & 7)) & 1 != 0; self.p += 1; Ok(r) }
    pub fn bits(&mut self, n: u32) -> R<u32> { let mut v = 0; for _ in 0..n { v = v << 1 | self.bit()? as u32 } Ok(v) }
    #[inline] pub fn u8(&mut self) -> R<u8> {
        let (i, s) = (self.p >> 3, self.p & 7); let Some(&a) = self.d.get(i) else { return err("자료가 중간에 끝납니다") };
        let r = if s == 0 { a } else { let Some(&b) = self.d.get(i + 1) else { return err("자료가 중간에 끝납니다") }; a << s | b >> (8 - s) }; self.p += 8; Ok(r)
    }
    pub fn u32(&mut self) -> R<u32> { let (mut v, mut s) = (0u32, 0); while self.bit()? { let b = self.u8()? as u32; if s > 24 { return err("정수가 너무 깁니다") } v |= b << s; s += 8 } Ok(v) }
    pub fn i32(&mut self) -> R<i32> { let (mut v, mut s) = (0i64, 0); let mut last = 0; while self.bit()? { last = self.u8()?; if s > 32 { return err("정수가 너무 깁니다") } v |= (last as i64) << s; s += 8 } if last & 0x80 != 0 { v |= -1i64 << s } Ok(v as i32) }
    /// 번호+1로 적힌 값 (0은 없음)
    pub fn idx(&mut self) -> R<Option<u32>> { Ok(self.u32()?.checked_sub(1)) }
    /// 개수. 한 개에 최소 `min`비트가 들 때 남은 자료보다 많으면 손상으로 본다.
    pub fn count(&mut self, min: usize) -> R<usize> { let n = self.u32()? as usize; if n.saturating_mul(min) > self.left() { return err("개수가 자료 크기보다 큽니다") } Ok(n) }
    pub fn f64(&mut self) -> R<f64> {
        let c = codes(); let mut at = 0usize;
        let (ex, v) = loop { let n = c.next[at][self.bit()? as usize]; if n < 0 { break c.val[(-n - 1) as usize] } if n == 0 { return err("실수 부호가 잘못됐습니다") } at = n as usize };
        if !ex && v == 0 { return Ok(0.) }
        let mut v = v | (self.bit()? as u64) << 63; if !ex { return Ok(f64::from_bits(v)) }
        if self.bit()? {
            v |= (self.bits(4)? as u64) << 48; let mut b = [0u8; 7]; b[0] = (v >> 48) as u8; let mut i = 1;
            while i < 7 {
                if self.bit()? { b[i] = self.u8()?; i += 1; continue }
                match self.bits(3)? as usize { 0 => { let x = b[i - 1]; b[i..].fill(x); i = 7 } 6 => { let x = b[i - 1]; b[i..].fill(x); b[6] = self.u8()?; i = 7 } k if k < i => { b[i] = b[i - k]; i += 1 } _ => return err("실수 자료가 잘못됐습니다") }
            }
            for k in 1..7 { v |= (b[k] as u64) << (48 - 8 * k) }
        }
        Ok(f64::from_bits(v))
    }
    pub fn f32b(&mut self) -> R<f32> { let b = [self.u8()?, self.u8()?, self.u8()?, self.u8()?]; Ok(f32::from_le_bytes(b)) }
    pub fn v3(&mut self) -> R<DVec3> { Ok(DVec3::new(self.f64()?, self.f64()?, self.f64()?)) }
    pub fn v2(&mut self) -> R<DVec2> { Ok(DVec2::new(self.f64()?, self.f64()?)) }
    pub fn str(&mut self) -> R<String> { if !self.bit()? { return Ok(String::new()) } let n = self.count(8)?; let mut b = Vec::with_capacity(n); for _ in 0..n { b.push(self.u8()?) } Ok(String::from_utf8_lossy(&b).into_owned()) }
    pub fn u32s(&mut self) -> R<Vec<u32>> { let n = self.count(1)?; (0..n).map(|_| self.u32()).collect() }
    pub fn f64s(&mut self) -> R<Vec<f64>> { let n = self.count(2)?; (0..n).map(|_| self.f64()).collect() }
    pub fn bools(&mut self, n: usize) -> R<Vec<bool>> { if n > self.left() { return err("개수가 자료 크기보다 큽니다") } (0..n).map(|_| self.bit()).collect() }
    pub fn user(&mut self) -> R<()> { let n = self.u32()? as usize; if n > self.left() { return err("사용자 자료가 잘못됐습니다") } self.p += n; Ok(()) }
    /// 이 자리에 종류 번호가 있는지 살핀다
    pub fn peek_u32(&self) -> Option<u32> { let mut c = Bits { d: self.d, p: self.p, name: String::new(), gfx: Gfx::default() }; c.u32().ok() }
}

#[derive(Clone, Default, Debug)] pub struct Corner { pub p: u32, pub n: Option<Vec3>, pub uv: Option<Vec2>, pub c: Option<[u8; 4]> }
#[derive(Clone, Default, Debug)] pub struct FaceInfo { pub style: Vec<Option<u32>>, pub beh: u32 }
#[derive(Clone, Debug, Default)] pub struct Tri3 { pub pos: Vec<DVec3>, pub tris: Vec<[Corner; 3]>, /// 삼각형마다 면 번호와 스타일 번호
    pub face: Vec<u32>, pub style: Vec<Option<u32>>, pub nface: usize, pub crease: Option<f64>, pub approx: bool }
#[derive(Clone, Debug, Default)] pub struct Wire3 { pub pos: Vec<DVec3>, pub strips: Vec<Vec<u32>>, pub color: Option<[u8; 4]> }
#[derive(Clone, Debug, Default)] pub struct Markup { pub lines: Vec<[DVec3; 2]>, pub tris: Vec<[DVec3; 3]>, pub texts: Vec<String>, pub label: String, pub hidden: bool }
#[derive(Clone, Debug)] pub enum Tess { Tri(Tri3), Wire(Wire3), Markup(Markup), Bad(String) }

fn pts(c: &[f64]) -> Vec<DVec3> { c.chunks_exact(3).map(|c| DVec3::new(c[0], c[1], c[2])).collect() }
fn colors(b: &mut Bits, n: usize, seg: bool) -> R<Vec<[u8; 4]>> {
    let rgba = b.bit()?; let sg = if seg { b.bit()? } else { false }; if b.bit()? { return err("쓰지 않는 색 형식입니다") } let n = if sg { n / 2 } else { n };
    let mut v = Vec::with_capacity(n.min(b.left())); let mut c = [255u8; 4]; for i in 0..n { if i == 0 || !b.bit()? { for k in 0..if rgba { 4 } else { 3 } { c[k] = b.u8()? } } v.push(c) } Ok(v)
}
pub fn tess(b: &mut Bits) -> R<Tess> { match b.u32()? { 172 => tess3(b).map(Tess::Tri), 173 => compressed(b).map(Tess::Tri), 175 => wire(b).map(Tess::Wire), 176 => markup(b).map(Tess::Markup), k => err(format!("알 수 없는 표시 자료({k})입니다")) } }

struct Face { style: Vec<Option<u32>>, flags: u32, start: usize, sizes: Vec<u32>, ntex: usize, col: Vec<[u8; 4]> }
fn tess3(b: &mut Bits) -> R<Tri3> {
    b.bit()?; let pos = pts(&b.f64s()?); b.bit()?; b.bit()?; let recalc = b.bit()?; let mut crease = None; if recalc { b.u8()?; crease = Some(b.f64()?) }
    let nor = b.f64s()?; b.u32s()?; let ix = b.u32s()?; let nf = b.count(20)?; let mut fs = Vec::with_capacity(nf);
    for _ in 0..nf {
        if b.u32()? != 174 { return err("면 자료가 잘못됐습니다") } let style: Vec<Option<u32>> = b.u32s()?.into_iter().map(|x| x.checked_sub(1)).collect(); b.u32()?; b.u32s()?;
        let flags = b.u32()?; let start = b.u32()? as usize; let sizes = b.u32s()?; let ntex = b.u32()? as usize; let mut col = vec![]; if b.bit()? { let n = points_in(flags, &sizes)?; if n > b.left() { return err("색 개수가 잘못됐습니다") } col = colors(b, n, false)? }
        if !style.is_empty() { b.u32()?; } fs.push(Face { style, flags, start, sizes, ntex, col });
    }
    let tex = b.f64s()?; let mut o = Tri3 { pos, crease, nface: nf, ..Default::default() }; let mut run = 0usize;
    for (fi, f) in fs.iter().enumerate() { let at = if recalc { run } else { f.start }; run = face_tris(&mut o, fi as u32, f, &ix, &nor, &tex, at, recalc)? }
    Ok(o)
}
const KINDS: [(u32, u8, bool, bool); 12] = [(1, 0, false, false), (2, 0, false, false), (4, 1, false, false), (8, 2, false, false), (0x10, 0, true, false), (0x20, 0, true, false), (0x40, 1, true, false), (0x80, 2, true, false), (0x200, 0, false, true), (0x400, 1, false, true), (0x800, 2, false, true), (0x2000, 0, true, true)];
fn kinds(flags: u32) -> R<Vec<(u8, bool, bool)>> { if flags & 0x1111 != 0 { return err("쓰지 않는 면 형식입니다") } let mut v: Vec<(u32, u8, bool, bool)> = KINDS.to_vec(); v.push((0x4000, 1, true, true)); v.push((0x8000, 2, true, true)); Ok(v.into_iter().filter(|k| flags & k.0 != 0).map(|k| (k.1, k.2, k.3)).collect()) }
fn points_in(flags: u32, sizes: &[u32]) -> R<usize> { let mut it = sizes.iter(); let mut nx = || it.next().copied().ok_or_else(|| "면 크기 자료가 모자랍니다".to_string()); let mut n = 0usize; for (k, _, _) in kinds(flags)? { let c = nx()? as usize; if k == 0 { n += c * 3 } else { for _ in 0..c { n += (nx()? & 0x3FFF_FFFF) as usize } } } Ok(n) }
#[allow(clippy::too_many_arguments)]
fn face_tris(o: &mut Tri3, fi: u32, f: &Face, ix: &[u32], nor: &[f64], tex: &[f64], mut at: usize, recalc: bool) -> R<usize> {
    let mut it = f.sizes.iter(); let bad = || "면의 번호 자료가 모자랍니다".to_string(); let np = o.pos.len() as u32; let mut ci = 0; let mut ent = 0usize;
    let nv = |i: u32| nor.get(i as usize..i as usize + 3).map(|n| Vec3::new(n[0] as f32, n[1] as f32, n[2] as f32));
    for (k, one, textured) in kinds(f.flags)? {
        let c = *it.next().ok_or_else(bad)? as usize; if c > ix.len() { return Err(bad()) }
        for _ in 0..c {
            let (n, single) = if k == 0 { (3, one) } else { let s = *it.next().ok_or_else(bad)?; ((s & 0x3FFF_FFFF) as usize, one && s & 0x4000_0000 != 0) }; if n > ix.len() { return Err(bad()) }
            let mut cs = Vec::with_capacity(n); let mut cur = None;
            for j in 0..n {
                let mut nx = || -> R<u32> { let v = ix.get(at).copied().ok_or_else(bad)?; at += 1; Ok(v) };
                if !recalc && (j == 0 || !single) { cur = nv(nx()?) } let mut uv = None; if textured { for t in 0..f.ntex.max(1) { let i = nx()? as usize; if t == 0 { uv = tex.get(i..i + 2).map(|t| Vec2::new(t[0] as f32, t[1] as f32)) } } }
                let p = nx()? / 3; if p >= np { return err("점 번호가 범위를 벗어납니다") } cs.push(Corner { p, n: cur, uv, c: f.col.get(ci).copied() }); ci += 1;
            }
            let st = match f.style.len() { 0 => None, 1 => f.style[0], _ => f.style.get(ent).copied().flatten() }; ent += 1; let mut add = |a: usize, b: usize, c: usize| { o.tris.push([cs[a].clone(), cs[b].clone(), cs[c].clone()]); o.face.push(fi); o.style.push(st) };
            match k { 0 => add(0, 1, 2), 1 => for j in 1..n.saturating_sub(1) { add(0, j, j + 1) }, _ => for j in 0..n.saturating_sub(2) { if j & 1 == 0 { add(j, j + 1, j + 2) } else { add(j + 1, j, j + 2) } } }
        }
    }
    Ok(at)
}
fn wire(b: &mut Bits) -> R<Wire3> {
    b.bit()?; let pos = pts(&b.f64s()?); let ix = b.u32s()?; let mut strips: Vec<Vec<u32>> = vec![]; let mut nc = 0;
    if ix.is_empty() { strips.push((0..pos.len() as u32).collect()); nc = pos.len() } else { let mut i = 0; while i < ix.len() { let h = ix[i]; let n = (h & 0x0FFF_FFFF) as usize; i += 1; let Some(s) = ix.get(i..i.saturating_add(n)) else { return err("선 번호 자료가 모자랍니다") }; i += n; let mut v: Vec<u32> = vec![]; if h & 0x2000_0000 != 0 { if let Some(&l) = strips.last().and_then(|s| s.last()) { v.push(l) } } v.extend(s.iter().map(|x| x / 3)); if h & 0x1000_0000 != 0 { v.push(s.first().copied().unwrap_or(0) / 3) } nc += v.len(); strips.push(v) } }
    if strips.iter().flatten().any(|&i| i as usize >= pos.len()) { return err("선의 점 번호가 범위를 벗어납니다") } let mut color = None; if b.bit()? { color = colors(b, nc, true)?.first().copied() } Ok(Wire3 { pos, strips, color })
}
fn markup(b: &mut Bits) -> R<Markup> {
    b.bit()?; let c = b.f64s()?; let codes = b.u32s()?; let n = b.count(1)?; let mut m = Markup::default(); for _ in 0..n { m.texts.push(b.str()?) } m.label = b.str()?; m.hidden = b.u8()? & 1 != 0;
    let (mut i, mut at) = (0, 0); let mut st: Vec<glam::DMat4> = vec![glam::DMat4::IDENTITY]; let mut used = vec![];
    while i + 1 < codes.len() {
        let (h, nd) = (codes[i], codes[i + 1] as usize); let ni = (h & 0xFFFFF) as usize; i += 2; let (mat, ext, ty) = (h & 0x0800_0000 != 0, h & 0x0400_0000 != 0, h >> 21 & 31); let cur = *st.last().unwrap();
        let take = |at: usize, n: usize| c.get(at..at.saturating_add(n)).map(|x| pts(x).into_iter().map(|p| cur.transform_point3(p)).collect::<Vec<_>>());
        if mat { if ni == 0 && nd == 0 { if st.len() > 1 { st.pop(); } } else { let Some(q) = c.get(at..at + 16) else { break }; st.push(cur * glam::DMat4::from_cols_array(q.try_into().unwrap())); at += 16 } continue }
        if ext && matches!(ty, 6 | 7 | 8) { if ni != 0 || nd != 0 { let Some(p) = c.get(at..at + 3) else { break }; st.push(cur * glam::DMat4::from_translation(DVec3::new(p[0], p[1], p[2]))); at += 3 } else if st.len() > 1 { st.pop(); } continue }
        let Some(p) = take(at, nd) else { break }; at += nd;
        if !ext || ty == 16 { for w in p.windows(2) { m.lines.push([w[0], w[1]]) } if ext && p.len() > 2 { m.lines.push([p[p.len() - 1], p[0]]) } } else { match ty { 2 => for t in p.chunks_exact(3) { m.tris.push([t[0], t[1], t[2]]) }, 3 => for t in p.chunks_exact(4) { m.tris.push([t[0], t[1], t[2]]); m.tris.push([t[0], t[2], t[3]]) }, 14 => if let Some(&k) = codes.get(i) { used.push(k) }, _ => {} } }
        i += ni;
    }
    Ok(m)
}

// ── 압축 삼각형 ─────────────────────────────────────────────
// 규격 초안은 Huffman 자료의 끝 길이를 어떻게 적는지 빠뜨렸다. 가능한 배치를 차례로 풀어 보고 개수가 모두 맞는 것만 받는다.
#[derive(Clone, Copy, Debug)] pub struct Lay { raw: bool, tail: u8, msb: bool }
fn huff(b: &mut Bits, nb: u32, l: Lay) -> R<Vec<u32>> {
    let n = b.count(1)?; if n == 0 { return Ok(vec![]) } let mut w = Vec::with_capacity(n); for _ in 0..n { w.push(if l.raw { b.f32b()?.to_bits() } else { b.u32()? }) } let mut end = n * 32; if l.tail > 0 { let k = b.u32()? as usize; if k > 32 { return err("압축 길이가 잘못됐습니다") } end = if l.tail == 1 { (n - 1) * 32 + if k == 0 { 32 } else { k } } else { end - k } }
    let mut p = 0usize; let mut bit = || -> R<u32> { if p >= end { return err("압축 자료가 모자랍니다") } let r = w[p >> 5] >> (p & 31) & 1; p += 1; Ok(r) }; macro_rules! get { ($n:expr) => {{ let mut v = 0u32; for k in 0..$n { v |= bit()? << k } v }} }
    let nl = get!(nb + 1) as usize; let mx = get!(8); if nl == 0 || nl > 1 << nb || mx > 32 { return err("압축 표가 잘못됐습니다") } let mut t: Vec<[i32; 2]> = vec![[0; 2]]; let mut only = None;
    for _ in 0..nl { let v = get!(nb); let len = get!(8); if len > mx { return err("압축 표가 잘못됐습니다") } let code = get!(len); if len == 0 { only = Some(v); continue } let mut at = 0usize; for k in 0..len { let x = (if l.msb { code >> (len - 1 - k) } else { code >> k } & 1) as usize; if t[at][x] < 0 || (k + 1 == len && t[at][x] != 0) { return err("압축 표가 겹칩니다") } if k + 1 == len { t[at][x] = -(v as i32) - 1 } else { if t[at][x] == 0 { t.push([0; 2]); let q = t.len() as i32 - 1; t[at][x] = q } at = t[at][x] as usize } } }
    if only.is_some() { return err("압축 표에 길이가 없습니다") } let mut o = vec![]; let mut at = 0usize;
    while p < end { let x = (w[p >> 5] >> (p & 31) & 1) as usize; p += 1; let q = t[at][x]; if q == 0 { if l.tail == 0 { break } return err("압축 자료가 맞지 않습니다") } if q < 0 { o.push((-q - 1) as u32); at = 0 } else { at = q as usize } }
    if at != 0 && l.tail > 0 { return err("압축 자료가 맞지 않습니다") } Ok(o)
}
fn chars(b: &mut Bits, nb: u32, l: Lay, force: Option<bool>) -> R<Vec<u32>> { let c = match force { Some(c) => c, None => b.bit()? }; if c { huff(b, nb, l) } else { let n = b.count(8)?; (0..n).map(|_| b.u8().map(|x| x as u32)).collect() } }
fn shorts(b: &mut Bits, nb: u32, l: Lay) -> R<Vec<u32>> { if b.bit()? { huff(b, nb, l) } else { let n = b.count(16)?; (0..n).map(|_| Ok(b.u8()? as u32 | (b.u8()? as u32) << 8)).collect() } }
fn var(b: &mut Bits, n: u32) -> R<i64> { if n == 0 || n > 33 { return err("비트 수가 잘못됐습니다") } let s = b.bit()?; let v = b.bits(n - 1)? as i64; Ok(if s { -v } else { v }) }
fn ints(b: &mut Bits, l: Lay) -> R<Vec<i64>> { let c = chars(b, 6, l, None)?; c.into_iter().map(|n| var(b, n)).collect() }
fn indices(b: &mut Bits, l: Lay, force: Option<bool>) -> R<Vec<i64>> { let c = chars(b, 6, l, force)?; let mut o = Vec::with_capacity(c.len()); let mut last = 0; for i in 0..c.len() { let n = if i == 0 { c[0] } else { c[i].wrapping_add(c[i - 1]) & 63 }; last += var(b, n)?; o.push(last) } Ok(o) }

fn compressed(b: &mut Bits) -> R<Tri3> {
    let start = b.p; let mut why = String::new();
    for tail in [1u8, 2, 0] { for raw in [false, true] { for msb in [false, true] { b.p = start; match comp_try(b, Lay { raw, tail, msb }) { Ok(t) => return Ok(t), Err(e) => if why.is_empty() { why = e } } } } }
    b.p = start; err(format!("압축된 형상을 풀지 못했습니다({why})"))
}
fn comp_try(b: &mut Bits, l: Lay) -> R<Tri3> {
    b.bit()?; b.bit()?; let tol = b.f64()?; if !(tol > 0. && tol.is_finite()) { return err("오차 값이 잘못됐습니다") } let org = DVec3::new(b.f32b()? as f64, b.f32b()? as f64, b.f32b()? as f64);
    let pa = ints(b, l)?; let es = chars(b, 2, l, None)?; let tf = indices(b, l, None)?; let nt = es.len(); if tf.len() != nt || pa.len() % 3 != 0 || nt == 0 { return err("삼각형 개수가 맞지 않습니다") }
    if tf.iter().any(|&f| f < 0 || f > nt as i64) { return err("면 번호가 잘못됐습니다") } let nr = b.u32()? as usize; let rf = b.bools(nr)?; let want = rf.iter().filter(|x| **x).count(); let pr = if want > 0 { indices(b, l, Some(want > 3))? } else { let c = b.u32()?; if c != 0 { return err("참조 개수가 맞지 않습니다") } vec![] }; if pr.len() != want { return err("참조 개수가 맞지 않습니다") }
    let mut o = comp_mesh(&pa, &es, &rf, &pr, tol, org)?; let nf = tf.iter().max().unwrap() + 1; o.nface = nf as usize; o.face = tf.iter().map(|x| *x as u32).collect(); o.approx = true;
    if b.bit()? { let mut set: Vec<u64> = o.tris.iter().zip(&o.face).flat_map(|(t, f)| [0, 1, 2].map(|k| (t[k].p as u64) << 32 | *f as u64)).collect(); set.sort_unstable(); set.dedup(); b.bools(set.len())?; o.crease = Some(b.f64()?); b.u8()?; } else { let nb = b.u8()? as u32; if nb == 0 || nb > 16 { return err("법선 비트 수가 잘못됐습니다") } let n = b.u32()? as usize; b.bools(n)?; shorts(b, nb, l)?; b.bools(nf as usize)?; }
    o.style = vec![None; nt]; if b.bit()? { let on = b.bools(nf as usize)?; let c = chars(b, 8, l, None)?; let mut it = c.chunks_exact(5); for (t, f) in o.tris.iter_mut().zip(&o.face) { if on[*f as usize] { for k in t.iter_mut() { if let Some(c) = it.next() { k.c = Some([c[1] as u8, c[2] as u8, c[3] as u8, if c[0] != 0 { c[4] as u8 } else { 255 }]) } } } } }
    let multi = if b.bit()? { b.bools(nf as usize)? } else { vec![] }; let la = shorts(b, 16, l)?; let mut one: Vec<Option<Option<u32>>> = vec![None; nf as usize]; let mut it = la.iter(); for (i, f) in o.face.iter().enumerate() { let f = *f as usize; if multi.get(f).copied().unwrap_or(false) { o.style[i] = it.next().and_then(|x| x.checked_sub(1)) } else { if one[f].is_none() { one[f] = Some(it.next().and_then(|x| x.checked_sub(1))) } o.style[i] = one[f].unwrap() } }
    if !b.bit()? { let n = b.count(32)?; b.p += n * 32; b.u32()?; return Ok(o) } if b.bit()? { chars(b, 8, l, None)?; } Ok(o)
}
fn ortho(x: DVec3) -> (DVec3, DVec3) { let mut z = x.cross(DVec3::Y); if z.length() < 1.2e-7 { z = x.cross(DVec3::X) } let z = z.normalize_or_zero(); (z.cross(x).normalize_or_zero(), z) }
/// 규격 7.8.9.1~2: 이웃을 따라가며 점을 되살린다. 왼쪽 이웃 먼저, 오른쪽은 쌓아 둔다.
fn comp_mesh(pa: &[i64], es: &[u32], rf: &[bool], pr: &[i64], tol: f64, org: DVec3) -> R<Tri3> {
    let nt = es.len(); let mut pos: Vec<DVec3> = Vec::with_capacity(pa.len() / 3); let mut tris: Vec<[Corner; 3]> = Vec::with_capacity(nt); let mut st: Vec<[u32; 3]> = vec![]; let mut nx: Option<[u32; 3]> = None;
    let mut pi = pa.chunks_exact(3); let mut ri = pr.iter(); let mut roots = 0; { let (mut depth, mut need) = (0i64, true); for &e in es { if need { roots += 1 } let k = (e & 1) + (e >> 1 & 1); need = false; if k == 0 { if depth > 0 { depth -= 1 } else { need = true } } else { depth += k as i64 - 1 } } }
    let total = nt + 2 * roots; let skip = if rf.len() == total { 0 } else if rf.len() + 3 == total { 3 } else { return err("점 개수가 맞지 않습니다") }; let mut k = 0;
    let mut point = |pos: &mut Vec<DVec3>, f: &dyn Fn(DVec3) -> DVec3| -> R<u32> { let r = k >= skip && rf[k - skip]; k += 1; if r { let i = *ri.next().ok_or("참조가 모자랍니다")?; if i < 0 || i >= pos.len() as i64 { return err("점 참조가 잘못됐습니다") } Ok(i as u32) } else { let d = pi.next().ok_or("점이 모자랍니다")?; pos.push(f(DVec3::new(d[0] as f64, d[1] as f64, d[2] as f64) * tol)); Ok(pos.len() as u32 - 1) } };
    for &e in es {
        let e3 = nx.take().or_else(|| st.pop());
        let t = if let Some([a, c, opp]) = e3 {
            let (i, j) = (a.min(c), a.max(c)); let (p0, p1, p3) = (pos[i as usize], pos[j as usize], pos[opp as usize]); let o = (p0 + p1) * 0.5; let x = (p1 - p0).normalize_or_zero(); let z = (p3 - o).cross(x); let (y, z) = if z.length() < 1.2e-7 { ortho(x) } else { let z = z.normalize(); (z.cross(x), z) };
            [a, c, point(&mut pos, &|d| o + x * d.x + y * d.y + z * d.z)?]
        } else { let a = point(&mut pos, &|d| d)?; let p0 = pos[a as usize]; let c = point(&mut pos, &|d| p0 + d)?; let m = (p0 + pos[c as usize]) * 0.5; [a, c, point(&mut pos, &|d| m + d)?] };
        let (left, right) = ([t[2], t[1], t[0]], [t[0], t[2], t[1]]); match e & 3 { 3 => { st.push(right); nx = Some(left) } 2 => nx = Some(left), 1 => nx = Some(right), _ => {} }
        tris.push(t.map(|p| Corner { p, ..Default::default() }));
    }
    if pi.next().is_some() { return err("점 개수가 맞지 않습니다") } for p in &mut pos { *p += org; if !p.is_finite() { return err("좌표가 잘못됐습니다") } } Ok(Tri3 { pos, tris, ..Default::default() })
}

#[cfg(test)] mod tests { use super::*;
    pub struct W { d: Vec<u8>, p: usize }
    impl W { fn bit(&mut self, b: bool) { if self.p & 7 == 0 { self.d.push(0) } if b { *self.d.last_mut().unwrap() |= 0x80 >> (self.p & 7) } self.p += 1 } fn bits(&mut self, v: u32, n: u32) { for k in (0..n).rev() { self.bit(v >> k & 1 != 0) } } fn u(&mut self, mut v: u32) { while v != 0 { self.bit(true); self.bits(v & 255, 8); v >>= 8 } self.bit(false) }
        fn var(&mut self, v: i64, n: u32) { self.bit(v < 0); self.bits(v.unsigned_abs() as u32, n - 1) }
        fn dbl(&mut self, v: f64) { let u = v.to_bits(); let e = include_bytes!("prc_double.bin").chunks_exact(14).find(|e| e[0] == 1 && u32::from_le_bytes(e[6..10].try_into().unwrap()) >> 20 == (u >> 52 & 0x7ff) as u32).unwrap(); self.bits(u32::from_le_bytes(e[2..6].try_into().unwrap()), e[1] as u32); self.bit(v < 0.); self.bit(true); self.bits((u >> 48 & 15) as u32, 4); for k in (0..6).rev() { self.bit(true); self.bits((u >> (8 * k) & 255) as u32, 8) } }
        fn chars(&mut self, v: &[u32], nb: u32, force: Option<bool>) { let c = force.unwrap_or(v.len() > 4); if force.is_none() { self.bit(c) } if !c { self.u(v.len() as u32); for x in v { self.bits(*x, 8) } return }
            let mut s: Vec<u32> = v.to_vec(); s.sort_unstable(); s.dedup(); let len = (32 - (s.len() as u32).saturating_sub(1).leading_zeros()).max(1); let mut o: Vec<bool> = vec![]; let mut put = |v: u32, n: u32| for k in 0..n { o.push(v >> k & 1 != 0) }; put(s.len() as u32, nb + 1); put(len, 8); for (i, x) in s.iter().enumerate() { put(*x, nb); put(len, 8); put(i as u32, len) } for x in v { put(s.binary_search(x).unwrap() as u32, len) }
            self.u(o.len().div_ceil(32) as u32); for c in o.chunks(32) { self.u(c.iter().enumerate().map(|(i, b)| (*b as u32) << i).sum()) } self.u((o.len() % 32) as u32) }
        fn idx(&mut self, v: &[i64], force: Option<bool>) { let nb = |x: i64| 33 - (x.unsigned_abs() as u32).leading_zeros() + 1; let t: Vec<u32> = v.iter().enumerate().map(|(i, x)| nb(if i == 0 { *x } else { x - v[i - 1] })).collect(); let mut c = vec![]; for i in 0..t.len() { c.push(if i == 0 { t[0] } else { t[i].wrapping_sub(c[i - 1]) & 63 }) } self.chars(&c, 6, force); for i in 0..v.len() { self.var(if i == 0 { v[0] } else { v[i] - v[i - 1] }, t[i]) } } }
    #[test] fn doubles() { let mut w = W { d: vec![], p: 0 }; let v = [3.14159265358979, -1234.5678, 1e-9, 7.0, 0.1]; for x in v { w.dbl(x) } let mut b = Bits::new(&w.d); for x in v { assert_eq!(b.f64().unwrap(), x) } }
    /// 규격대로 직접 압축한 정사면체 두 개를 되살린다 (자체 일관성 확인용)
    #[test] fn packed() {
        let p = [[0., 0., 0.], [40., 0., 0.], [0., 30., 0.], [0., 0., 20.]].map(|p: [f64; 3]| DVec3::from(p)); let tol = 0.01; let f = [[0usize, 2, 1], [0, 1, 3], [1, 2, 3], [0, 3, 2]]; let mut pa: Vec<i64> = vec![]; let (mut es, mut rf, mut pr, mut want) = (vec![], vec![], vec![], vec![]);
        for m in 0..2 { let off = DVec3::X * 100. * m as f64; let mut id: std::collections::HashMap<usize, usize> = Default::default(); let mut done = [false; 4]; let mut w: Vec<DVec3> = vec![]; let base = m as i64 * 4;
            let mut st: Vec<(usize, Option<[usize; 3]>)> = vec![(0, None)]; let mut order = vec![]; done[0] = true;
            while let Some((t, e)) = st.pop() { let tri = match e { None => f[t], Some([a, c, _]) => { let o = *f[t].iter().find(|x| **x != a && **x != c).unwrap(); [a, c, o] } }; order.push(t);
                let pre = e.map(|[a, c, o]| { let (i, j) = (id[&a].min(id[&c]), id[&a].max(id[&c])); (w[i], w[j], w[id[&o]]) });
                let mut add = |v: usize, g: &dyn Fn(DVec3) -> DVec3, inv: &dyn Fn(DVec3) -> DVec3, w: &mut Vec<DVec3>| if let Some(i) = id.get(&v) { rf.push(true); pr.push(base + *i as i64) } else { rf.push(false); let d = (inv(p[v] + off) / tol).round(); pa.extend([d.x as i64, d.y as i64, d.z as i64]); id.insert(v, w.len()); w.push(g(d * tol)) };
                match e { None => { add(tri[0], &|d| d, &|q| q, &mut w); let a = w[0]; add(tri[1], &|d| a + d, &|q| q - a, &mut w); let h = (a + w[1]) * 0.5; add(tri[2], &|d| h + d, &|q| q - h, &mut w) }
                    Some(_) => { let (p0, p1, p3) = pre.unwrap(); let m = (p0 + p1) * 0.5; let x = (p1 - p0).normalize(); let z = (p3 - m).cross(x).normalize(); let y = z.cross(x); add(tri[2], &|d| m + x * d.x + y * d.y + z * d.z, &|q| { let q = q - m; DVec3::new(q.dot(x), q.dot(y), q.dot(z)) }, &mut w) } }
                let nb = |a: usize, c: usize| (0..4).find(|&u| f[u].contains(&a) && f[u].contains(&c) && u != t); let mut s = 0; let l = nb(tri[1], tri[2]).filter(|&u| !done[u]); if let Some(u) = l { s |= 2; done[u] = true } let r = nb(tri[2], tri[0]).filter(|&u| !done[u]); if let Some(u) = r { s |= 1; done[u] = true; st.push((u, Some([tri[0], tri[2], tri[1]]))) } if let Some(u) = l { st.push((u, Some([tri[2], tri[1], tri[0]]))) } es.push(s); want.push(tri.map(|v| p[v] + off)) }
            assert_eq!(order.len(), 4) }
        let mut w = W { d: vec![], p: 0 }; w.u(173); w.bit(true); w.bit(true); w.dbl(tol); for _ in 0..3 { w.bits(0, 32) } let bits: Vec<u32> = pa.iter().map(|x| 33 - (x.unsigned_abs() as u32).leading_zeros() + 1).collect(); w.chars(&bits, 6, None); for (v, n) in pa.iter().zip(&bits) { w.var(*v, *n) } w.chars(&es, 2, None); w.idx(&[0, 1, 2, 3, 4, 5, 6, 7], None); w.u(rf.len() as u32); for r in &rf { w.bit(*r) } w.idx(&pr, Some(pr.len() > 3));
        w.bit(false); w.bits(10, 8); w.u(0); w.bit(false); w.u(0); for _ in 0..8 { w.bit(false) } w.bit(false); w.bit(false); w.bit(false); w.u(1); w.bits(3, 8); w.bits(0, 8); w.bit(true); w.bit(false); w.u(77);
        let mut b = Bits::new(&w.d); let t = match tess(&mut b).unwrap() { Tess::Tri(t) => t, _ => panic!() }; assert_eq!(b.u32().unwrap(), 77); assert_eq!(t.tris.len(), 8); assert_eq!(t.style[0], Some(2)); for (a, c) in t.tris.iter().zip(&want) { for k in 0..3 { assert!(t.pos[a[k].p as usize].distance(c[k]) < 0.05, "{:?} {:?}", t.pos[a[k].p as usize], c[k]) } } }
}
