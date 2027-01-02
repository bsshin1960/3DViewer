//! 안드로이드: 파일 고르기·저장·글자 입력을 자바 화면에 맡긴다.
use crate::platform::{push, Ev, File}; use jni::{objects::{JClass, JObject, JString, JValue}, sys::{jboolean, jlong}, JNIEnv, JavaVM}; use std::{path::PathBuf, sync::{Mutex, OnceLock}};
pub use winit::platform::android::activity::AndroidApp;
static APP: OnceLock<AndroidApp> = OnceLock::new(); pub static ANS: Mutex<Option<(i64, String)>> = Mutex::new(None);
#[no_mangle] fn android_main(app: AndroidApp) { let _ = APP.set(app.clone()); let o = eframe::NativeOptions { android_app: Some(app), renderer: eframe::Renderer::Wgpu, multisampling: 0, depth_buffer: 0, ..Default::default() }; if let Err(e) = eframe::run_native("3DPDFViewer", o, Box::new(|cc| Ok(Box::new(crate::app::App::new(cc))))) { push(Ev::Error(e.to_string())) } }
fn call(f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<()>) { let Some(a) = APP.get() else { return }; let r = (|| { let vm = unsafe { JavaVM::from_raw(a.vm_as_ptr().cast()) }?; let mut e = vm.attach_current_thread()?; let o = unsafe { JObject::from_raw(a.activity_as_ptr().cast()) }; let r = f(&mut e, &o); let _ = e.exception_clear(); std::mem::forget(o); r })(); if let Err(e) = r { push(Ev::Error(format!("안드로이드 기능을 부르지 못했습니다: {e}"))) } }
fn s(e: &mut JNIEnv, v: &JString) -> String { e.get_string(v).map(|x| x.into()).unwrap_or_default() }
#[no_mangle] extern "system" fn Java_kr_roc_v3d_Main_nFile(mut e: JNIEnv, _: JClass, n: JString, p: JString) { let (name, path) = (s(&mut e, &n), s(&mut e, &p)); match std::fs::read(&path) { Ok(data) => push(Ev::File(File { path: Some(format!("{name}|{}", data.len())), name, data })), Err(x) => push(Ev::Error(format!("파일을 읽지 못했습니다: {x}"))) } let _ = std::fs::remove_file(path); }
#[no_mangle] extern "system" fn Java_kr_roc_v3d_Main_nMsg(mut e: JNIEnv, _: JClass, t: JString, err: jboolean) { let t = s(&mut e, &t); push(if err != 0 { Ev::Error(t) } else { Ev::Saved(t) }) }
#[no_mangle] extern "system" fn Java_kr_roc_v3d_Main_nText(mut e: JNIEnv, _: JClass, id: jlong, t: JString) { *ANS.lock().unwrap() = Some((id, s(&mut e, &t))); crate::platform::wake() }
/// 상태 표시줄과 내비게이션 버튼이 가리는 너비(왼쪽, 위, 오른쪽, 아래)
pub static INSET: Mutex<[f32; 4]> = Mutex::new([0.; 4]);
#[no_mangle] extern "system" fn Java_kr_roc_v3d_Main_nInset(_: JNIEnv, _: JClass, l: f32, t: f32, r: f32, b: f32) { *INSET.lock().unwrap() = [l, t, r, b]; crate::platform::wake() }
/// 가려지는 너비. 자바가 알려 준 값과 시스템이 알려 준 내용 영역 중 큰 쪽을 쓴다(물리 화소 → 점)
pub fn inset(ppp: f32) -> [f32; 4] { let mut o = *INSET.lock().unwrap(); if let Some(a) = APP.get() { let d = a.config().density().map(|d| d as f32 / 160.).unwrap_or(ppp); for v in &mut o { *v *= d / ppp } if let Some(w) = a.native_window() { let r = a.content_rect(); if r.right > r.left && r.bottom > r.top { for (v, x) in o.iter_mut().zip([r.left, r.top, w.width() - r.right, w.height() - r.bottom]) { *v = v.max(x as f32 / ppp) } } } } o }
fn dir() -> PathBuf { APP.get().and_then(|a| a.internal_data_path()).unwrap_or_else(|| "/data/data/kr.roc.v3d/files".into()) }
fn work(k: &str) -> PathBuf { let h = k.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)); dir().join(format!("work_{h:016x}.3dview")) }
pub fn open(_: &str) { call(|e, a| e.call_method(a, "pick", "()V", &[]).map(|_| ())) }
pub fn save(name: &str, mime: &str, data: Vec<u8>) { let p = dir().join("out.tmp"); if let Err(e) = std::fs::write(&p, data) { return push(Ev::Error(format!("저장하지 못했습니다: {e}"))) } call(|e, a| { let (n, m, p) = (e.new_string(name)?, e.new_string(mime)?, e.new_string(p.to_string_lossy())?); e.call_method(a, "save", "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V", &[JValue::Object(&n), JValue::Object(&m), JValue::Object(&p)]).map(|_| ()) }) }
pub fn ask(id: i64, title: &str, text: &str, multi: bool) { call(|e, a| { let (t, x) = (e.new_string(title)?, e.new_string(text)?); e.call_method(a, "ask", "(JLjava/lang/String;Ljava/lang/String;Z)V", &[JValue::Long(id), JValue::Object(&t), JValue::Object(&x), JValue::Bool(multi as u8)]).map(|_| ()) }) }
pub fn back() { call(|e, a| e.call_method(a, "back", "()V", &[]).map(|_| ())) }
pub fn full(on: bool) { call(|e, a| e.call_method(a, "full", "(Z)V", &[JValue::Bool(on as u8)]).map(|_| ())) }
pub fn auto_save(k: &str, d: &[u8]) -> bool { let (p, t) = (work(k), dir().join("work.tmp")); std::fs::write(&t, d).and_then(|_| std::fs::rename(&t, p)).is_ok() } pub fn auto_load(k: &str) -> Option<Vec<u8>> { std::fs::read(work(k)).ok() }
pub fn conf_load() -> Option<String> { std::fs::read_to_string(dir().join("set.json")).ok() } pub fn conf_save(s: &str) { let _ = std::fs::write(dir().join("set.json"), s); }
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)] pub struct ScanItem { pub name: String, pub path: String, pub dir: String, pub ext: String, pub size: u64, pub mtime: i64 }
#[derive(Clone, Default)] pub struct ScanState { pub items: Vec<ScanItem>, pub perm: bool, pub loading: bool, pub started: bool }
pub static SCAN: Mutex<ScanState> = Mutex::new(ScanState { items: Vec::new(), perm: false, loading: false, started: false });
#[no_mangle] extern "system" fn Java_kr_roc_v3d_Main_nPerm(_: JNIEnv, _: JClass, perm: jboolean) {
    let mut g = SCAN.lock().unwrap();
    g.perm = perm != 0;
    if !g.perm { g.loading = false; }
    g.started = true;
    crate::platform::wake();
}
#[no_mangle] extern "system" fn Java_kr_roc_v3d_Main_nScan(mut e: JNIEnv, _: JClass, json: JString, perm: jboolean) {
    let j = s(&mut e, &json);
    let mut items: Vec<ScanItem> = serde_json::from_str(&j).unwrap_or_default();
    // 3DPDF 후보 파일은 실제 Rust 3D PDF 파서로 3D 모델(U3D/PRC)이 들어 있는지 100% 검증해 일반 PDF를 완전 제외한다.
    items.retain(|it| {
        if it.ext != "3DPDF" { return true }
        std::fs::read(&it.path).ok().and_then(|b| v3d_core::doc::open(&it.name, b).ok()).map(|m| !m.is_empty()).unwrap_or(false)
    });
    if perm != 0 { if let Ok(s) = serde_json::to_string(&items) { let _ = std::fs::write(dir().join("scan_cache.json"), s); } }
    let mut g = SCAN.lock().unwrap();
    g.items = items; g.perm = perm != 0; g.loading = false; g.started = true;
    crate::platform::wake();
}
pub fn scan() {
    {
        let mut g = SCAN.lock().unwrap();
        if g.items.is_empty() {
            if let Ok(s) = std::fs::read_to_string(dir().join("scan_cache.json")) {
                if let Ok(cached) = serde_json::from_str::<Vec<ScanItem>>(&s) {
                    if !cached.is_empty() { g.items = cached; g.perm = true; }
                }
            }
        }
        g.loading = true; g.started = true;
    }
    call(|e, a| e.call_method(a, "scan", "()V", &[]).map(|_| ()));
}
pub fn file_op(op: i32, paths: &[String]) {
    let joined = paths.join("\n");
    call(|e, a| {
        let s = e.new_string(&joined)?;
        e.call_method(a, "fileOp", "(ILjava/lang/String;)V", &[JValue::Int(op), JValue::Object(&s)]).map(|_| ())
    });
}
pub fn req_perm() { call(|e, a| e.call_method(a, "reqPerm", "()V", &[]).map(|_| ())); }
pub fn open_local(path: String) {
    std::thread::spawn(move || {
        let p = std::path::PathBuf::from(&path);
        match std::fs::read(&p) {
            Ok(mut data) => {
                if p.extension().map(|e| e.eq_ignore_ascii_case("obj")).unwrap_or(false) {
                    let h = String::from_utf8_lossy(&data[..data.len().min(65536)]).into_owned();
                    for l in h.lines().filter_map(|l| l.trim().strip_prefix("mtllib ")) {
                        if let Some(n) = std::path::Path::new(l.trim()).file_name() {
                            if let Ok(b) = std::fs::read(p.with_file_name(n)) { data.push(b'\n'); data.extend(b); }
                        }
                    }
                }
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "모델".into());
                push(Ev::File(File { path: Some(format!("{name}|{}", data.len())), name, data }));
            }
            Err(e) => push(Ev::Error(format!("파일을 열지 못했습니다: {e}"))),
        }
    });
}
pub fn favs_load() -> Vec<String> { std::fs::read_to_string(dir().join("favs.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() }
pub fn favs_save(v: &[String]) { if let Ok(s) = serde_json::to_string(v) { let _ = std::fs::write(dir().join("favs.json"), s); } }
pub fn recent_load() -> Vec<String> { std::fs::read_to_string(dir().join("recent.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() }
pub fn recent_save(v: &[String]) { if let Ok(s) = serde_json::to_string(v) { let _ = std::fs::write(dir().join("recent.json"), s); } }
pub fn open_acrobat(_: &str) -> bool { false } pub fn open_path(_: &str) {}
