//! PRC 파일 구조·재질·부품 트리를 읽어 공통 장면으로 바꾼다. 공개 규격 초안 SC2N570(PRC 8137)을 보고 직접 작성했다.
use crate::{prc_geom::*, prc_tess::*, scene::*};
use glam::{DMat3, DMat4, DVec3, Vec2, Vec3};
use std::{collections::HashMap, io::Read};
type Uid = [u32; 4];
#[derive(Clone, Default)] struct Base { name: String, id: u32, attrs: Vec<(String, String)>, gfx: Gfx }
#[derive(Clone)] struct Style { mat: bool, idx: Option<u32>, alpha: f32, width: f64 }
#[derive(Clone)] enum Mat { Gen([Option<u32>; 4], f64, f64), Tex(Option<u32>, Option<u32>) }
#[derive(Clone, Default)] struct Item { b: Base, cs: Option<u32>, tess: Option<u32>, body: Option<(u32, u32)>, pts: Vec<DVec3>, kids: Vec<Item>, helper: bool }
#[derive(Clone, Default)] struct Mk { b: Base, kind: u32, tess: Option<u32> }
#[derive(Default)] struct Part { b: Base, items: Vec<Item>, mk: Vec<Mk> }
#[derive(Default)] struct Prod { b: Base, part: Option<u32>, proto: Option<(Uid, u32)>, ext: Option<(Uid, u32)>, sons: Vec<u32>, loc: Option<DMat4>, mk: Vec<Mk>, unit: f64 }
#[derive(Default)] struct Fs { id: Uid, colors: Vec<[f32; 3]>, pics: Vec<Option<usize>>, texd: Vec<Option<u32>>, mats: Vec<Mat>, styles: Vec<Style>, cs: Vec<DMat4>, parts: Vec<Part>, prods: Vec<Prod>, root: Option<u32>, tess: Vec<Tess>, ctx: Vec<Ctx> }
struct Out { sc: Scene, mats: HashMap<(usize, Option<u32>, bool), usize>, mesh: HashMap<(usize, u32), Vec<(usize, Vec<Option<u32>>)>>, bodies: HashMap<(usize, u32, u32), Option<(usize, Vec<Option<u32>>)>> }

fn inflate(d: &[u8]) -> Vec<u8> { let mut o = vec![]; let _ = flate2::read::ZlibDecoder::new(d).take(2 << 30).read_to_end(&mut o); o }
fn le(d: &[u8], i: usize) -> R<usize> { d.get(i..i + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize).ok_or_else(|| "PRC 머리말이 짧습니다".into()) }
fn uid(d: &[u8], i: usize) -> R<Uid> { Ok([le(d, i)? as u32, le(d, i + 4)? as u32, le(d, i + 8)? as u32, le(d, i + 12)? as u32]) }
fn cuid(b: &mut Bits) -> R<Uid> { Ok([b.u32()?, b.u32()?, b.u32()?, b.u32()?]) }

fn title(b: &mut Bits) -> R<String> { const T: [&str; 18] = ["제목", "주제", "만든 사람", "키워드", "설명", "양식", "마지막 저장한 사람", "수정 번호", "편집 시간", "마지막 인쇄", "만든 날짜", "마지막 저장 날짜", "쪽 수", "단어 수", "글자 수", "미리 보기", "만든 프로그램", "보안"]; if b.bit()? { let i = b.u32()?; Ok(T.get((i as usize).wrapping_sub(2)).map(|s| s.to_string()).unwrap_or_else(|| format!("속성 {i}"))) } else { b.str() } }
fn attrs(b: &mut Bits) -> R<Vec<(String, String)>> {
    let n = b.count(3)?; let mut o = vec![]; for _ in 0..n { if b.u32()? != 201 { return err("속성 자료가 잘못됐습니다") } let t = title(b)?; let k = b.count(2)?; for _ in 0..k { let s = title(b)?; let v = match b.u32()? { 1 => b.i32()?.to_string(), 2 => { let v = b.f64()?; format!("{}", (v * 1e9).round() / 1e9) } 3 => { let t = b.u32()? as i64; let (y, m, d) = date(t); format!("{y}-{m:02}-{d:02}") } 4 => b.str()?, _ => String::new() }; if !t.starts_with("__PRC_") && !s.starts_with("__PRC_") && !v.is_empty() { o.push((if s.is_empty() || s == t { t.clone() } else if t.is_empty() { s } else { format!("{t} / {s}") }, v)) } } } Ok(o)
}
fn date(t: i64) -> (i64, i64, i64) { let z = t.div_euclid(86400) + 719468; let e = z.div_euclid(146097); let d = z.rem_euclid(146097); let y = (d - d / 1460 + d / 36524 - d / 146096) / 365; let q = d - (365 * y + y / 4 - y / 100); let m = (5 * q + 2) / 153; let mo = if m < 10 { m + 3 } else { m - 9 }; (y + e * 400 + (mo <= 2) as i64, mo, q - (153 * m + 2) / 5 + 1) }
fn skip_attr(b: &mut Bits) -> R<()> { attrs(b).map(|_| ()) }
fn plain(b: &mut Bits) -> R<Base> { let a = attrs(b)?; if !b.bit()? { b.name = b.str()? } Ok(Base { name: b.name.clone(), attrs: a, ..Default::default() }) }
/// 참조 번호가 있는 항목
fn refd(b: &mut Bits) -> R<Base> { let mut x = plain(b)?; b.u32()?; b.u32()?; x.id = b.u32()?; Ok(x) }
fn gfx(b: &mut Bits) -> R<Gfx> { if !b.bit()? { b.gfx = Gfx { layer: b.idx()?, style: b.idx()?, beh: b.u8()? as u32 | (b.u8()? as u32) << 8 } } Ok(b.gfx) }
fn based(b: &mut Bits) -> R<Base> { let mut x = refd(b)?; x.gfx = gfx(b)?; Ok(x) }
fn cart(b: &mut Bits) -> R<DMat4> {
    if b.u32()? == 207 { let mut m = [0.; 16]; for x in &mut m { *x = b.f64()? } return Ok(DMat4::from_cols_array(&m)) }
    let k = b.u8()?; let mut o = DVec3::ZERO; let mut r = DMat3::IDENTITY; if k & 1 != 0 { o = b.v3()? } if k & 0x20 != 0 { r = DMat3::from_cols(b.v3()?, b.v3()?, b.v3()?) } else if k & 2 != 0 { let (x, y) = (b.v3()?, b.v3()?); r = DMat3::from_cols(x, y, if k & 4 != 0 { y.cross(x) } else { x.cross(y) }) } else if k & 4 != 0 { r.z_axis = -r.z_axis }
    if k & 0x10 != 0 { let s = b.v3()?; r = r * DMat3::from_diagonal(s) } else if k & 8 != 0 { r = r * b.f64()? } let mut m = DMat4::from_translation(o) * DMat4::from_mat3(r); if k & 0x40 != 0 { let (x, y, z, w) = (b.f64()?, b.f64()?, b.f64()?, b.f64()?); m.x_axis.w = x; m.y_axis.w = y; m.z_axis.w = z; m.w_axis.w = w } Ok(m)
}
fn schema(b: &mut Bits) -> R<()> { let n = b.count(2)?; for _ in 0..n { b.u32()?; b.u32s()?; } Ok(()) }

