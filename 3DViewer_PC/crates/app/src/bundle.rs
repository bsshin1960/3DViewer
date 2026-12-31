//! 실행 파일 끝에 붙여 둔 STEP → 3D PDF 변환기를 사용자 폴더에 풀어 준다. 붙이는 쪽은 `build.py`의 pack().
//! 모양: [exe][압축 묶음들][목록 json][목록 시작 u64][목록 길이 u64]["V3DPACK1"]
use serde::Deserialize; use sha2::{Digest, Sha256}; use std::{fs::{self, File}, io::{Read, Seek, SeekFrom, Write}, path::{Path, PathBuf}, sync::atomic::{AtomicU64, Ordering}};
const MAGIC: &[u8; 8] = b"V3DPACK1"; const BAD: &str = "실행 파일에 든 변환기가 손상되었습니다. 3DViewer.exe를 다시 받아 주세요.";
#[derive(Deserialize)] struct Index { id: String, exe: String, groups: Vec<Group>, files: Vec<Item> }
#[derive(Deserialize)] struct Group { at: u64, len: u64, sha: String }
#[derive(Deserialize)] struct Item { path: String, group: usize, size: u64 }
fn index(me: &Path) -> Result<Option<Index>, String> {
    let e = |e: std::io::Error| format!("실행 파일을 읽지 못했습니다: {e}"); let mut f = File::open(me).map_err(e)?; let end = f.metadata().map_err(e)?.len(); if end < 24 { return Ok(None) }
    let mut t = [0u8; 24]; f.seek(SeekFrom::Start(end - 24)).map_err(e)?; f.read_exact(&mut t).map_err(e)?; if &t[16..] != MAGIC { return Ok(None) }
    let n = |i: usize| u64::from_le_bytes(t[i..i + 8].try_into().unwrap()); let (at, len) = (n(0), n(8)); if at.checked_add(len) != Some(end - 24) { return Err(BAD.into()) }
    let mut b = vec![0; len as usize]; f.seek(SeekFrom::Start(at)).map_err(e)?; f.read_exact(&mut b).map_err(e)?; serde_json::from_slice(&b).map(Some).map_err(|_| BAD.into())
}
fn whole(d: &Path, x: &Index) -> bool { x.files.iter().all(|f| fs::metadata(d.join(&f.path)).is_ok_and(|m| m.len() == f.size)) }
fn group(me: &Path, x: &Index, g: usize, to: &Path, done: &AtomicU64) -> Result<(), String> {
    let io = |e: std::io::Error| if e.kind() == std::io::ErrorKind::StorageFull { "디스크 공간이 부족해 변환기를 준비하지 못했습니다. 약 500MB를 비운 뒤 다시 누르세요.".to_string() } else { format!("변환기를 준비하지 못했습니다: {e}") };
    let q = &x.groups[g]; let mut f = File::open(me).map_err(io)?; f.seek(SeekFrom::Start(q.at)).map_err(io)?; let mut z = vec![0; q.len as usize]; f.read_exact(&mut z).map_err(|_| BAD)?;
    if Sha256::digest(&z).iter().map(|b| format!("{b:02x}")).collect::<String>() != q.sha { return Err(BAD.into()) }
    let mut r = ruzstd::decoding::StreamingDecoder::new(&z[..]).map_err(|_| BAD)?; let mut b = vec![0; 1 << 20];
    for i in x.files.iter().filter(|i| i.group == g) { let p = to.join(&i.path); if let Some(d) = p.parent() { fs::create_dir_all(d).map_err(io)? } let mut o = File::create(&p).map_err(io)?; let mut left = i.size;
        while left > 0 { let n = left.min(b.len() as u64) as usize; r.read_exact(&mut b[..n]).map_err(|_| BAD)?; o.write_all(&b[..n]).map_err(io)?; left -= n as u64; done.fetch_add(n as u64, Ordering::Relaxed); } }
    Ok(())
}
/// 풀어 둔 변환기의 위치. 없거나 파일이 빠졌으면 새로 푼다. 변환기를 넣지 않은 실행 파일이면 None.
pub fn converter(say: impl Fn(u64)) -> Result<Option<PathBuf>, String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?; let Some(x) = index(&me)? else { return Ok(None) };
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("사용자 폴더를 찾지 못했습니다.")?).join("3DViewer").join("converter"); let dir = base.join(&x.id); if whole(&dir, &x) { return Ok(Some(dir.join(&x.exe))) }
    let tmp = base.join(format!("{}.{}.tmp", x.id, std::process::id())); let _ = fs::remove_dir_all(&tmp); fs::create_dir_all(&tmp).map_err(|e| format!("변환기를 풀 폴더를 만들지 못했습니다: {e}"))?;
    let all = x.files.iter().map(|f| f.size).sum::<u64>().max(1); let done = AtomicU64::new(0); say(0);
    let r = std::thread::scope(|s| { let t: Vec<_> = (0..x.groups.len()).map(|g| { let (me, x, tmp, done) = (&me, &x, &tmp, &done); s.spawn(move || group(me, x, g, tmp, done)) }).collect();
        while t.iter().any(|h| !h.is_finished()) { std::thread::sleep(std::time::Duration::from_millis(250)); say(done.load(Ordering::Relaxed) * 100 / all) }
        t.into_iter().try_for_each(|h| h.join().unwrap_or_else(|_| Err(BAD.into()))) });
    let r = r.and_then(|_| { if whole(&dir, &x) { return Ok(()) } // 그사이 다른 창이 먼저 풀었다
        if dir.exists() { fs::remove_dir_all(&dir).map_err(|_| "변환기가 실행 중입니다. 변환기를 닫고 다시 누르세요.")? }
        // 백신이 새 파일을 살펴보는 동안에는 이름 바꾸기가 잠깐 막힐 수 있다
        let mut n = 0; loop { match fs::rename(&tmp, &dir) { Ok(_) => return Ok(()), Err(e) if n >= 20 => return Err(format!("변환기를 준비하지 못했습니다: {e}")), Err(_) => { n += 1; std::thread::sleep(std::time::Duration::from_millis(300)) } } } });
    let _ = fs::remove_dir_all(&tmp); r?; tidy(&base, &x.id); Ok(Some(dir.join(&x.exe)))
}
/// 이전 버전이 풀어 둔 것을 치운다. 쓰는 중이면 이름이 바뀌지 않으므로 그대로 둔다.
fn tidy(base: &Path, keep: &str) { for e in fs::read_dir(base).into_iter().flatten().flatten() { let n = e.file_name().to_string_lossy().into_owned(); if n == keep { continue }
    if n.ends_with(".tmp") { if !e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 3600) { continue } let _ = fs::remove_dir_all(e.path()); }
    else if n.ends_with(".old") { let _ = fs::remove_dir_all(e.path()); } else { let o = base.join(format!("{n}.old")); if fs::rename(e.path(), &o).is_ok() { let _ = fs::remove_dir_all(o); } } } }
