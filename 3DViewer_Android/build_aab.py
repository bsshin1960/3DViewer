"""Google Play 출시용 서명 AAB(Android App Bundle) 빌드 및 검증 스크립트"""
import os, sys, shutil, struct, subprocess, pathlib, time, zipfile
sys.stdout.reconfigure(encoding='utf-8')

S = pathlib.Path(__file__).resolve().parent
T = pathlib.Path(os.environ.get('CARGO_TARGET_DIR') or S / 'target')
JB = pathlib.Path(os.environ.get('JAVA_HOME_V3D') or 'C:/Program Files/Android/Android Studio/jbr')
BT = S / 'tools/sdk/build-tools'
AJ = S / 'tools/sdk/android.jar'
KEY = S / 'android/sign.keystore'
PASS = S / 'android/sign.pass'
ALIAS = 'v3d'
OUT_DIR = S / 'release'
OUT_DIR.mkdir(parents=True, exist_ok=True)
AAB_OUT = OUT_DIR / '3DViewer_v1.4_release.aab'

def stop(m):
    print('\n[실패]', m)
    sys.exit(1)

def run(*a, **k):
    r = subprocess.run([str(x) for x in a], cwd=S, **k)
    if r.returncode:
        stop('오류 단계: ' + pathlib.Path(str(a[0])).name)

def find_bundletool_cp(work_dir):
    env_bt = os.environ.get('BUNDLETOOL_JAR')
    if env_bt and pathlib.Path(env_bt).exists():
        return ['-jar', str(env_bt)]
    cache = pathlib.Path.home() / '.gradle/caches/modules-2/files-2.1'
    if not cache.exists():
        stop('Gradle 캐시에서 bundletool을 찾을 수 없습니다.')
    want = ('bundletool-', 'protobuf-java', 'guava-', 'failureaccess', 'jcommander', 'aapt2-proto',
            'jsr305', 'error_prone', 'auto-value', 'javax.inject', 'dagger', 'gson', 'zipflinger',
            'apksig', 'commons-io', 'commons-codec', 'kotlin-stdlib', 'jose4j', 'slf4j', 'listenablefuture',
            'checker-qual', 'j2objc', 'grpc', 'perfmark')
    seen = {}
    for p in cache.rglob('*.jar'):
        n = p.name
        if n.endswith(('-sources.jar', '-javadoc.jar')): continue
        if any(w in n for w in want):
            key = n.split('-')[0] + ('-'.join(n.split('-')[:2]) if n.startswith(('protobuf', 'aapt2', 'commons', 'kotlin', 'auto')) else '')
            # Keep newest/lexicographically latest version
            if key not in seen or str(p) > str(seen[key]):
                seen[key] = p
    if not any('bundletool-' in p.name for p in seen.values()):
        stop('bundletool-*.jar를 찾을 수 없습니다.')
    cp_file = work_dir / 'bt_cp.arg'
    cp_str = os.pathsep.join(p.as_posix() for p in sorted(seen.values()))
    cp_file.write_text(f'-cp\n"{cp_str}"\ncom.android.tools.build.bundletool.BundleToolMain\n', encoding='utf-8')
    return [f'@{cp_file}']

t0 = time.time()
so_path = T / 'aarch64-linux-android/release/libv3d_app.so'
if not so_path.exists():
    stop(f'네이티브 라이브러리가 없습니다. 먼저 build.py를 실행하세요: {so_path}')

# 16KB ELF 페이지 정렬 검증
d = so_path.read_bytes()
e_phoff, = struct.unpack_from('<Q', d, 32)
e_phentsize, e_phnum = struct.unpack_from('<HH', d, 54)
aligns = [struct.unpack_from('<Q', d, e_phoff + i * e_phentsize + 48)[0]
          for i in range(e_phnum) if struct.unpack_from('<I', d, e_phoff + i * e_phentsize)[0] == 1]
if not aligns or any(a < 16384 for a in aligns):
    stop(f'16KB 메모리 페이지 정렬 미충족: {[hex(a) for a in aligns]}')
print(f'[확인] 16KB ELF 정렬 통과: {[hex(a) for a in aligns]}')

W = T / 'aab_work'
shutil.rmtree(W, ignore_errors=True)
(W / 'cls').mkdir(parents=True)
(W / 'base').mkdir(parents=True)
bt_args = find_bundletool_cp(W)
print('[확인] bundletool 클래스패스 준비 완료')

# 1. 리소스 proto-format 컴파일/링크
run(BT / 'aapt2.exe', 'compile', '--dir', S / 'android/res', '-o', W / 'res.zip')
run(BT / 'aapt2.exe', 'link', '--proto-format', '-o', W / 'base_proto.apk', '-I', AJ,
    '--manifest', S / 'android/AndroidManifest.xml', '--min-sdk-version', '26', '--target-sdk-version', '35', W / 'res.zip')

# 2. Java 컴파일 & DEX 변환
run(JB / 'bin/javac.exe', '-encoding', 'UTF-8', '-nowarn', '-source', '11', '-target', '11',
    '-classpath', AJ, '-d', W / 'cls', S / 'android/java/kr/roc/v3d/Main.java', stderr=subprocess.DEVNULL)
run(JB / 'bin/java.exe', '-cp', BT / 'lib/d8.jar', 'com.android.tools.r8.D8', '--release', '--min-api', '26',
    '--lib', AJ, '--output', W, *sorted((W / 'cls').rglob('*.class')))

# 3. base.zip 모듈 패키징
base_zip = W / 'base.zip'
with zipfile.ZipFile(W / 'base_proto.apk', 'r') as zin, zipfile.ZipFile(base_zip, 'w', zipfile.ZIP_DEFLATED) as zout:
    for info in zin.infolist():
        data = zin.read(info.filename)
        if info.filename == 'AndroidManifest.xml':
            zout.writestr('manifest/AndroidManifest.xml', data)
        else:
            zout.writestr(info.filename, data)
    zout.write(W / 'classes.dex', 'dex/classes.dex', zipfile.ZIP_DEFLATED)
    zout.write(so_path, 'lib/arm64-v8a/libv3d_app.so', zipfile.ZIP_DEFLATED)

# 4. AAB 생성
if AAB_OUT.exists():
    AAB_OUT.unlink()
run(JB / 'bin/java.exe', *bt_args, 'build-bundle', f'--modules={base_zip}', f'--output={AAB_OUT}')

# 5. 서명 (jarsigner)
pw = PASS.read_text('ascii').strip()
run(JB / 'bin/jarsigner.exe', '-keystore', KEY, '-storepass', pw, '-keypass', pw,
    '-digestalg', 'SHA-256', '-sigalg', 'SHA256withRSA', AAB_OUT, ALIAS)

# 6. bundletool 구조 검증 + 서명 검증
run(JB / 'bin/java.exe', *bt_args, 'validate', f'--bundle={AAB_OUT}')
run(JB / 'bin/jarsigner.exe', '-verify', AAB_OUT)

print(f'\n[완료] {AAB_OUT}  {AAB_OUT.stat().st_size / 1e6:.1f}MB  {time.time() - t0:.1f}초')