fn globals(b: &mut Bits, f: &mut Fs, files: &[&[u8]], sc: &mut Scene) -> R<()> {
    schema(b)?; if b.u32()? != 303 { return err("공통 자료의 시작이 잘못됐습니다") } plain(b)?; let n = b.count(4)?; let save = b.clone(); // 참조 파일 구조의 식별자
    let r = globals2(b, f, files, sc, n); if r.is_err() && n > 0 { *b = save; f.colors.clear(); f.styles.clear(); f.mats.clear(); f.pics.clear(); f.texd.clear(); f.cs.clear(); return globals2(b, f, files, sc, 0) } r
}
fn globals2(b: &mut Bits, f: &mut Fs, files: &[&[u8]], sc: &mut Scene, refs: usize) -> R<()> {
    for _ in 0..refs { cuid(b)?; } b.f64()?; b.f64()?; b.str()?; let n = b.count(3)?; for _ in 0..n { b.str()?; b.u32()?; let k = b.count(9)?; for _ in 0..k { b.u32()?; b.u8()?; } }
    let n = b.count(6)?; for _ in 0..n { let c = b.v3()?; f.colors.push(c.as_vec3().clamp(Vec3::ZERO, Vec3::ONE).to_array()) }
    let n = b.count(5)?; for i in 0..n { b.u32()?; plain(b)?; let fm = b.i32()?; let k = b.idx()?; let (w, h) = (b.u32()?, b.u32()?); let t = k.and_then(|k| files.get(k as usize)).and_then(|d| picture(d, fm, w, h, i)); f.pics.push(t.map(|t| { sc.textures.push(t); sc.textures.len() - 1 })) }
    let n = b.count(5)?; for _ in 0..n { let p = texdef(b)?; f.texd.push(p) }
    let n = b.count(5)?; for _ in 0..n { match b.u32()? { 702 => { refd(b)?; let c = [b.idx()?, b.idx()?, b.idx()?, b.idx()?]; let s = b.f64()?; let a = [b.f64()?, b.f64()?, b.f64()?, b.f64()?]; f.mats.push(Mat::Gen(c, s, a[1])) } 711 => { refd(b)?; let (m, t) = (b.idx()?, b.idx()?); b.u32()?; b.u32()?; f.mats.push(Mat::Tex(m, t)) } _ => return err("재질 자료가 잘못됐습니다") } }
    let n = b.count(5)?; for _ in 0..n { b.u32()?; refd(b)?; b.f64s()?; b.f64()?; b.bit()?; }
    let n = b.count(5)?; for _ in 0..n { if b.u32()? != 701 { return err("스타일 자료가 잘못됐습니다") } refd(b)?; let width = b.f64()?; b.bit()?; b.u32()?; let mat = b.bit()?; let idx = b.idx()?; let alpha = if b.bit()? { b.u8()? as f32 / 255. } else { 1. }; for _ in 0..3 { if b.bit()? { b.u8()?; } } f.styles.push(Style { mat, idx, alpha, width }) }
    let n = b.count(5)?; for _ in 0..n { let k = b.u32()?; refd(b)?; b.u32()?; match k { 723 => { b.f64()?; b.bit()?; b.u32()?; } 724 => { let n = b.count(9)?; for _ in 0..n { b.v2()?; b.v2()?; b.f64()?; b.u32()?; } } 725 => { b.bit()?; b.u32()?; } 726 => { b.v2()?; tess(b)?; } _ => return err("무늬 자료가 잘못됐습니다") } }
    let n = b.count(5)?; for _ in 0..n { b.u32()?; based(b)?; b.u32()?; b.u32()?; let m = cart(b)?; b.user()?; f.cs.push(m) } Ok(())
}
fn picture(d: &[u8], fm: i32, w: u32, h: u32, i: usize) -> Option<Texture> { let name = format!("그림 {}", i + 1); if fm < 2 { let im = image::load_from_memory(d).ok()?.to_rgba8(); return Some(Texture { name, w: im.width(), h: im.height(), rgba: im.into_raw() }) } let k = [3, 4, 1, 2][(fm as usize).checked_sub(2).filter(|k| *k < 4)?]; if w == 0 || h == 0 || w > 16384 || h > 16384 { return None } let p = inflate(d); let n = (w * h) as usize; if p.len() < n * k { return None } let rgba = p[..n * k].chunks_exact(k).flat_map(|c| match k { 3 => [c[0], c[1], c[2], 255], 4 => [c[0], c[1], c[2], c[3]], 1 => [c[0], c[0], c[0], 255], _ => [c[0], c[0], c[0], c[1]] }).collect(); Some(Texture { name, w, h, rgba }) }
fn texdef(b: &mut Bits) -> R<Option<u32>> {
    b.u32()?; refd(b)?; let p = b.idx()?; let dim = b.u8()?; if b.i32()? == 3 { b.i32()?; if b.bit()? { cart(b)?; } } b.u32()?; b.f64s()?; let n = b.count(8)?; for _ in 0..n { b.u8()?; } if b.i32()? == 3 { for _ in 0..4 { b.f64()?; } } for _ in 0..2 { if b.i32()? != 0 { b.i32()?; } }
    if b.u8()? & 2 != 0 { b.i32()?; b.f64()?; } b.i32()?; if dim > 1 { b.i32()?; } if dim > 2 { b.i32()?; } if b.bit()? { b.u32()?; b.bit()?; b.bit()?; b.bit()?; let k = b.u8()?; if k & 1 != 0 { b.v2()?; } if k & 0x22 != 0 { b.v2()?; b.v2()?; } if k & 0x10 != 0 { b.v2()?; } else if k & 8 != 0 { b.f64()?; } if k & 0x40 != 0 { for _ in 0..3 { b.f64()?; } } } Ok(p)
}
fn item(b: &mut Bits, d: u32) -> R<Item> {
    if d > 100 { return err("묶음이 너무 깊습니다") } let k = b.u32()?; if !(231..=240).contains(&k) { return err(format!("알 수 없는 형상 항목({k})입니다")) } let mut i = Item { b: based(b)?, cs: b.idx()?, tess: b.idx()?, ..Default::default() };
    match k { 232 => { if b.bit()? { i.body = b.idx()?.zip(b.idx()?) } b.bit()?; } 233 | 235 => { if b.bit()? { i.body = b.idx()?.zip(b.idx()?) } i.helper = k == 235 } 234 => { if b.bit()? { b.v3()?; } b.v3()?; i.helper = true } 236 => { let n = b.count(6)?; for _ in 0..n { i.pts.push(b.v3()?) } } 237 => { b.bit()?; } 239 => { let n = b.count(9)?; for _ in 0..n { i.kids.push(item(b, d + 1)?) } } 240 => { cart(b)?; i.helper = true } _ => {} } b.user()?; Ok(i)
}
fn rf(b: &mut Bits) -> R<u32> { b.u32()?; b.u32()?; if !b.bit()? { cuid(b)?; } b.u32() }
fn rfs(b: &mut Bits) -> R<()> { let n = b.count(4)?; for _ in 0..n { rf(b)?; } Ok(()) }
fn ent_ref(b: &mut Bits) -> R<()> { based(b)?; b.u32()?; if b.bit()? { if b.peek_u32() == Some(206) { b.u32()?; b.u32()?; if b.bit()? { if !b.bit()? { cuid(b)?; } b.u32()?; b.u32()?; b.u32s()?; } } else { rf(b)?; } } Ok(()) }
fn annot(b: &mut Bits, d: u32) -> R<()> { if d > 50 { return err("주석이 너무 깊습니다") } let k = b.u32()?; based(b)?; match k { 504 => { rf(b)?; } 505 => { let n = b.count(4)?; for _ in 0..n { annot(b, d + 1)? } } 506 => rfs(b)?, _ => return err(format!("알 수 없는 주석({k})입니다")) } b.user() }
fn markups(b: &mut Bits, o: &mut Vec<Mk>) -> R<()> {
    let n = b.count(9)?; for _ in 0..n { b.u32()?; ent_ref(b)?; if b.peek_u32().map(|k| k == 205 || k == 206).unwrap_or(false) { rf(b)?; } for _ in 0..4 { b.bit()?; } b.user()? }
    let n = b.count(9)?; for _ in 0..n { b.u32()?; let bs = based(b)?; rfs(b)?; rfs(b)?; let t = b.idx()?; b.user()?; o.push(Mk { b: bs, kind: 100, tess: t }) }
    let n = b.count(9)?; for _ in 0..n { if b.u32()? != 502 { return err("치수 자료가 잘못됐습니다") } let bs = based(b)?; let kind = b.u32()?; b.u32()?; rfs(b)?; rfs(b)?; let t = b.idx()?; b.user()?; o.push(Mk { b: bs, kind, tess: t }) }
    let n = b.count(9)?; for _ in 0..n { annot(b, 0)? } Ok(())
}
fn filter(b: &mut Bits) -> R<()> { b.u32()?; refd(b)?; b.bit()?; b.bit()?; b.u32s()?; b.bit()?; let n = b.count(9)?; for _ in 0..n { b.u32()?; ent_ref(b)?; b.user()? } b.user() }
fn scene_par(b: &mut Bits) -> R<()> {
    b.u32()?; refd(b)?; b.bit()?; let n = b.count(9)?; for _ in 0..n { let k = b.u32()?; refd(b)?; for _ in 0..4 { b.u32()?; } match k { 731 => {} 732 => { b.v3()?; b.v3()?; } 733 => { b.v3()?; b.f64()?; } 734 => { b.v3()?; b.v3()?; b.v3()?; b.f64()?; b.f64()?; } _ => return err("조명 자료가 잘못됐습니다") } }
    if b.bit()? { b.u32()?; refd(b)?; b.bit()?; for _ in 0..3 { b.v3()?; } for _ in 0..6 { b.f64()?; } } if b.bit()? { b.v3()?; } let n = b.count(9)?; let mut c = Ctx::default(); for _ in 0..n { c.surf(b, &skip_attr)?; } b.u32()?; b.u32()?; let n = b.count(2)?; for _ in 0..n { b.u32()?; b.u32()?; } b.bit()?; Ok(())
}
fn view(b: &mut Bits) -> R<()> { if b.u32()? != 501 { return err("보기 자료가 잘못됐습니다") } based(b)?; rfs(b)?; Ctx::default().surf(b, &skip_attr)?; if b.bit()? { scene_par(b)? } for _ in 0..3 { b.bit()?; } rfs(b)?; let n = b.count(9)?; for _ in 0..n { filter(b)? } b.user() }
fn part(b: &mut Bits, p: &mut Part) -> R<()> { b.u32()?; p.b = based(b)?; b.v3()?; b.v3()?; let n = b.count(9)?; for _ in 0..n { p.items.push(item(b, 0)?) } markups(b, &mut p.mk)?; let n = b.count(9)?; for _ in 0..n { view(b)? } b.user() }
fn prod(b: &mut Bits, me: Uid, p: &mut Prod) -> R<()> {
    b.u32()?; p.b = based(b)?; p.part = b.idx()?; let r = |b: &mut Bits| -> R<Option<(Uid, u32)>> { let Some(i) = b.idx()? else { return Ok(None) }; let u = if b.bit()? { me } else { cuid(b)? }; Ok(Some((u, i))) }; p.proto = r(b)?; p.ext = r(b)?; p.sons = b.u32s()?; b.u8()?; b.bit()?; p.unit = b.f64()?; b.u8()?; b.i32()?;
    if b.bit()? { p.loc = Some(cart(b)?) } let n = b.count(9)?; for _ in 0..n { b.u32()?; ent_ref(b)?; b.user()? } markups(b, &mut p.mk)?; let n = b.count(9)?; for _ in 0..n { view(b)? } if b.bit()? { filter(b)? } let n = b.count(9)?; for _ in 0..n { filter(b)? } let n = b.count(9)?; for _ in 0..n { scene_par(b)? } b.user()
}
/// 읽다가 막히면 다음 항목의 시작 번호를 찾아 건너뛴다
fn seek(b: &mut Bits, ks: &[u32], test: &mut dyn FnMut(&mut Bits) -> bool) -> bool { let from = b.p; let end = (b.d.len() * 8).min(from + (1 << 26)); for p in from..end { b.p = p; if b.peek_u32().map(|k| ks.contains(&k)).unwrap_or(false) { let mut c = b.clone(); if test(&mut c) { return true } } } b.p = from; false }
fn tree(b: &mut Bits, f: &mut Fs, w: &mut Vec<String>) -> R<()> {
    if b.u32()? != 304 { return err("부품 트리의 시작이 잘못됐습니다") } plain(b)?; let me = f.id; let n = b.count(20)?; let mut lost = false;
    for i in 0..n { let mut p = Part::default(); let r = part(b, &mut p); f.parts.push(p); if let Err(e) = r { w.push(format!("부품 정의의 부가 자료를 다 읽지 못했습니다({e}).")); let last = i + 1 == n; let ok = seek(b, if last { &[310, 308] } else { &[311, 309] }, &mut |c| if last { prod(c, me, &mut Prod::default()).is_ok() } else { part(c, &mut Part::default()).is_ok() }); if last { lost = !ok; if ok { /* 개수는 끝까지 읽어서 정한다 */ while !b.left() < 9 { let mut p = Prod::default(); let s = b.p; if prod(b, me, &mut p).is_err() { b.p = s; break } f.prods.push(p) } } } else if !ok { return err("부품 정의를 읽지 못했습니다") } if last { if lost { return err("부품 목록을 읽지 못했습니다") } return internal(b, f) } } }
    let n = b.count(20)?; for i in 0..n { let mut p = Prod::default(); let r = prod(b, me, &mut p); f.prods.push(p); if let Err(e) = r { w.push(format!("부품 목록의 부가 자료를 다 읽지 못했습니다({e}).")); if i + 1 == n { return Ok(()) } if !seek(b, &[310, 308], &mut |c| prod(c, me, &mut Prod::default()).is_ok()) { return err("부품 목록을 읽지 못했습니다") } } } internal(b, f)
}
fn internal(b: &mut Bits, f: &mut Fs) -> R<()> { if b.u32()? == 302 { plain(b)?; b.u32()?; f.root = b.idx()?; } Ok(()) }
fn tessels(b: &mut Bits, f: &mut Fs, w: &mut Vec<String>) -> R<()> {
    if b.u32()? != 305 { return err("표시 형상의 시작이 잘못됐습니다") } plain(b)?; let n = b.count(9)?;
    for i in 0..n { let s = b.p; match tess(b) { Ok(t) => f.tess.push(t), Err(e) => { b.p = s + 10; w.push(format!("표시 형상 {}번을 읽지 못했습니다: {e}", i + 1)); f.tess.push(Tess::Bad(e)); if i + 1 < n && !seek(b, &[172, 173, 175, 176], &mut |c| matches!(tess(c), Ok(Tess::Tri(ref t)) if t.tris.len() > 1) ) { while f.tess.len() < n { f.tess.push(Tess::Bad("앞의 형상을 읽지 못했습니다".into())) } return Ok(()) } } } } Ok(())
}
fn geometry(b: &mut Bits, f: &mut Fs) -> R<()> { if b.u32()? != 306 { return err("정밀 형상의 시작이 잘못됐습니다") } plain(b)?; let n = b.count(9)?; for _ in 0..n { f.ctx.push(Ctx::default()); b.u32()?; plain(b)?; b.u8()?; b.f64()?; b.f64()?; if b.bit()? { b.f64()?; } if b.bit()? { b.f64()?; } let k = b.count(9)?; let c = f.ctx.last_mut().unwrap(); for _ in 0..k { c.body(b, &skip_attr)? } } Ok(()) }
fn extra(b: &mut Bits, f: &mut Fs) -> R<()> { if b.u32()? != 307 { return Ok(()) } plain(b)?; let n = b.count(2)?; for i in 0..n { let k = b.count(1)?; for _ in 0..k { if matches!(b.u32()?, 155 | 156 | 173) { b.f64()?; } } b.gfx = Gfx::default(); let t = b.u32()?; for _ in 0..t { b.u32()?; let m = b.count(1)?; let mut v = vec![]; for _ in 0..m { v.push(if b.bit()? { Some(gfx(b)?) } else { None }) } if let Some(c) = f.ctx.get_mut(i) { for (f, g) in c.bodies.iter_mut().flat_map(|x| x.faces.iter_mut()).zip(v) { f.gfx = g } } } } Ok(()) }

