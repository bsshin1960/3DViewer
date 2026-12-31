"""웹 프로그램 만들기. 이 파일이 있는 폴더 안의 것만으로 빌드한다. 사용: build.bat 두 번 누르기"""
import os, sys, shutil, subprocess, pathlib, time
sys.stdout.reconfigure(encoding='utf-8')
S = pathlib.Path(__file__).resolve().parent; OUT = pathlib.Path(os.environ.get('V3D_OUT') or S); T = pathlib.Path(os.environ.get('CARGO_TARGET_DIR') or S / 'target')
MSYS = pathlib.Path(os.environ.get('MSYS_BIN') or 'C:/msys64/ucrt64/bin')
env = dict(os.environ, CARGO_TARGET_DIR=str(T)); env['PATH'] = os.pathsep.join([str(MSYS), str(pathlib.Path.home() / '.cargo/bin'), env['PATH']])
def stop(m): print('\n[실패]', m); sys.exit(1)
def run(*a, **k):
    if subprocess.run([str(x) for x in a], cwd=S, env=env, **k).returncode: stop('오류가 난 단계: ' + pathlib.Path(str(a[0])).name)
def need(p, m):
    if not pathlib.Path(p).exists(): stop(f'{m}이(가) 없습니다: {p}')
def save(src, name):
    try: shutil.copyfile(src, OUT / name)
    except PermissionError: stop(f'{name} 파일이 열려 있습니다. 프로그램을 닫고 다시 하세요.')
    print(f'\n[완료] {OUT / name}  {(OUT / name).stat().st_size / 1e6:.1f}MB  {time.time() - t0:.0f}초')
for q in (S, T):
    if not str(q).isascii(): stop(f'폴더 경로에 한글이 있으면 만들 수 없습니다. 영문 이름 폴더로 옮긴 뒤 다시 하세요.\n지금 위치: {q}')
t0 = time.time(); need(MSYS / 'gcc.exe', 'MSYS2 컴파일러'); shutil.which('cargo', path=env['PATH']) or stop('Rust(cargo)가 설치되어 있지 않습니다.')
import gzip, base64, zlib
print('웹 버전을 만드는 중입니다. 처음에는 몇 분 걸립니다.')
bg = S / 'tools/wasm-bindgen.exe'; need(bg, '웹 변환 도구'); env['CARGO_PROFILE_RELEASE_STRIP'] = 'false'; tri = 'wasm32-unknown-unknown'
run('cargo', 'build', '--release', '--locked', '--lib', '-p', 'v3d-app', '--target', tri)
W = T / 'web'; W.mkdir(parents=True, exist_ok=True)
run(bg, '--target', 'no-modules', '--no-typescript', '--remove-name-section', '--remove-producers-section', '--out-dir', W, T / tri / 'release/v3d_app.wasm')
z = gzip.compress((W / 'v3d_app_bg.wasm').read_bytes(), 9, mtime=0); g = (W / 'v3d_app.js').read_text('utf-8').replace('</script', '<\\/script')
h = (S / 'web/index.html').read_text('utf-8').replace('@GLUE@', g).replace('@WASM@', base64.b64encode(z).decode())
(W / 'out.html').write_text(h, 'utf-8', newline='\n'); (S / 'assets/viewer.html.z').write_bytes(zlib.compress(h.encode(), 6))
save(W / 'out.html', '3DViewer.html')
