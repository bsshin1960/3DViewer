//! 파일 열기·저장처럼 PC, 안드로이드, 웹이 서로 다른 부분.
use std::sync::{Mutex, OnceLock};
pub struct File { pub name: String, pub path: Option<String>, pub data: Vec<u8> }
pub enum Ev { File(File), Error(String), Saved(String), Msg(String) }
static Q: Mutex<Vec<Ev>> = Mutex::new(Vec::new()); static CTX: OnceLock<eframe::egui::Context> = OnceLock::new();
pub fn init(c: &eframe::egui::Context) { let _ = CTX.set(c.clone()); }
pub fn push(e: Ev) { Q.lock().unwrap().push(e); wake() }
pub fn wake() { if let Some(c) = CTX.get() { c.request_repaint() } }
pub fn today() -> String { chrono::Local::now().format("%Y년 %-m월 %-d일").to_string() }
#[cfg(not(target_arch = "wasm32"))] pub fn load_path(p: &str) { #[cfg(not(target_os = "android"))] read(p.into()); let _ = p; } #[cfg(target_arch = "wasm32")] pub fn load_path(_: &str) {}
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))] pub fn alert(t: &str) { rfd::MessageDialog::new().set_title("3D 뷰어").set_description(t).set_level(rfd::MessageLevel::Error).show(); }
pub fn take() -> Vec<Ev> { std::mem::take(&mut *Q.lock().unwrap()) }