pub fn load(d: &[u8]) -> Result<Scene, String> {
    if !d.starts_with(b"PRC") { return err("PRC 파일이 아닙니다") } let n = le(d, 43)?; if n == 0 || n > 100_000 { return err("PRC 파일 구조 수가 잘못됐습니다") } let mut at = 47; let mut fo: Vec<(Uid, Vec<usize>)> = vec![];
    for _ in 0..n { let u = uid(d, at)?; let k = le(d, at + 20)?; if k > 64 { return err("PRC 구간 수가 잘못됐습니다") } fo.push((u, (0..k).map(|j| le(d, at + 24 + j * 4)).collect::<R<_>>()?)); at += 24 + k * 4 } let model = le(d, at)?;
    let mut sc = Scene::default(); sc.materials.push(Material::default()); let mut fs: Vec<Fs> = vec![]; let mut w = vec![];
    for (id, off) in &fo {
        let mut f = Fs { id: *id, ..Default::default() }; let Some(h) = off.first().and_then(|&o| d.get(o..)) else { w.push("파일 구조의 위치가 잘못됐습니다.".into()); fs.push(f); continue }; let mut files = vec![]; let mut p = 47; for _ in 0..le(h, 43).unwrap_or(0).min(10_000) { let Ok(k) = le(h, p) else { break }; let Some(x) = h.get(p + 4..p + 4 + k) else { break }; files.push(x); p += 4 + k }
        let sec: Vec<Vec<u8>> = crate::u3d::par_map((1..6).collect(), |i: usize| off.get(i).and_then(|&o| d.get(o..)).map(inflate).unwrap_or_default());
        if let Err(e) = globals(&mut Bits::new(&sec[0]), &mut f, &files, &mut sc) { w.push(format!("색·재질 자료를 다 읽지 못했습니다({e}).")) } if let Err(e) = tree(&mut Bits::new(&sec[1]), &mut f, &mut w) { w.push(format!("부품 트리를 다 읽지 못했습니다({e}).")) } if let Err(e) = tessels(&mut Bits::new(&sec[2]), &mut f, &mut w) { w.push(format!("표시 형상을 읽지 못했습니다({e}).")) }
        if sec[3].len() > 8 { let _ = geometry(&mut Bits::new(&sec[3]), &mut f).and_then(|_| extra(&mut Bits::new(&sec[4]), &mut f)); } fs.push(f);
    }
    let mut roots: Vec<(usize, u32)> = vec![]; let find = |u: &Uid| fs.iter().position(|f| f.id == *u); let ms = d.get(model..).map(inflate).unwrap_or_default(); let mut b = Bits::new(&ms); let mut unit = None;
    let _ = (|| -> R<()> { schema(&mut b)?; b.u32()?; plain(&mut b)?; b.bit()?; unit = Some(b.f64()?); let n = b.count(6)?; for _ in 0..n { let u = cuid(&mut b)?; let i = b.idx()?; let on = b.bit()?; if let (Some(f), Some(i)) = (find(&u), i) { if on || n == 1 { roots.push((f, i)) } } } Ok(()) })();
    roots.retain(|r| fs[r.0].prods.len() > r.1 as usize); if roots.is_empty() { for (i, f) in fs.iter().enumerate() { if let Some(r) = f.root.filter(|r| (*r as usize) < f.prods.len()) { roots.push((i, r)) } else { let son: std::collections::HashSet<u32> = f.prods.iter().flat_map(|p| p.sons.clone()).collect(); for k in 0..f.prods.len() as u32 { if !son.contains(&k) { roots.push((i, k)) } } } } }
    let mut o = Out { sc, mats: HashMap::new(), mesh: HashMap::new(), bodies: HashMap::new() }; for (f, i) in &roots { place(&fs, *f, *i, None, Inh::default(), &mut o, &mut vec![], &mut w) }
    if roots.is_empty() { for (fi, f) in fs.iter().enumerate() { for p in &f.parts { put_part(&fs, fi, p, None, Inh::default(), &mut o, &mut w) } for t in 0..if f.parts.is_empty() { f.tess.len() } else { 0 } { let n = o.sc.add_node(&format!("형상 {}", t + 1), None, DMat4::IDENTITY, NodeKind::Model); put_tess(&fs, fi, t as u32, n, None, &mut o, None) } } }
    let mut sc = o.sc; let u = unit.or_else(|| roots.first().map(|r| fs[r.0].prods[r.1 as usize].unit)).filter(|u| *u > 0. && u.is_finite()); sc.unit_m = u.map(|u| u / 1000.); if fs.iter().flat_map(|f| &f.tess).any(|t| matches!(t, Tess::Tri(t) if t.approx)) { w.push("압축 저장된 형상이라 원본과 미세한 차이가 있을 수 있습니다.".into()) }
    w.sort(); w.dedup(); let extra = w.len().saturating_sub(20); w.truncate(20); if extra > 0 { w.push(format!("같은 종류의 알림이 {extra}개 더 있습니다.")) } sc.warnings = w;
    if sc.meshes.is_empty() { return err(sc.warnings.first().cloned().unwrap_or_else(|| "표시할 형상이 없습니다.".into())) } Ok(sc)
}
/// 부모에게서 물려받는 스타일
#[derive(Clone, Copy, Default)] struct Inh { style: Option<(usize, u32)>, force: bool }
impl Inh { fn with(self, f: usize, g: &Gfx) -> Inh { if self.force { return self } let Some(s) = g.style else { return self }; Inh { style: Some((f, s)), force: g.beh & 0x10 != 0 && g.beh & 8 == 0 } } }
#[allow(clippy::too_many_arguments)]
fn place(fs: &[Fs], f: usize, i: u32, par: Option<usize>, inh: Inh, o: &mut Out, path: &mut Vec<(usize, u32)>, w: &mut Vec<String>) {
    if path.contains(&(f, i)) || path.len() > 200 || o.sc.nodes.len() > 2_000_000 { return } let Some(p) = fs[f].prods.get(i as usize) else { return }; if p.b.gfx.beh & 0x2000 != 0 { return } path.push((f, i));
    let mut src = vec![(f, i)]; { let mut c = p; loop { let Some((u, k)) = c.proto.or(c.ext) else { break }; let Some(g) = fs.iter().position(|x| x.id == u) else { w.push("다른 파일에 있는 부품을 찾지 못했습니다.".into()); break }; if src.contains(&(g, k)) || src.len() > 50 { break } let Some(q) = fs[g].prods.get(k as usize) else { break }; src.push((g, k)); c = q } }
    let get = |x: &(usize, u32)| &fs[x.0].prods[x.1 as usize]; let loc = src.iter().find_map(|x| get(x).loc).unwrap_or(DMat4::IDENTITY); let part = src.iter().find_map(|x| get(x).part.and_then(|k| fs[x.0].parts.get(k as usize)).map(|q| (x.0, q))); let sons = src.iter().find(|x| !get(x).sons.is_empty()).copied();
    let name = src.iter().map(|x| get(x).b.name.as_str()).chain(part.map(|p| p.1.b.name.as_str())).find(|s| !s.trim().is_empty()).unwrap_or("이름 없음").to_string(); let id = o.sc.add_node(&name, par, loc, NodeKind::Group); o.sc.nodes[id].visible = p.b.gfx.beh & 1 != 0; for x in &src { let m = &mut o.sc.nodes[id].meta; m.extend(get(x).b.attrs.iter().cloned()) }
    let g = src.iter().rev().fold(inh, |h, x| h.with(x.0, &get(x).b.gfx)); if let Some((pf, q)) = part { put_part(fs, pf, q, Some(id), g, o, w) } if let Some((sf, si)) = sons { for &s in &fs[sf].prods[si as usize].sons { place(fs, sf, s, Some(id), g, o, path, w) } } for x in &src { put_marks(fs, x.0, &get(x).mk, id, o) } path.pop();
}
fn put_part(fs: &[Fs], f: usize, p: &Part, par: Option<usize>, inh: Inh, o: &mut Out, w: &mut Vec<String>) {
    let g = inh.with(f, &p.b.gfx); if let Some(n) = par { let m = p.b.attrs.clone(); o.sc.nodes[n].meta.extend(m) } let single = p.items.iter().filter(|i| !i.helper).count() == 1 && p.items.iter().all(|i| i.kids.is_empty()); for (k, i) in p.items.iter().enumerate() { put_item(fs, f, i, k, par, g, single, o, w) } if let Some(n) = par { put_marks(fs, f, &p.mk, n, o) }
}
#[allow(clippy::too_many_arguments)]
fn put_item(fs: &[Fs], f: usize, i: &Item, k: usize, par: Option<usize>, inh: Inh, single: bool, o: &mut Out, w: &mut Vec<String>) {
    if i.b.gfx.beh & 0x2000 != 0 || (i.helper && i.tess.is_none()) { return } let g = inh.with(f, &i.b.gfx); let m = i.cs.and_then(|c| fs[f].cs.get(c as usize)).copied().unwrap_or(DMat4::IDENTITY); let mut show = i.b.gfx.beh & 1 != 0; let blank = i.b.name.trim().is_empty(); if i.helper { show = false }
    let pn = par.map(|p| o.sc.nodes[p].name.clone()); let reuse = single && show && (blank || Some(&i.b.name) == pn.as_ref()) && m == DMat4::IDENTITY && par.map(|p| o.sc.nodes[p].mesh.is_none() && o.sc.nodes[p].children.is_empty()).unwrap_or(false); let name = if blank { pn.filter(|_| single).unwrap_or_else(|| format!("형상 {}", k + 1)) } else { i.b.name.clone() };
    let id = if reuse { par.unwrap() } else { let n = o.sc.add_node(&name, par, m, NodeKind::Group); o.sc.nodes[n].visible = show; n }; let at = i.b.attrs.clone(); o.sc.nodes[id].meta.extend(at);
    if !i.kids.is_empty() { for (k, c) in i.kids.iter().enumerate() { put_item(fs, f, c, k, Some(id), g, false, o, w) } return }
    if !i.pts.is_empty() { let pos: Vec<Vec3> = i.pts.iter().map(|p| p.as_vec3()).collect(); let n = pos.len() as u32; let mut b = MeshBuilder::new(&name, pos, n as usize); let v: Vec<u32> = (0..n).map(|p| b.vert(Vert { p, n: Vec3::Z, c: [255; 4], uv: Vec2::ZERO })).collect(); b.m.points = v; let me = b.finish(vec![]); o.sc.meshes.push(me); let k = o.sc.meshes.len() - 1; let mt = mat(fs, g.style, false, o); let n = &mut o.sc.nodes[id]; n.kind = NodeKind::Model; n.mesh = Some(k); n.mats = vec![mt]; return }
    if let Some(t) = i.tess { if !matches!(fs[f].tess.get(t as usize), None | Some(Tess::Bad(_))) { put_tess(fs, f, t, id, g.style, o, i.body); return } }
    if let Some((c, b)) = i.body { if !o.bodies.contains_key(&(f, c, b)) { let r = solid(fs, f, c, b, &name, o, w); o.bodies.insert((f, c, b), r); } if let Some((me, slots)) = o.bodies[&(f, c, b)].clone() { bind(fs, f, id, me, &slots, g.style, o); } }
}
fn bind(fs: &[Fs], f: usize, id: usize, me: usize, slots: &[Option<u32>], st: Option<(usize, u32)>, o: &mut Out) { let vc = o.sc.meshes[me].has_color; let gs: Vec<usize> = if o.sc.meshes[me].groups.is_empty() { vec![0] } else { o.sc.meshes[me].groups.iter().map(|g| g.mat).collect() }; let ms = gs.iter().map(|&s| mat(fs, slots.get(s).copied().flatten().map(|s| (f, s)).or(st), vc, o)).collect(); let n = &mut o.sc.nodes[id]; if n.kind != NodeKind::Pmi { n.kind = NodeKind::Model } n.mesh = Some(me); n.mats = ms }
fn mat(fs: &[Fs], st: Option<(usize, u32)>, vc: bool, o: &mut Out) -> usize {
    let key = (st.map(|s| s.0).unwrap_or(0), st.map(|s| s.1), vc); if let Some(&m) = o.mats.get(&key) { return m } let mut m = Material { vertex_color: vc, ..Default::default() };
    if let Some((f, s)) = st { let f = &fs[f]; if let Some(s) = f.styles.get(s as usize) { m.name = format!("재질 {}", o.mats.len() + 1); m.opacity = s.alpha; let col = |i: Option<u32>| i.and_then(|i| f.colors.get(i as usize / 3)).copied(); // 색 번호는 실수 배열의 위치(3의 배수)다
        if !s.mat { if let Some(c) = col(s.idx) { m.diffuse = c; m.ambient = c.map(|x| x * 0.3) } } else { let mut k = s.idx; if let Some(Mat::Tex(g, t)) = k.and_then(|k| f.mats.get(k as usize)) { m.tex = t.and_then(|t| f.texd.get(t as usize)).copied().flatten().and_then(|p| f.pics.get(p as usize)).copied().flatten(); k = *g } if let Some(Mat::Gen(c, sh, al)) = k.and_then(|k| f.mats.get(k as usize)) { if let Some(x) = col(c[0]) { m.ambient = x } if let Some(x) = col(c[1]) { m.diffuse = x } if let Some(x) = col(c[2]) { m.emissive = x } if let Some(x) = col(c[3]) { m.specular = x } m.shininess = (if *sh > 1. { sh / 128. } else { *sh }).clamp(0., 1.) as f32; if (0. ..=1.).contains(al) { m.opacity *= *al as f32 } } } let _ = s.width; } }
    o.sc.materials.push(m); let k = o.sc.materials.len() - 1; o.mats.insert(key, k); k
}
fn put_tess(fs: &[Fs], f: usize, t: u32, id: usize, st: Option<(usize, u32)>, o: &mut Out, body: Option<(u32, u32)>) {
    let Some(ts) = fs[f].tess.get(t as usize) else { return }; if !o.mesh.contains_key(&(f, t)) { let name = o.sc.nodes[id].name.clone(); let r = match ts { Tess::Tri(x) if !x.tris.is_empty() => { let (mut me, sl) = tri_mesh(&name, x); if let Some((c, b)) = body { exact(fs, f, c, b, x, &mut me) } vec![(me, sl)] } Tess::Wire(x) => vec![(wire_mesh(&name, x), vec![None])], Tess::Markup(x) => mark_mesh(&name, x).into_iter().map(|m| (m, vec![None])).collect(), _ => vec![] }; let r = r.into_iter().map(|(m, s)| { o.sc.meshes.push(m); (o.sc.meshes.len() - 1, s) }).collect(); o.mesh.insert((f, t), r); }
    if let Some((m, s)) = o.mesh[&(f, t)].first().cloned() { bind(fs, f, id, m, &s, st, o) }
}
/// 삼각형마다 곡면 번호를 붙인다. 표시 형상과 곡면이 어긋나면 쓰지 않는다. `finish`가 재질별로 함께 정렬하도록 만들기 전에 넣어야 한다.
fn exact(fs: &[Fs], f: usize, c: u32, b: u32, x: &Tri3, me: &mut Mesh) {
    let Some(cx) = fs[f].ctx.get(c as usize) else { return }; let Some(bd) = cx.bodies.get(b as usize).filter(|b| b.ok && b.faces.len() == x.nface) else { return }; let Some(order) = me.exact.take() else { return }; let size = me.bbox().map(|(a, b)| (b - a).length() as f64).unwrap_or(1.); let mut sf: Vec<Surf> = bd.faces.iter().map(|q| q.surf.map(|s| cx.surfs[s].exact()).unwrap_or(Surf::Other)).collect();
    let mut bad = vec![false; sf.len()]; for (t, &k) in order.tri_surf.iter().enumerate() { let k = k as usize; if k < sf.len() && !bad[k] && me.tri(t).iter().any(|p| off(&sf[k], *p) > size * 2e-4) { bad[k] = true } } for (s, b) in sf.iter_mut().zip(&bad) { if *b { *s = Surf::Other } } if sf.iter().any(|s| !matches!(s, Surf::Other)) { me.exact = Some(Exact { tri_surf: order.tri_surf, surfs: sf }) }
}
fn tri_mesh(name: &str, x: &Tri3) -> (Mesh, Vec<Option<u32>>) {
    let pos: Vec<Vec3> = x.pos.iter().map(|p| p.as_vec3()).collect(); let mut sl: Vec<Option<u32>> = vec![]; let mut last = None; let gm: Vec<u32> = x.style.iter().map(|s| { if last != Some(*s) { last = Some(*s) } match sl.iter().position(|q| q == s) { Some(i) => i as u32, None => { sl.push(*s); sl.len() as u32 - 1 } } }).collect();
    // 법선이 없으면 면마다 따로 매끄럽게 한다 (면 경계는 꺾인 각으로 판단)
    let need = x.tris.iter().any(|t| t.iter().any(|c| c.n.is_none())); let gen = if need { let tr: Vec<[u32; 3]> = x.tris.iter().map(|t| [t[0].p, t[1].p, t[2].p]).collect(); let deg = x.crease.filter(|c| *c > 0.).map(|c| if c < std::f64::consts::PI { c.to_degrees() } else { c }).unwrap_or(30.) as f32; smooth_normals(&pos, &tr, deg.clamp(1., 180.)) } else { vec![] };
    let mut b = MeshBuilder::new(name, pos, x.tris.len() * 2); let (mut hc, mut hu) = (false, false); for (i, t) in x.tris.iter().enumerate() { let v = [0, 1, 2].map(|k| { let c = &t[k]; hc |= c.c.is_some(); hu |= c.uv.is_some(); b.vert(Vert { p: c.p, n: c.n.unwrap_or_else(|| gen[i][k]), c: c.c.unwrap_or([255; 4]), uv: c.uv.unwrap_or(Vec2::ZERO) }) }); b.m.tris.push(v) } b.m.has_color = hc; b.m.has_uv = hu; b.m.exact = Some(Exact { tri_surf: x.face.clone(), surfs: vec![] }); let mut m = b.finish(gm); if m.exact.is_some() && x.nface == 0 { m.exact = None } (m, sl)
}
fn wire_mesh(name: &str, x: &Wire3) -> Mesh { let mut b = MeshBuilder::new(name, x.pos.iter().map(|p| p.as_vec3()).collect(), x.pos.len()); let v: Vec<u32> = (0..x.pos.len() as u32).map(|p| b.vert(Vert { p, n: Vec3::Z, c: [255; 4], uv: Vec2::ZERO })).collect(); b.m.lines = x.strips.iter().flat_map(|s| s.windows(2).map(|w| [v[w[0] as usize], v[w[1] as usize]]).collect::<Vec<_>>()).collect(); b.m.line_col = x.color.map(|c| c.map(|x| x as f32 / 255.)); b.finish(vec![]) }
fn mark_mesh(name: &str, x: &Markup) -> Option<Mesh> { if x.lines.is_empty() && x.tris.is_empty() { return None } let pos: Vec<Vec3> = x.lines.iter().flatten().chain(x.tris.iter().flatten()).map(|p| p.as_vec3()).collect(); let nl = x.lines.len() as u32; let n = pos.len(); let nr = |p: u32| if p < nl * 2 { Vec3::Z } else { let t = x.tris[((p - nl * 2) / 3) as usize]; (t[1] - t[0]).cross(t[2] - t[0]).normalize_or(DVec3::Z).as_vec3() }; let mut b = MeshBuilder::new(name, pos, n); let v: Vec<u32> = (0..n as u32).map(|p| b.vert(Vert { p, n: nr(p), c: [255; 4], uv: Vec2::ZERO })).collect(); b.m.lines = (0..nl as usize).map(|i| [v[i * 2], v[i * 2 + 1]]).collect(); b.m.tris = v[nl as usize * 2..].chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect(); let k = b.m.tris.len(); Some(b.finish(vec![0; k])) }
fn put_marks(fs: &[Fs], f: usize, mk: &[Mk], par: usize, o: &mut Out) { for m in mk { let Some(t) = m.tess else { continue }; let Some(Tess::Markup(x)) = fs[f].tess.get(t as usize) else { continue }; const K: [&str; 17] = ["표시", "글자", "치수", "화살표", "풍선", "원 중심", "좌표", "데이텀", "체결", "기하 공차", "위치", "측정점", "거칠기", "용접", "용접", "표", "기타"]; let kn = if m.kind == 100 { "지시선" } else { K.get(m.kind as usize).copied().unwrap_or("표시") }; let txt = x.texts.join(" "); let name = [m.b.name.trim(), txt.trim(), kn].into_iter().find(|s| !s.is_empty()).unwrap().to_string(); let id = o.sc.add_node(&name, Some(par), DMat4::IDENTITY, NodeKind::Pmi); let nd = &mut o.sc.nodes[id]; nd.meta.push(("종류".into(), kn.into())); if !txt.trim().is_empty() { nd.meta.push(("내용".into(), txt)) } nd.meta.extend(m.b.attrs.iter().cloned()); nd.visible = m.b.gfx.beh & 1 != 0 && !x.hidden; put_tess(fs, f, t, id, m.b.gfx.style.map(|s| (f, s)), o, None) } }
fn solid(fs: &[Fs], f: usize, c: u32, b: u32, name: &str, o: &mut Out, w: &mut Vec<String>) -> Option<(usize, Vec<Option<u32>>)> {
    let cx = fs[f].ctx.get(c as usize)?; let bd = cx.bodies.get(b as usize)?; if let Some(p) = bd.wire.as_ref().filter(|p| p.len() > 1) { o.sc.meshes.push(wire_mesh(name, &Wire3 { pos: p.clone(), strips: vec![(0..p.len() as u32).collect()], color: None })); return Some((o.sc.meshes.len() - 1, vec![None])) }
    let mut t = Tri3 { nface: bd.faces.len(), ..Default::default() }; let mut miss = 0; for (i, q) in bd.faces.iter().enumerate() { let st = q.gfx.and_then(|g| g.style); let sf = q.surf.map(|s| &cx.surfs[s]); if q.rings.len() == q.loops && sf.map(|s| flat(s, &q.rings, &mut t, i as u32, st)).unwrap_or(false) { continue } let ok = sf.map(|s| s.grid(q.dom, &mut t, i as u32, st)).unwrap_or(false); if !ok || q.loops > 0 { miss += 1 } } if miss > 0 { w.push(format!("표시용 삼각형이 없는 형상의 면 {miss}개는 잘린 경계 없이 표시하거나 생략했습니다.")) } if t.tris.is_empty() { return None }
    weld(&mut t); let (mut me, sl) = tri_mesh(name, &t); exact(fs, f, c, b, &t, &mut me); o.sc.meshes.push(me); Some((o.sc.meshes.len() - 1, sl))
}
/// 손상 시험용: 압축된 구간을 풀어 몇 비트를 바꾼 뒤 다시 압축한다
#[doc(hidden)] pub fn mangle(d: &[u8], seed: u64) -> Option<Vec<u8>> {
    use std::io::Write; let mut x = seed | 1; let mut r = move || { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x as usize }; let at = 47 + 24; let k = le(d, at - 4).ok()?; if k < 6 { return None } let i = 1 + r() % 5; let (o, e) = (le(d, at + i * 4).ok()?, if i < 5 { le(d, at + i * 4 + 4).ok()? } else { le(d, at + k * 4).ok()? }); let mut s = inflate(d.get(o..e)?); if s.is_empty() { return None }
    if r() % 6 == 0 { let n = r() % s.len(); s.truncate(n) } else { for _ in 0..1 + r() % 4 { let j = r() % s.len(); s[j] ^= 1 << (r() % 8) } } let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::fast()); z.write_all(&s).ok()?; let z = z.finish().ok()?;
    let mut v = d[..o].to_vec(); v.extend(&z); v.extend(d.get(e..)?); let df = z.len() as i64 - (e - o) as i64; for j in i + 1..=k { let p = at + j * 4; let q = le(d, p).ok()? as i64 + df; v[p..p + 4].copy_from_slice(&(q as u32).to_le_bytes()) } Some(v)
}

/// 같은 자리의 점을 하나로 묶어 이음선이 외곽선으로 보이지 않게 한다
fn weld(t: &mut Tri3) { let (a, b) = t.pos.iter().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(a, b), p| (a.min(*p), b.max(*p))); let q = ((b - a).max_element() * 1e-6).max(1e-12); let mut m: HashMap<[i64; 3], u32> = HashMap::new(); let mut pos = vec![]; let id: Vec<u32> = t.pos.iter().map(|p| { let k = ((*p - a) / q).round(); *m.entry([k.x as i64, k.y as i64, k.z as i64]).or_insert_with(|| { pos.push(*p); pos.len() as u32 - 1 }) }).collect(); t.pos = pos; for c in t.tris.iter_mut().flatten() { c.p = id[c.p as usize] } let bad: Vec<bool> = t.tris.iter().map(|c| c[0].p == c[1].p || c[1].p == c[2].p || c[0].p == c[2].p).collect(); let mut i = 0; t.tris.retain(|_| { i += 1; !bad[i - 1] }); i = 0; t.face.retain(|_| { i += 1; !bad[i - 1] }); i = 0; t.style.retain(|_| { i += 1; !bad[i - 1] }) }
