"""PC 프로그램 만들기. 이 파일이 있는 폴더 안의 것만으로 빌드한다. 사용: build.bat 두 번 누르기"""
import os, sys, shutil, subprocess, pathlib, time, json, hashlib, struct
from concurrent.futures import ThreadPoolExecutor
sys.stdout.reconfigure(encoding='utf-8')
S = pathlib.Path(__file__).resolve().parent; OUT = pathlib.Path(os.environ.get('V3D_OUT') or S); T = pathlib.Path(os.environ.get('CARGO_TARGET_DIR') or S / 'target')
MSYS = pathlib.Path(os.environ.get('MSYS_BIN') or 'C:/msys64/ucrt64/bin')
env = dict(os.environ, CARGO_TARGET_DIR=str(T)); env['PATH'] = os.pathsep.join([str(MSYS), str(pathlib.Path.home() / '.cargo/bin'), env['PATH']])
def stop(m): print('\n[실패]', m); sys.exit(1)
def run(*a, **k):
    if subprocess.run([str(x) for x in a], cwd=S, env=env, **k).returncode: stop('오류가 난 단계: ' + pathlib.Path(str(a[0])).name)
def need(p, m):
    if not pathlib.Path(p).exists(): stop(f'{m}이(가) 없습니다: {p}')
def pack(M):
    """변환기(exe + _internal)를 압축해 실행 파일 끝에 붙일 파일로 만든다. 읽는 쪽은 crates/app/src/bundle.rs"""
    try: from compression import zstd
    except ImportError: stop('Python 3.14 이상이 필요합니다(압축 기능).')
    exe = M / 'STEP_3D_PDF_변환기.exe'; src = [M / 'main.py', M / 'step3dpdf.spec', *(M / 'step3dpdf').glob('*.py'), *(M / 'step3dpdf').glob('*.dll'), *(p for p in (M / 'native').rglob('*') if p.suffix in ('.c', '.cc', '.cpp', '.h'))]
    if not exe.exists() or not (M / '_internal').exists() or max(p.stat().st_mtime for p in src) > exe.stat().st_mtime:
        print('변환기 소스가 바뀌어 변환기부터 만듭니다.')
        if subprocess.run([sys.executable, '-X', 'utf8', 'build.py'], cwd=M).returncode: stop('변환기를 만들지 못했습니다.')
    files = sorted((p for p in [exe, *(M / '_internal').rglob('*')] if p.is_file()), key=lambda p: (-p.stat().st_size, str(p))); rel = lambda p: p.relative_to(M).as_posix()
    key = hashlib.sha256(json.dumps([1, [(rel(p), p.stat().st_size, p.stat().st_mtime_ns) for p in files]]).encode()).hexdigest()[:16]; out = T / f'converter_{key}.pack'
    if out.exists(): return out
    print('변환기를 압축하는 중입니다. 30초쯤 걸립니다.'); G = [[] for _ in range(8)]; w = [0] * 8
    for p in files: i = w.index(min(w)); G[i].append(p); w[i] += p.stat().st_size
    P = zstd.CompressionParameter; opt = {P.compression_level: 19, P.window_log: 26}
    with ThreadPoolExecutor(min(8, max(1, (os.cpu_count() or 2) - 2))) as ex: Z = list(ex.map(lambda g: zstd.compress(b''.join(p.read_bytes() for p in g), options=opt), G))
    for p in T.glob('converter_*'): p.unlink()
    tmp = out.with_suffix('.tmp'); at = 0; groups = []
    with open(tmp, 'wb') as f:
        for z in Z: f.write(z); groups.append(dict(at=at, len=len(z), sha=hashlib.sha256(z).hexdigest())); at += len(z)
        f.write(json.dumps(dict(id=key, exe=exe.name, groups=groups, files=[dict(path=rel(p), group=i, size=p.stat().st_size) for i, g in enumerate(G) for p in g]), ensure_ascii=False).encode()); f.write(struct.pack('<Q', at))
    os.replace(tmp, out); return out
def join(exe, pk, to):
    """[exe][압축 묶음][목록][목록 시작][목록 길이][V3DPACK1]"""
    a, b = exe.read_bytes(), pk.read_bytes(); n = struct.unpack('<Q', b[-8:])[0]; x = json.loads(b[n:-8])
    for g in x['groups']: g['at'] += len(a)
    j = json.dumps(x, ensure_ascii=False).encode(); to.write_bytes(a + b[:n] + j + struct.pack('<QQ', len(a) + n, len(j)) + b'V3DPACK1'); return to
def save(src, name):
    try: shutil.copyfile(src, OUT / (name + '.new')); os.replace(OUT / (name + '.new'), OUT / name)
    except PermissionError: (OUT / (name + '.new')).unlink(missing_ok=True); stop(f'{name} 파일이 열려 있습니다. 프로그램을 닫고 다시 하세요.')
    print(f'\n[완료] {OUT / name}  {(OUT / name).stat().st_size / 1e6:.1f}MB  {time.time() - t0:.0f}초')
for q in (S, T):
    if not str(q).isascii(): stop(f'폴더 경로에 한글이 있으면 만들 수 없습니다. 영문 이름 폴더로 옮긴 뒤 다시 하세요.\n지금 위치: {q}')
t0 = time.time(); need(MSYS / 'gcc.exe', 'MSYS2 컴파일러'); shutil.which('cargo', path=env['PATH']) or stop('Rust(cargo)가 설치되어 있지 않습니다.')
print('PC 프로그램을 만드는 중입니다. 처음에는 몇 분 걸립니다.')
run('cargo', 'build', '--release', '--locked', '-p', 'v3d-app', '--bin', '3DViewer')
save(join(T / 'release/3DViewer.exe', pack(S / '3d_pdf_maker'), T / 'release/3DViewer_one.exe'), '3DViewer.exe')