#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))] mod imp { use super::*;
    pub const NAME: &str = "PC";
    /// OBJ의 색은 옆에 있는 .mtl 파일에 들어 있다. 내용을 뒤에 붙여 함께 넘긴다.
    fn mtl(p: &std::path::Path, mut d: Vec<u8>) -> Vec<u8> { if !p.extension().map(|e| e.eq_ignore_ascii_case("obj")).unwrap_or(false) { return d } let h = String::from_utf8_lossy(&d[..d.len().min(65536)]).into_owned(); for l in h.lines().filter_map(|l| l.trim().strip_prefix("mtllib ")) { let n = std::path::Path::new(l.trim()).file_name().map(|n| n.to_owned()); if let Some(b) = n.and_then(|n| std::fs::read(p.with_file_name(n)).ok()) { d.push(b'\n'); d.extend(b) } } d }
    pub fn read(path: std::path::PathBuf) { std::thread::spawn(move || match std::fs::read(&path).map(|d| mtl(&path, d)) { Ok(data) => push(Ev::File(File { name: path.file_name().map(|n| n.to_string_lossy().into()).unwrap_or_default(), path: Some(path.to_string_lossy().into()), data })), Err(e) => push(Ev::Error(format!("파일을 열지 못했습니다: {e}"))) }); }
    pub fn open(kind: &str) { let k = kind.to_string(); std::thread::spawn(move || { let d = rfd::FileDialog::new().set_title("파일 열기"); let d = if k == "3dview" { d.add_filter("저장한 작업", &["3dview"]) } else { d.add_filter("3D 파일 (PDF, STP, GLB, STL, OBJ)", &["pdf", "stp", "step", "glb", "gltf", "stl", "obj", "u3d", "prc", "3dview"]).add_filter("3D PDF", &["pdf", "u3d", "prc"]).add_filter("STP", &["stp", "step"]).add_filter("GLB", &["glb", "gltf"]).add_filter("STL, OBJ", &["stl", "obj"]).add_filter("모든 파일", &["*"]) }; if let Some(p) = d.pick_file() { read(p) } }); }
    pub fn save(name: &str, _mime: &str, data: Vec<u8>) { let n = name.to_string(); std::thread::spawn(move || { let ext = n.rsplit('.').next().unwrap_or("").to_string(); if let Some(p) = rfd::FileDialog::new().set_title("저장").set_file_name(&n).add_filter(ext.to_uppercase(), &[ext.as_str()]).save_file() { match std::fs::write(&p, data) { Ok(_) => push(Ev::Saved(p.to_string_lossy().into())), Err(e) => push(Ev::Error(format!("저장하지 못했습니다: {e}"))) } } }); }
    pub fn auto_save(pdf: &str, data: &[u8]) -> bool { let p = format!("{pdf}.3dview"); let t = format!("{p}.tmp"); std::fs::write(&t, data).and_then(|_| std::fs::rename(&t, &p)).is_ok() }
    fn conf() -> Option<std::path::PathBuf> { let d = std::path::PathBuf::from(std::env::var_os("APPDATA").or(std::env::var_os("HOME"))?).join("3DPDFViewer"); std::fs::create_dir_all(&d).ok()?; Some(d.join("set.json")) }
    pub fn conf_load() -> Option<String> { std::fs::read_to_string(conf()?).ok() } pub fn conf_save(s: &str) { if let Some(p) = conf() { let _ = std::fs::write(p, s); } }
    pub fn auto_load(pdf: &str) -> Option<Vec<u8>> { std::fs::read(format!("{pdf}.3dview")).ok() }
    /// 이 PC에 등록된 PDF 프로그램 중 Acrobat을 찾아 연다.
    pub fn open_acrobat(path: &str) -> bool { for b in ["ProgramFiles", "ProgramFiles(x86)"] { if let Ok(b) = std::env::var(b) { for x in ["Adobe\\Acrobat DC\\Acrobat\\Acrobat.exe", "Adobe\\Acrobat Reader DC\\Reader\\AcroRd32.exe", "Adobe\\Acrobat Reader\\Reader\\AcroRd32.exe"] { let e = std::path::Path::new(&b).join(x); if e.exists() { return std::process::Command::new(e).arg(path).spawn().is_ok() } } } } false }
    /// 3D PDF 변환기를 연다. 실행 파일에 든 것을 먼저 쓰고, 없으면 뷰어 옆 `3d_pdf_maker` 폴더나 뷰어와 같은 폴더에서 찾는다.
    #[cfg(windows)] pub fn open_converter(step: Option<&str>) -> Result<(), String> {
        static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false); use std::sync::atomic::Ordering::SeqCst;
        let step = match step { Some(p) => { let p = std::path::absolute(p).map_err(|e| e.to_string())?; if !p.is_file() { return Err("원본 파일이 그 자리에 없습니다. 파일을 다시 열어 주세요.".into()) } Some(p) } None => None };
        if BUSY.swap(true, SeqCst) { return Ok(()) }
        std::thread::spawn(move || { let r = std::panic::catch_unwind(|| start(step)).unwrap_or_else(|_| Err("변환기를 열지 못했습니다.".into())); BUSY.store(false, SeqCst); if let Err(e) = r { push(Ev::Error(e)) } }); Ok(())
    }
    #[cfg(windows)] fn start(step: Option<std::path::PathBuf>) -> Result<(), String> {
        let exe = find_converter(|p| push(Ev::Msg(format!("변환기를 준비하는 중입니다. 처음 한 번만 기다리면 됩니다. {p}%"))))?;


        let mut c = std::process::Command::new(&exe); if let Some(p) = step { c.arg(p); }
        c.spawn().map_err(|e| format!("변환기를 열지 못했습니다: {e}"))?; push(Ev::Msg("변환기를 여는 중입니다. 몇 초 뒤 새 창이 나옵니다.".into())); Ok(())
    }
    /// 3D PDF 변환기 실행 파일 위치를 찾는다. 실행 파일에 든 것을 먼저 쓰고, 없으면 뷰어 옆 `3d_pdf_maker` 폴더나 뷰어와 같은 폴더에서 찾는다.
    #[cfg(windows)] fn find_converter(prog: impl Fn(u64)) -> Result<std::path::PathBuf, String> {
        const EXE: &str = "STEP_3D_PDF_변환기.exe"; let me = std::env::current_exe().map_err(|e| e.to_string())?; let dir = me.parent().unwrap_or(std::path::Path::new("."));
        match crate::bundle::converter(|p| prog(p))? { Some(p) => Ok(p),
            None => [dir.join("3d_pdf_maker").join(EXE), dir.join(EXE)].into_iter().find(|p| p.is_file()).ok_or_else(|| "변환기가 들어 있지 않거나 덜 받은 파일입니다. 3DViewer.exe를 다시 받아 주세요.".into()) }
    }
    /// 현재(또는 고른) 3D 파일을 동일 폴더·동일 이름의 3D PDF로 즉시 변환하고 뷰어에서 바로 연다.
    #[cfg(windows)] pub fn quick_convert(step: Option<String>, tx: std::sync::mpsc::Sender<crate::app::Msg>, stop: std::sync::Arc<std::sync::atomic::AtomicBool>) -> Result<(), String> {
        static QBUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false); use std::sync::atomic::Ordering::SeqCst;
        let step = match step { Some(p) => { let p = std::path::absolute(p).map_err(|e| e.to_string())?; if !p.is_file() { return Err("원본 파일이 그 자리에 없습니다. 파일을 다시 열어 주세요.".into()) } Some(p) } None => None };
        if QBUSY.swap(true, SeqCst) { return Err("이미 3D PDF로 변환하는 중입니다.".into()) }
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_quick(step, &tx, &stop))).unwrap_or_else(|_| Err("3D PDF로 변환하지 못했습니다.".into()));
            let _ = tx.send(crate::app::Msg::Run(Box::new(|a| a.extra.progress = None))); wake();
            QBUSY.store(false, SeqCst);
            if let Err(e) = r { push(Ev::Error(e)) }
        }); Ok(())
    }
    #[cfg(windows)] fn run_quick(step: Option<std::path::PathBuf>, tx: &std::sync::mpsc::Sender<crate::app::Msg>, stop: &std::sync::Arc<std::sync::atomic::AtomicBool>) -> Result<(), String> {
        use std::{os::windows::process::CommandExt, sync::atomic::Ordering::SeqCst, time::Duration};
        let src = match step {
            Some(p) => p,
            None => match rfd::FileDialog::new().set_title("3D PDF로 변환할 파일 열기").add_filter("3D 파일 (STP, GLB, STL, OBJ)", &["stp", "step", "glb", "gltf", "stl", "obj"]).pick_file() {
                Some(p) => std::path::absolute(p).map_err(|e| e.to_string())?,
                None => return Ok(()),
            },
        };
        let dst = src.with_extension("pdf");
        let set_prog = |msg: String, frac: f32| { let _ = tx.send(crate::app::Msg::Run(Box::new(move |a| a.extra.progress = Some((msg, frac))))); wake(); };
        set_prog("3D PDF 변환 준비 중...".into(), 0.02);
        let exe = find_converter(|p| set_prog(format!("변환기를 준비하는 중입니다... {p}%"), (p as f32 / 100.).clamp(0.02, 0.99)))?;
        let st_path = std::env::temp_dir().join(format!("v3d_qconv_{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&st_path);
        let mut cmd = std::process::Command::new(&exe);
        cmd.arg("--quick").arg(&src).arg(&dst).arg("--status").arg(&st_path).creation_flags(0x08000000);
        let mut child = cmd.spawn().map_err(|e| format!("변환기를 실행하지 못했습니다: {e}"))?;
        let mut last = String::new();
        let exit = loop {
            if stop.load(SeqCst) {
                let _ = child.kill(); let _ = child.wait(); let _ = std::fs::remove_file(&st_path);
                push(Ev::Msg("3D PDF 변환을 취소했습니다.".into())); return Ok(());
            }
            if let Ok(t) = std::fs::read_to_string(&st_path) {
                if t != last {
                    last = t.clone();
                    let mut ls = t.lines();
                    if let (Some(a), Some(b)) = (ls.next(), ls.next()) {
                        if let Ok(f) = a.trim().parse::<f32>() { set_prog(format!("3D PDF 변환 중: {}", b.trim()), f.clamp(0.03, 0.99)); }
                    }
                }
            }
            match child.try_wait() { Ok(Some(s)) => break s, Ok(None) => std::thread::sleep(Duration::from_millis(120)), Err(e) => { let _ = std::fs::remove_file(&st_path); return Err(format!("변환 상태를 확인하지 못했습니다: {e}")) } }
        };
        let st_txt = std::fs::read_to_string(&st_path).unwrap_or_default(); let _ = std::fs::remove_file(&st_path);
        if exit.success() && dst.is_file() {
            let nm = dst.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "3D.pdf".into());
            let _ = tx.send(crate::app::Msg::Run(Box::new(move |a| a.extra.post_toast = Some(format!("3D PDF로 변환했습니다: {nm}")))));
            read(dst); Ok(())
        } else {
            let msg = st_txt.strip_prefix("ERR\n").or_else(|| st_txt.strip_prefix("ERR\r\n")).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "3D PDF로 변환하지 못했습니다.".into());
            Err(msg)
        }
    }
    pub fn open_path(p: &str) { #[cfg(windows)] { let _ = std::process::Command::new("explorer.exe").arg(p).spawn(); } #[cfg(not(windows))] { let _ = std::process::Command::new("xdg-open").arg(p).spawn(); } }
}
#[cfg(target_arch = "wasm32")] mod imp { use super::*; use eframe::wasm_bindgen::{self, prelude::*};
    pub const NAME: &str = "웹";
    #[wasm_bindgen] extern "C" { #[wasm_bindgen(js_namespace = window, js_name = v3dOpen)] fn js_open(kind: &str); #[wasm_bindgen(js_namespace = window, js_name = v3dSave)] fn js_save(name: &str, mime: &str, data: &[u8]); #[wasm_bindgen(js_namespace = window, js_name = v3dStore)] fn js_store(key: &str, data: &[u8]) -> bool; #[wasm_bindgen(js_namespace = window, js_name = v3dLoad)] fn js_load(key: &str) -> Option<Vec<u8>>; #[wasm_bindgen(js_namespace = window, js_name = v3dFull)] pub fn fullscreen(); #[wasm_bindgen(js_namespace = window, js_name = v3dFloat)] pub fn float(); #[wasm_bindgen(js_namespace = window, js_name = v3dKeep)] pub fn keep(name: &str, data: &[u8]); #[wasm_bindgen(js_namespace = window, js_name = v3dSelf)] pub fn self_html() -> Option<String>; }
    pub fn open(kind: &str) { js_open(kind) } pub fn save(name: &str, mime: &str, data: Vec<u8>) { js_save(name, mime, &data) }
    pub fn auto_save(k: &str, d: &[u8]) -> bool { js_store(k, d) } pub fn auto_load(k: &str) -> Option<Vec<u8>> { js_load(k) } pub fn conf_load() -> Option<String> { js_load("설정").and_then(|b| String::from_utf8(b).ok()) } pub fn conf_save(s: &str) { js_store("설정", s.as_bytes()); } pub fn open_acrobat(_: &str) -> bool { false } pub fn open_path(_: &str) {}
    #[wasm_bindgen] pub fn v3d_file(name: String, data: Vec<u8>) { push(Ev::File(File { path: Some(format!("{name}|{}", data.len())), name, data })) } #[wasm_bindgen] pub fn v3d_msg(t: String, err: bool) { push(if err { Ev::Error(t) } else { Ev::Saved(t) }) }
}
#[cfg(target_os = "android")] mod imp { pub use crate::android::*; pub const NAME: &str = "앱"; }
pub use imp::*;
