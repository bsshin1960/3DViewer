"""안드로이드 앱 만들기. 이 파일이 있는 폴더 안의 것만으로 빌드한다. 사용: build.bat 두 번 누르기"""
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
import zipfile
print('안드로이드 앱을 만드는 중입니다. 처음에는 몇 분 걸립니다.')
JB = pathlib.Path(os.environ.get('JAVA_HOME_V3D') or 'C:/Program Files/Android/Android Studio/jbr'); need(JB / 'bin/javac.exe', 'Android Studio의 Java')
BT = S / 'tools/sdk/build-tools'; AJ = S / 'tools/sdk/android.jar'; B = S / 'tools/ndk/toolchains/llvm/prebuilt/windows-x86_64/bin'; KEY = S / 'android/sign.keystore'; PASS = S / 'android/sign.pass'
need(BT / 'aapt2.exe', 'SDK 도구'); need(AJ, 'android.jar'); need(B / 'clang.exe', 'NDK'); need(KEY, '서명 파일(새로 만들면 기존 앱 위에 설치되지 않습니다. 백업에서 가져오세요)'); need(PASS, '서명 비밀번호 파일(백업에서 가져오세요)')
cc = str(B / 'aarch64-linux-android26-clang.cmd'); tri = 'aarch64-linux-android'
env.update(JAVA_HOME=str(JB), CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=cc, CC_aarch64_linux_android=cc, AR_aarch64_linux_android=str(B / 'llvm-ar.exe')); env['PATH'] = str(JB / 'bin') + os.pathsep + env['PATH']
run('cargo', 'build', '--release', '--locked', '--lib', '-p', 'v3d-app', '--target', tri)
W = T / 'apk'; shutil.rmtree(W, ignore_errors=True); (W / 'cls').mkdir(parents=True)
run(BT / 'aapt2.exe', 'compile', '--dir', S / 'android/res', '-o', W / 'res.zip')
run(BT / 'aapt2.exe', 'link', '-o', W / 'a.apk', '-I', AJ, '--manifest', S / 'android/AndroidManifest.xml', W / 'res.zip')
run(JB / 'bin/javac.exe', '-encoding', 'UTF-8', '-nowarn', '-source', '11', '-target', '11', '-classpath', AJ, '-d', W / 'cls', S / 'android/java/kr/roc/v3d/Main.java', stderr=subprocess.DEVNULL)
run(JB / 'bin/java.exe', '-cp', BT / 'lib/d8.jar', 'com.android.tools.r8.D8', '--release', '--min-api', '26', '--lib', AJ, '--output', W, *sorted((W / 'cls').rglob('*.class')))
with zipfile.ZipFile(W / 'a.apk', 'a') as z: z.write(W / 'classes.dex', 'classes.dex', zipfile.ZIP_DEFLATED); z.write(T / tri / 'release/libv3d_app.so', 'lib/arm64-v8a/libv3d_app.so', zipfile.ZIP_STORED)
run(BT / 'zipalign.exe', '-f', '-P', '16', '4', W / 'a.apk', W / 'b.apk')
run(JB / 'bin/java.exe', '-jar', BT / 'lib/apksigner.jar', 'sign', '--ks', KEY, '--ks-pass', 'pass:' + PASS.read_text('ascii').strip(), '--out', W / 'c.apk', W / 'b.apk')
run(JB / 'bin/java.exe', '-jar', BT / 'lib/apksigner.jar', 'verify', '--print-certs', W / 'c.apk')
save(W / 'c.apk', '3DViewer.apk')
