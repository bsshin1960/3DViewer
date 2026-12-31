//! 손상 파일 시험: 바이트를 바꾸거나 자른 자료를 읽혀 멈추거나 죽지 않는지 본다. 사용: fuzz 횟수 파일...
use std::time::Instant;
fn main() { let mut a = std::env::args().skip(1); let n: u64 = a.next().unwrap().parse().unwrap(); std::panic::set_hook(Box::new(|i| eprintln!("  죽음 {i}"))); let mut x = 0x9E3779B97F4A7C15u64; let mut r = move || { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x };
    for f in a { let b = std::fs::read(&f).unwrap(); let (mut ok, mut er, mut die, mut slow) = (0, 0, 0, 0f64); let ms = v3d_core::doc::models(b.clone()).unwrap_or_default();
        for i in 0..n { let mesh = ms.first().map(|m| m.kind == v3d_core::doc::Kind::Mesh).unwrap_or(false); let whole = !mesh && (ms.is_empty() || i % 4 == 0); let (mut d, prc) = if whole { (b.clone(), false) } else { let m = &ms[(i as usize) % ms.len()]; (m.data.to_vec(), m.kind == v3d_core::doc::Kind::Prc) };
            // PRC 구간은 압축돼 있어 그대로 바꾸면 압축 풀기에서 끝난다. 풀고 바꾼 뒤 다시 압축한다.
            if prc && i % 4 != 1 { if let Some(q) = v3d_core::prc::mangle(&d, r()) { d = q } } else { match r() % 5 { 0 => { let k = r() as usize % d.len(); d.truncate(k) } k => for _ in 0..k * k { let j = r() as usize % d.len(); d[j] = r() as u8 } } }
            let t = Instant::now(); let res = std::panic::catch_unwind(move || { if whole { v3d_core::doc::models(d).and_then(|m| { let mut e = Ok(()); for m in m { if let Err(x) = if m.kind == v3d_core::doc::Kind::Prc { v3d_core::prc::load(&m.data) } else if m.kind == v3d_core::doc::Kind::Step { v3d_core::step::load(&m.data) } else { v3d_core::u3d::load(&m.data) } { e = Err(x) } } e }) } else if prc { v3d_core::prc::load(&d).map(|_| ()) } else if mesh { v3d_core::mesh_file::load(&d).map(|_| ()) } else { v3d_core::u3d::load(&d).map(|_| ()) } });
            slow = slow.max(t.elapsed().as_secs_f64()); match res { Ok(Ok(())) => ok += 1, Ok(Err(e)) => { er += 1; if e.trim().is_empty() { println!("이유 없는 오류") } } Err(_) => die += 1 } }
        println!("{f}: 열림 {ok}, 이유 표시 {er}, 죽음 {die}, 가장 오래 {slow:.2}s") } }
