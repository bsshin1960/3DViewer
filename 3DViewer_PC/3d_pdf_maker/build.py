"""STEP 3D PDF 변환기 만들기. build.bat 두 번 누르기. C++ 부품(prcwriter.dll)은 소스가 바뀌었을 때만 다시 만든다(--native: 항상)."""
import os, sys, shutil, subprocess, pathlib, time
sys.stdout.reconfigure(encoding='utf-8')
S = pathlib.Path(__file__).resolve().parent; N = S / 'native'; DLL = S / 'step3dpdf/prcwriter.dll'; NAME = 'STEP_3D_PDF_변환기'; t0 = time.time()
MSYS = pathlib.Path(os.environ.get('MSYS_BIN') or 'C:/msys64/ucrt64/bin'); env = dict(os.environ, PATH=str(MSYS) + os.pathsep + os.environ['PATH'])
def stop(m): print('\n[실패]', m); sys.exit(1)
def native():
    if not str(S).isascii(): stop(f'폴더 경로에 한글이 있으면 C++ 부품을 만들 수 없습니다. 영문 이름 폴더로 옮긴 뒤 다시 하세요.\n지금 위치: {S}')
    if not (MSYS / 'g++.exe').exists(): stop(f'MSYS2 컴파일러가 없습니다: {MSYS}')
    print('C++ 부품을 만드는 중입니다.'); (N / 'obj').mkdir(exist_ok=True); inc = ['-Izlib', '-Iasymptote_prc/include']; jobs = []
    for f in ('adler32', 'compress', 'crc32', 'deflate', 'trees', 'zutil'): jobs.append((f, [MSYS / 'gcc.exe', '-O2', '-c', '-Izlib', f'zlib/{f}.c', '-o', f'obj/{f}.o']))
    for f in ('oPRCFile', 'PRCbitStream', 'PRCdouble', 'writePRC'): jobs.append((f, [MSYS / 'g++.exe', '-O2', '-w', '-D_USE_MATH_DEFINES', *inc, '-c', f'asymptote_prc/{f}.cc', '-o', f'obj/{f}.o']))
    jobs.append(('prcdll', [MSYS / 'g++.exe', '-O2', *inc, '-c', 'prcdll.cpp', '-o', 'obj/prcdll.o'])); run = [(n, subprocess.Popen([str(x) for x in c], cwd=N, env=env)) for n, c in jobs]
    if bad := [n for n, p in run if p.wait()]: stop('C++ 오류: ' + ', '.join(bad))
    new = N / 'obj/prcwriter.dll'
    if subprocess.run([str(MSYS / 'g++.exe'), '-shared', '-static', '-s', '-o', 'obj/prcwriter.dll', *(f'obj/{n}.o' for n, _ in jobs)], cwd=N, env=env).returncode: stop('C++ 부품을 묶지 못했습니다.')
    try: shutil.copyfile(new, DLL); new.unlink()
    except PermissionError: stop('변환기가 실행 중입니다. 닫고 다시 하세요.')
src = [p for p in N.rglob('*') if p.suffix in ('.c', '.cc', '.cpp', '.h') and 'prctools' not in p.parts]
if '--native' in sys.argv or not DLL.exists() or max(p.stat().st_mtime for p in src) > DLL.stat().st_mtime: native()
if '--dll' in sys.argv: print('[완료]', DLL); sys.exit()
miss = [m for m in ('PyInstaller', 'PySide6', 'OCP', 'pypdf', 'PIL', 'numpy') if subprocess.run([sys.executable, '-c', f'import importlib.util as u,sys;sys.exit(u.find_spec("{m}") is None)']).returncode]
if miss: stop('Python 라이브러리가 없습니다: ' + ', '.join(miss) + '\n명령 창에서: python -m pip install -r requirements.txt')
print('실행 파일을 만드는 중입니다. 2분쯤 걸립니다.')
if subprocess.run([sys.executable, '-m', 'PyInstaller', 'step3dpdf.spec', '--noconfirm', '--log-level', 'WARN'], cwd=S).returncode: stop('실행 파일을 만들지 못했습니다.')
D = S / 'dist' / NAME; exe = S / f'{NAME}.exe'; lib = S / '_internal'; old = S / '_internal_old'
if not (D / exe.name).exists() or not (D / '_internal').exists(): stop('만든 파일이 없습니다.')
if old.exists(): shutil.rmtree(old)
try:                                                    # 쓰는 중이면 이름 바꾸기가 실패하므로 원래 것이 남는다
    if exe.exists(): os.rename(exe, exe.with_suffix('.old'))
    if lib.exists(): os.rename(lib, old)
except OSError:
    if exe.with_suffix('.old').exists() and not exe.exists(): os.rename(exe.with_suffix('.old'), exe)
    stop('변환기가 실행 중입니다. 닫고 다시 하세요.')
try: shutil.copytree(D / '_internal', lib); shutil.copy2(D / exe.name, exe)
except OSError as e:
    shutil.rmtree(lib, ignore_errors=True); exe.unlink(missing_ok=True)
    if old.exists(): os.rename(old, lib)
    if exe.with_suffix('.old').exists(): os.rename(exe.with_suffix('.old'), exe)
    stop(f'복사하지 못해 원래 파일로 되돌렸습니다: {e}')
shutil.rmtree(old, ignore_errors=True); exe.with_suffix('.old').unlink(missing_ok=True)
print(f'\n[완료] {exe}  {time.time() - t0:.0f}초')
