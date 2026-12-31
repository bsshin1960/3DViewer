//! 3D PDF에서 3D 모델 스트림과 저장된 뷰를 꺼내는 최소 PDF 해석기.
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;

pub type Dict = BTreeMap<String, Obj>;
#[derive(Clone, Debug, PartialEq)]
pub enum Obj { Null, Bool(bool), Num(f64), Str(Vec<u8>), Name(String), Arr(Vec<Obj>), Dict(Dict), Stream(Dict, usize, u32, u16), Ref(u32, u16) }

impl Obj {
    pub fn num(&self) -> Option<f64> { if let Obj::Num(n) = self { Some(*n) } else { None } }
    pub fn name(&self) -> Option<&str> { if let Obj::Name(n) = self { Some(n) } else { None } }
    pub fn arr(&self) -> Option<&Vec<Obj>> { if let Obj::Arr(a) = self { Some(a) } else { None } }
    pub fn dict(&self) -> Option<&Dict> { match self { Obj::Dict(d) | Obj::Stream(d, ..) => Some(d), _ => None } }
    pub fn text(&self) -> Option<String> { if let Obj::Str(s) = self { Some(decode_text(s)) } else { None } }
}
pub fn decode_text(s: &[u8]) -> String {
    if s.starts_with(&[0xFE, 0xFF]) { return String::from_utf16_lossy(&s[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()); }
    if s.starts_with(&[0xFF, 0xFE]) { return String::from_utf16_lossy(&s[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()); }
    if s.starts_with(&[0xEF, 0xBB, 0xBF]) { return String::from_utf8_lossy(&s[3..]).into(); }
    match std::str::from_utf8(s) { Ok(t) => t.into(), Err(_) => s.iter().map(|&b| b as char).collect() }
}

struct Lex<'a> { d: &'a [u8], p: usize }
fn ws(b: u8) -> bool { matches!(b, 0 | 9 | 10 | 12 | 13 | 32) }
fn delim(b: u8) -> bool { matches!(b, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%') }
impl<'a> Lex<'a> {
    fn at(&self, i: usize) -> u8 { self.d.get(self.p + i).copied().unwrap_or(0) }
    fn skip(&mut self) { while self.p < self.d.len() { let b = self.d[self.p]; if ws(b) { self.p += 1 } else if b == b'%' { while self.p < self.d.len() && !matches!(self.d[self.p], 10 | 13) { self.p += 1 } } else { break } } }
    fn word(&mut self) -> &'a [u8] { let s = self.p; while self.p < self.d.len() && !ws(self.d[self.p]) && !delim(self.d[self.p]) { self.p += 1 } &self.d[s..self.p] }
    fn uint(&mut self) -> Option<u64> { self.skip(); let s = self.p; while self.at(0).is_ascii_digit() { self.p += 1 } std::str::from_utf8(&self.d[s..self.p]).ok()?.parse().ok() }
    fn obj(&mut self, depth: u32) -> Option<Obj> {
        if depth > 64 { return None }
        self.skip(); if self.p >= self.d.len() { return None }
        Some(match self.at(0) {
            b'/' => { self.p += 1; let w = self.word(); let mut o = vec![]; let mut i = 0;
                while i < w.len() { if w[i] == b'#' && i + 2 < w.len() { if let Some(v) = std::str::from_utf8(&w[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) { o.push(v); i += 3; continue } } o.push(w[i]); i += 1 }
                Obj::Name(String::from_utf8_lossy(&o).into()) }
            b'(' => { self.p += 1; let mut o = vec![]; let mut lv = 1;
                while self.p < self.d.len() { let b = self.at(0); self.p += 1; match b {
                    b'(' => { lv += 1; o.push(b) } b')' => { lv -= 1; if lv == 0 { break } o.push(b) }
                    b'\\' => { let c = self.at(0); self.p += 1; match c { b'n' => o.push(10), b'r' => o.push(13), b't' => o.push(9), b'b' => o.push(8), b'f' => o.push(12), 10 => {}, 13 => if self.at(0) == 10 { self.p += 1 },
                        b'0'..=b'7' => { let mut v = (c - b'0') as u32; for _ in 0..2 { if matches!(self.at(0), b'0'..=b'7') { v = v * 8 + (self.at(0) - b'0') as u32; self.p += 1 } else { break } } o.push(v as u8) } _ => o.push(c) } }
                    _ => o.push(b) } } Obj::Str(o) }
            b'<' if self.at(1) == b'<' => { self.p += 2; let mut m = Dict::new();
                loop { self.skip(); if self.p >= self.d.len() { break } if self.at(0) == b'>' { self.p += 2; break }
                    let k = match self.obj(depth + 1) { Some(Obj::Name(k)) => k, Some(_) => continue, None => break }; match self.obj(depth + 1) { Some(v) => { m.insert(k, v); } None => break } }
                Obj::Dict(m) }
            b'<' => { self.p += 1; let mut o = vec![]; let mut h = None; while self.p < self.d.len() { let b = self.at(0); self.p += 1; if b == b'>' { break } if let Some(v) = (b as char).to_digit(16) { match h { None => h = Some(v), Some(x) => { o.push((x * 16 + v) as u8); h = None } } } } if let Some(x) = h { o.push((x * 16) as u8) } Obj::Str(o) }
            b'[' => { self.p += 1; let mut a = vec![]; loop { self.skip(); if self.p >= self.d.len() { break } if self.at(0) == b']' { self.p += 1; break } match self.obj(depth + 1) { Some(o) => a.push(o), None => break } } Obj::Arr(a) }
            b'+' | b'-' | b'.' | b'0'..=b'9' => { let w = self.word(); let t = std::str::from_utf8(w).unwrap_or("0"); let n = t.parse::<f64>().unwrap_or(0.0);
                if w.iter().all(|c| c.is_ascii_digit()) { let save = self.p; if let Some(g) = self.uint() { self.skip(); if self.at(0) == b'R' && (ws(self.at(1)) || delim(self.at(1))) { self.p += 1; return Some(Obj::Ref(n as u32, g as u16)) } } self.p = save }
                Obj::Num(n) }
            b')' | b'>' | b'{' | b'}' | b']' => { self.p += 1; Obj::Null }
            _ => { let w = self.word(); if w.is_empty() { self.p += 1 } match w { b"true" => Obj::Bool(true), b"false" => Obj::Bool(false), b"endobj" | b"stream" | b"endstream" | b"xref" | b"trailer" => return None, _ => Obj::Null } }
        })
    }
}
#[derive(Clone, Copy)] enum Loc { Off(usize), Stm(u32, u32) }
struct Crypt { key: Vec<u8>, aes: bool, v5: bool }
pub struct Pdf { d: Vec<u8>, x: HashMap<u32, Loc>, pub trailer: Dict, stm: RefCell<HashMap<u32, (Vec<u8>, Vec<(u32, usize)>)>>, crypt: Option<Crypt>, busy: RefCell<HashSet<u32>> }

pub fn find(h: &[u8], n: &[u8], from: usize) -> Option<usize> {
    let (f, mut i) = (n[0], from); let end = h.len().checked_sub(n.len())?;
    while i <= end { match h[i..=end].iter().position(|&b| b == f) { Some(k) => { i += k; if &h[i..i + n.len()] == n { return Some(i) } i += 1 } None => return None } } None
}
fn rfind(h: &[u8], n: &[u8]) -> Option<usize> { (0..=h.len().checked_sub(n.len())?).rev().find(|&i| &h[i..i + n.len()] == n) }

impl Pdf {
    pub fn open(d: Vec<u8>) -> Result<Pdf, String> {
        let start = find(&d[..d.len().min(4096)], b"%PDF", 0).ok_or("PDF 파일이 아닙니다.")?;
        let mut p = Pdf { d, x: HashMap::new(), trailer: Dict::new(), stm: Default::default(), crypt: None, busy: Default::default() };
        let tail = p.d.len().saturating_sub(4096);
        let sx = rfind(&p.d[tail..], b"startxref").and_then(|i| Lex { d: &p.d, p: tail + i + 9 }.uint()).map(|v| v as usize);
        let mut ok = sx.map(|s| p.read_xref(s) || (start > 0 && p.read_xref(s + start))).unwrap_or(false);
        if ok { ok = p.pages_ok() }
        if !ok { p.rebuild() }
        p.setup_crypt()?;
        if !p.pages_ok() { return Err("PDF 구조가 손상되어 읽을 수 없습니다.".into()) }
        Ok(p)
    }
    fn pages_ok(&self) -> bool { self.trailer.get("Root").map(|r| self.res(r)).and_then(|r| r.dict().and_then(|d| d.get("Pages")).map(|p| self.res(p).dict().is_some())).unwrap_or(false) }
    fn read_xref(&mut self, first: usize) -> bool {
        let (mut next, mut seen) = (vec![first], HashSet::new());
        while let Some(s) = next.pop() {
            if s >= self.d.len() || !seen.insert(s) { continue }
            let mut l = Lex { d: &self.d, p: s }; l.skip();
            if self.d[l.p..].starts_with(b"xref") {
                l.p += 4; let mut add = vec![];
                loop { l.skip(); if !l.at(0).is_ascii_digit() { break } let (Some(a), Some(n)) = (l.uint(), l.uint()) else { return false };
                    for i in 0..n { let (Some(o), Some(_)) = (l.uint(), l.uint()) else { return false }; l.skip(); let t = l.at(0); l.p += 1; if t == b'n' && o > 0 { add.push(((a + i) as u32, o as usize)) } if l.p >= l.d.len() { return false } } }
                l.skip(); if !self.d[l.p..].starts_with(b"trailer") { return false } l.p += 7; let Some(Obj::Dict(t)) = l.obj(0) else { return false };
                for (n, o) in add { self.x.entry(n).or_insert(Loc::Off(o)); }
                for k in ["Prev", "XRefStm"] { if let Some(v) = t.get(k).and_then(Obj::num) { next.push(v as usize) } }
                for (k, v) in t { self.trailer.entry(k).or_insert(v); }
            } else {
                let Some((_, Obj::Stream(t, st, ..))) = self.ind(s) else { return false }; let Some(b) = self.raw_decode(&t, st, None) else { return false };
                let w: Vec<usize> = t.get("W").and_then(Obj::arr).map(|a| a.iter().filter_map(|x| x.num()).map(|x| x as usize).collect()).unwrap_or_default(); if w.len() < 3 || w.iter().any(|&x| x > 8) { return false }
                let size = t.get("Size").and_then(Obj::num).unwrap_or(0.0); let ix: Vec<u32> = t.get("Index").and_then(Obj::arr).map(|a| a.iter().filter_map(|x| x.num()).map(|x| x as u32).collect()).unwrap_or(vec![0, size as u32]);
                let rl = w[0] + w[1] + w[2]; if rl == 0 { return false } let mut rows = b.chunks_exact(rl);
                'o: for c in ix.chunks_exact(2) { for i in 0..c[1] { let Some(r) = rows.next() else { break 'o }; let g = |a: usize, n: usize| r[a..a + n].iter().fold(0u64, |v, &b| v << 8 | b as u64);
                    let ty = if w[0] == 0 { 1 } else { g(0, w[0]) }; let (a, b) = (g(w[0], w[1]), g(w[0] + w[1], w[2])); let n = c[0] + i;
                    match ty { 1 => { self.x.entry(n).or_insert(Loc::Off(a as usize)); } 2 => { self.x.entry(n).or_insert(Loc::Stm(a as u32, b as u32)); } _ => {} } } }
                if let Some(v) = t.get("Prev").and_then(Obj::num) { next.push(v as usize) }
                for (k, v) in t { self.trailer.entry(k).or_insert(v); }
            }
        }
        !self.x.is_empty() && self.trailer.contains_key("Root")
    }
    /// 교차 참조표가 깨졌을 때 파일 전체를 훑어 객체 위치를 다시 만든다.
    fn rebuild(&mut self) {
        self.x.clear(); self.stm.borrow_mut().clear(); let mut i = 0; let mut stms = vec![]; let mut root = None;
        while let Some(k) = find(&self.d, b" obj", i) {
            i = k + 4; let mut a = k; while a > 0 && self.d[a - 1].is_ascii_digit() { a -= 1 } if a == k || a == 0 { continue }
            let mut b = a; while b > 0 && ws(self.d[b - 1]) { b -= 1 } let e = b; while b > 0 && self.d[b - 1].is_ascii_digit() { b -= 1 } if b == e { continue }
            let Some(n) = std::str::from_utf8(&self.d[b..e]).ok().and_then(|s| s.parse::<u32>().ok()) else { continue };
            self.x.insert(n, Loc::Off(b));
            if let Some((_, o)) = self.ind(b) { if let Some(dc) = o.dict() { match dc.get("Type").and_then(Obj::name) { Some("ObjStm") => stms.push(n), Some("Catalog") => root = Some(n), Some("XRef") => { for (k, v) in dc.clone() { self.trailer.insert(k, v); } } _ => {} }
                if let Obj::Stream(dc, st, ..) = &o { if let Some(l) = dc.get("Length").and_then(Obj::num) { let e = st.saturating_add(l as usize); if e < self.d.len() && find(&self.d[e..(e + 20).min(self.d.len())], b"endstream", 0).is_some() { i = e } } } } }
        }
        let mut j = 0; while let Some(k) = find(&self.d, b"trailer", j) { j = k + 7; if let Some(Obj::Dict(t)) = (Lex { d: &self.d, p: j }).obj(0) { for (k, v) in t { self.trailer.insert(k, v); } } }
        if self.trailer.contains_key("Encrypt") { let _ = self.setup_crypt(); }
        for s in stms { let c = self.with_stm(s, |_, ix| ix.iter().map(|x| x.0).collect::<Vec<_>>()).unwrap_or_default(); for (k, n) in c.into_iter().enumerate() { self.x.entry(n).or_insert(Loc::Stm(s, k as u32)); } }
        if root.is_none() { root = self.x.keys().copied().find(|&n| self.get(n).dict().and_then(|d| d.get("Type")).and_then(Obj::name) == Some("Catalog")) }
        if let Some(r) = root { if !self.pages_ok() { self.trailer.insert("Root".into(), Obj::Ref(r, 0)); } }
    }
    fn ind(&self, off: usize) -> Option<(u32, Obj)> {
        let mut l = Lex { d: &self.d, p: off }; let n = l.uint()? as u32; let g = l.uint()? as u16; l.skip(); if !self.d.get(l.p..)?.starts_with(b"obj") { return None } l.p += 3;
        let o = l.obj(0)?; l.skip();
        if let Obj::Dict(d) = &o { if self.d[l.p.min(self.d.len())..].starts_with(b"stream") { l.p += 6; if l.at(0) == 13 { l.p += 1 } if l.at(0) == 10 { l.p += 1 } return Some((n, Obj::Stream(d.clone(), l.p, n, g))) } }
        Some((n, o))
    }
    fn with_stm<T>(&self, s: u32, f: impl FnOnce(&[u8], &[(u32, usize)]) -> T) -> Option<T> {
        if !self.stm.borrow().contains_key(&s) {
            let Some(Loc::Off(o)) = self.x.get(&s).copied() else { return None }; let (_, ob) = self.ind(o)?; let b = self.stream(&ob)?; let d = ob.dict()?;
            let n = self.res(d.get("N")?).num()? as usize; let first = self.res(d.get("First")?).num()? as usize; let mut l = Lex { d: &b, p: 0 }; let mut ix = vec![];
            for _ in 0..n { let (Some(a), Some(c)) = (l.uint(), l.uint()) else { break }; ix.push((a as u32, first + c as usize)) }
            self.stm.borrow_mut().insert(s, (b, ix));
        }
        let m = self.stm.borrow(); let (b, ix) = m.get(&s)?; Some(f(b, ix))
    }
    pub fn get(&self, n: u32) -> Obj {
        if !self.busy.borrow_mut().insert(n) { return Obj::Null }
        let r = match self.x.get(&n) {
            Some(Loc::Off(o)) => match self.ind(*o) { Some((m, o)) if m == n => self.dec_strings(o, n), _ => Obj::Null },
            Some(Loc::Stm(s, i)) => self.with_stm(*s, |b, ix| { let e = ix.get(*i as usize).filter(|e| e.0 == n).or_else(|| ix.iter().find(|e| e.0 == n)); e.and_then(|e| Lex { d: b, p: e.1 }.obj(0)) }).flatten().unwrap_or(Obj::Null),
            None => Obj::Null };
        self.busy.borrow_mut().remove(&n); r
    }
    pub fn res(&self, o: &Obj) -> Obj { let mut o = o.clone(); for _ in 0..16 { if let Obj::Ref(n, _) = o { o = self.get(n) } else { break } } o }
    pub fn key(&self, d: &Dict, k: &str) -> Obj { d.get(k).map(|o| self.res(o)).unwrap_or(Obj::Null) }
    fn raw(&self, d: &Dict, st: usize) -> Option<&[u8]> {
        let l = self.key(d, "Length").num().unwrap_or(0.0).max(0.0) as usize; let e = st.checked_add(l)?;
        if e <= self.d.len() && (l > 0 || self.d[st..].starts_with(b"endstream")) && find(&self.d[e..(e + 32).min(self.d.len())], b"endstream", 0).is_some() { return Some(&self.d[st..e]) }
        let mut e = find(&self.d, b"endstream", st).unwrap_or(self.d.len()); if e > st && self.d[e - 1] == 10 { e -= 1 } if e > st && self.d[e - 1] == 13 { e -= 1 } Some(&self.d[st..e])
    }
    pub fn stream(&self, o: &Obj) -> Option<Vec<u8>> { if let Obj::Stream(d, st, n, g) = o { self.raw_decode(d, *st, Some((*n, *g))) } else { None } }
    fn raw_decode(&self, d: &Dict, st: usize, id: Option<(u32, u16)>) -> Option<Vec<u8>> {
        let raw = self.raw(d, st)?; let ty = d.get("Type").and_then(Obj::name);
        let mut b: Vec<u8> = match (&self.crypt, id) { (Some(c), Some((n, g))) if ty != Some("XRef") => c.dec(raw, n, g), _ => raw.to_vec() };
        let list = |k: &str| match self.key(d, k) { Obj::Arr(a) => a.iter().map(|x| self.res(x)).collect(), Obj::Null => vec![], o => vec![o] };
        let (fs, ps) = (list("Filter"), list("DecodeParms"));
        for (i, f) in fs.iter().enumerate() { b = match f.name()? {
            "FlateDecode" | "Fl" => { let mut o = Vec::with_capacity(b.len() * 3); let r = flate2::read::ZlibDecoder::new(&b[..]).read_to_end(&mut o); if r.is_err() && o.is_empty() { flate2::read::DeflateDecoder::new(b.get(2..)?).read_to_end(&mut o).ok(); } self.predict(o, ps.get(i)) }
            "LZWDecode" | "LZW" => { let ec = ps.get(i).and_then(|p| p.dict()).and_then(|p| p.get("EarlyChange")).and_then(Obj::num).unwrap_or(1.0) as usize; self.predict(lzw(&b, ec), ps.get(i)) }
            "ASCIIHexDecode" | "AHx" => { let mut v = b"<".to_vec(); v.extend(&b); match (Lex { d: &v, p: 0 }).obj(0)? { Obj::Str(s) => s, _ => return None } }
            "ASCII85Decode" | "A85" => a85(&b), "RunLengthDecode" | "RL" => { let mut o = vec![]; let mut i = 0; while i < b.len() { let n = b[i] as usize; i += 1; if n < 128 { let e = (i + n + 1).min(b.len()); o.extend(&b[i..e]); i = e } else if n > 128 { if let Some(&c) = b.get(i) { o.extend(std::iter::repeat(c).take(257 - n)) } i += 1 } else { break } } o }
            "Crypt" => b, _ => return None } }
        Some(b)
    }
    fn predict(&self, b: Vec<u8>, p: Option<&Obj>) -> Vec<u8> {
        let Some(d) = p.and_then(|p| p.dict()) else { return b }; let g = |k: &str, v: f64| self.key(d, k).num().unwrap_or(v) as usize; let pr = g("Predictor", 1.0); if pr < 2 { return b }
        let (col, bpc, cols) = (g("Colors", 1.0).clamp(1, 32), g("BitsPerComponent", 8.0).clamp(1, 16), g("Columns", 1.0).clamp(1, 1 << 24)); let bpp = (col * bpc + 7) / 8; let rl = (col * bpc * cols + 7) / 8;
        if pr == 2 { let mut b = b; if bpc == 8 { for r in b.chunks_mut(rl) { for i in bpp..r.len() { r[i] = r[i].wrapping_add(r[i - bpp]) } } } return b }
        let mut o: Vec<u8> = Vec::with_capacity(b.len()); let mut prev = vec![0u8; rl];
        for r in b.chunks(rl + 1) { let t = r[0]; let mut c = r[1..].to_vec(); c.resize(rl, 0); for i in 0..rl { let a = if i >= bpp { c[i - bpp] } else { 0 }; let u = prev[i]; let ul = if i >= bpp { prev[i - bpp] } else { 0 };
            let v = match t { 1 => a, 2 => u, 3 => ((a as u16 + u as u16) / 2) as u8, 4 => { let p = a as i32 + u as i32 - ul as i32; let (x, y, z) = ((p - a as i32).abs(), (p - u as i32).abs(), (p - ul as i32).abs()); if x <= y && x <= z { a } else if y <= z { u } else { ul } } _ => 0 }; c[i] = c[i].wrapping_add(v) } o.extend(&c); prev = c }
        o
    }
    // ---- 암호 없이 열리는 보호 PDF ----
    fn setup_crypt(&mut self) -> Result<(), String> {
        if self.crypt.is_some() { return Ok(()) }
        let Some(e) = self.trailer.get("Encrypt").cloned() else { return Ok(()) }; let e = self.res(&e); let Some(e) = e.dict() else { return Ok(()) };
        let n = |k: &str| self.key(e, k).num().unwrap_or(0.0) as i64; let s = |k: &str| if let Obj::Str(s) = self.key(e, k) { s } else { vec![] };
        let (v, r, o, u, p) = (n("V"), n("R"), s("O"), s("U"), n("P") as i32);
        let mut aes = false; let mut len = if v == 1 { 5 } else { (n("Length").max(40) / 8) as usize };
        if v >= 4 { let nm = self.key(e, "StmF"); let cf = self.key(e, "CF"); let f = cf.dict().and_then(|c| c.get(nm.name().unwrap_or("StdCF"))).map(|x| self.res(x)); if let Some(f) = f.as_ref().and_then(|f| f.dict()) { aes = matches!(self.key(f, "CFM").name(), Some("AESV2") | Some("AESV3")); } if v == 4 { len = 16 } }
        const PAD: [u8; 32] = [0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01, 0x08, 0x2E, 0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80, 0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53, 0x69, 0x7A];
        let need = || "암호로 보호된 PDF입니다. 암호를 푼 파일로 다시 열어 주세요.".to_string();
        if v >= 5 {
            let ue = s("UE"); if u.len() < 48 || ue.len() < 32 { return Err(need()) } if hash_r(b"", &u[32..40], r) != u[..32] { return Err(need()) }
            let ik = hash_r(b"", &u[40..48], r); let key = aes_cbc(&ik, &[0; 16], &ue[..32], false); self.crypt = Some(Crypt { key, aes: true, v5: true }); return Ok(())
        }
        use md5::{Digest, Md5}; let len = len.clamp(5, 16);
        let id = self.key(&self.trailer, "ID"); let id0 = match id.arr().and_then(|a| a.first()) { Some(Obj::Str(s)) => s.clone(), _ => vec![] };
        let mut h = Md5::new(); h.update(PAD); h.update(&o[..o.len().min(32)]); h.update(p.to_le_bytes()); h.update(&id0); if r >= 4 && self.key(e, "EncryptMetadata") == Obj::Bool(false) { h.update([255; 4]) }
        let mut k = h.finalize().to_vec(); if r >= 3 { for _ in 0..50 { k = Md5::digest(&k[..len]).to_vec() } } k.truncate(len);
        let chk = if r == 2 { rc4(&k, &PAD) } else { let mut h = Md5::new(); h.update(PAD); h.update(&id0); let mut x = rc4(&k, &h.finalize()); for i in 1..20u8 { x = rc4(&k.iter().map(|b| b ^ i).collect::<Vec<_>>(), &x) } x };
        if u.len() < 16 || chk[..16] != u[..16] { return Err(need()) }
        self.crypt = Some(Crypt { key: k, aes, v5: false }); self.stm.borrow_mut().clear(); Ok(())
    }
    fn dec_strings(&self, o: Obj, n: u32) -> Obj {
        let Some(c) = &self.crypt else { return o }; if let Some(Obj::Ref(e, _)) = self.trailer.get("Encrypt") { if *e == n { return o } }
        fn go(c: &Crypt, o: Obj, n: u32) -> Obj { match o { Obj::Str(s) => Obj::Str(c.dec(&s, n, 0)), Obj::Arr(a) => Obj::Arr(a.into_iter().map(|x| go(c, x, n)).collect()), Obj::Dict(d) => Obj::Dict(d.into_iter().map(|(k, v)| (k, go(c, v, n))).collect()), Obj::Stream(d, a, b, g) => Obj::Stream(d.into_iter().map(|(k, v)| (k, go(c, v, n))).collect(), a, b, g), o => o } }
        go(c, o, n)
    }
}
fn rc4(k: &[u8], d: &[u8]) -> Vec<u8> { let mut s: Vec<u8> = (0..=255).collect(); let mut j = 0usize; for i in 0..256 { j = (j + s[i] as usize + k[i % k.len()] as usize) & 255; s.swap(i, j) } let (mut i, mut j) = (0usize, 0usize); d.iter().map(|b| { i = (i + 1) & 255; j = (j + s[i] as usize) & 255; s.swap(i, j); b ^ s[(s[i] as usize + s[j] as usize) & 255] }).collect() }
fn aes_cbc(k: &[u8], iv: &[u8; 16], d: &[u8], unpad: bool) -> Vec<u8> {
    use cbc::cipher::{block_padding::NoPadding, BlockDecryptMut, KeyIvInit}; let n = d.len() / 16 * 16; let mut b = d[..n].to_vec();
    if k.len() == 32 { cbc::Decryptor::<aes::Aes256>::new(k.into(), iv.into()).decrypt_padded_mut::<NoPadding>(&mut b).ok(); } else { cbc::Decryptor::<aes::Aes128>::new(k.into(), iv.into()).decrypt_padded_mut::<NoPadding>(&mut b).ok(); }
    if unpad { if let Some(&p) = b.last() { if p >= 1 && p <= 16 && p as usize <= b.len() { b.truncate(b.len() - p as usize) } } } b
}
fn hash_r(pw: &[u8], salt: &[u8], r: i64) -> Vec<u8> {
    use cbc::cipher::{block_padding::NoPadding, BlockEncryptMut, KeyIvInit}; use sha2::{Digest, Sha256, Sha384, Sha512};
    let mut k = Sha256::new().chain_update(pw).chain_update(salt).finalize().to_vec(); if r < 6 { return k }
    let mut i = 0; loop { let one: Vec<u8> = [pw, &k].concat(); let mut b = one.repeat(64); let n = b.len(); cbc::Encryptor::<aes::Aes128>::new(k[..16].into(), k[16..32].into()).encrypt_padded_mut::<NoPadding>(&mut b, n).ok();
        k = match b[..16].iter().map(|&x| x as u32).sum::<u32>() % 3 { 0 => Sha256::digest(&b).to_vec(), 1 => Sha384::digest(&b).to_vec(), _ => Sha512::digest(&b).to_vec() }; i += 1; if i >= 64 && *b.last().unwrap() as usize <= i - 32 { break } }
    k.truncate(32); k
}
impl Crypt { fn dec(&self, d: &[u8], n: u32, g: u16) -> Vec<u8> { use md5::{Digest, Md5};
    let k = if self.v5 { self.key.clone() } else { let mut h = Md5::new(); h.update(&self.key); h.update(&n.to_le_bytes()[..3]); h.update(g.to_le_bytes()); if self.aes { h.update(b"sAlT") } h.finalize()[..(self.key.len() + 5).min(16)].to_vec() };
    if self.aes { if d.len() < 32 { return vec![] } aes_cbc(&k, d[..16].try_into().unwrap(), &d[16..], true) } else { rc4(&k, d) } } }
fn a85(b: &[u8]) -> Vec<u8> { let mut o = vec![]; let (mut v, mut n) = (0u32, 0); for &c in b { match c { b'~' => break, b'z' if n == 0 => o.extend([0; 4]), b'!'..=b'u' => { v = v.wrapping_mul(85).wrapping_add((c - 33) as u32); n += 1; if n == 5 { o.extend(v.to_be_bytes()); v = 0; n = 0 } } _ => {} } } if n > 1 { for _ in n..5 { v = v.wrapping_mul(85).wrapping_add(84) } o.extend(&v.to_be_bytes()[..n - 1]) } o }
fn lzw(b: &[u8], ec: usize) -> Vec<u8> {
    let mut o: Vec<u8> = vec![]; let mut t: Vec<(usize, usize)> = vec![]; let (mut acc, mut nb, mut w) = (0u32, 0, 9); let mut prev: Option<(usize, usize)> = None;
    for &c in b { acc = acc << 8 | c as u32; nb += 8; if nb < w { continue } let code = ((acc >> (nb - w)) & ((1 << w) - 1)) as usize; nb -= w; acc &= (1 << nb) - 1;
        if code == 256 { t.clear(); w = 9; prev = None; continue } if code == 257 { break }
        let s = o.len(); if code < 256 { o.push(code as u8) } else if let Some(&(a, l)) = t.get(code - 258) { for i in 0..l { let x = o[a + i]; o.push(x) } } else if let Some((a, l)) = prev { for i in 0..l { let x = o[a + i]; o.push(x) } let x = o[s]; o.push(x) } else { break }
        if let Some((a, l)) = prev { t.push((a, l + 1)) } prev = Some((s, o.len() - s)); let n = 258 + t.len() + ec + if prev.is_some() { 0 } else { 0 }; w = if n >= 2048 { 12 } else if n >= 1024 { 11 } else if n >= 512 { 10 } else { 9 } }
    o
}
