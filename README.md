# 3D 뷰어 (PC · 웹 · 안드로이드)

3D PDF, STP, GLB, STL, OBJ 파일을 여는 뷰어다. PC 프로그램은 STP, GLB, STL, OBJ를 3D PDF로 변환한다. 현재 버전은 1.3이다.

| 폴더 | 만들어지는 파일 | 만드는 방법 |
|---|---|---|
| `3DViewer_PC` | `3DViewer.exe` (변환기 포함) | [만드는_방법.md](3DViewer_PC/만드는_방법.md) |
| `3DViewer_Web` | `3DViewer.html` | [만드는_방법.md](3DViewer_Web/만드는_방법.md) |
| `3DViewer_Android` | `3DViewer.apk` | [만드는_방법.md](3DViewer_Android/만드는_방법.md) |

- 개발 계획서: [3D뷰어_개발계획서_R2.pdf](3D뷰어_개발계획서_R2.pdf) (원본은 `계획서_원본`)
- 사용 설명서: 각 폴더의 PDF (원본은 `docs/manual`)

## 여기에 없는 것

| 없는 것 | 준비하는 방법 |
|---|---|
| 완성된 실행 파일 | 각 폴더의 `build.bat`으로 만든다 |
| `3DViewer_Android/tools/ndk` | Android NDK r30 (30.0.16248370, Windows)을 받아 압축을 풀고 이 이름으로 둔다 |
| `3DViewer_Android/tools/sdk` | `android.jar`와, Android SDK Build-Tools 36.1.0의 내용을 넣은 `build-tools` 폴더를 둔다 |
| `3DViewer_Android/android/sign.keystore`, `sign.pass` | 앱 서명 파일과 비밀번호. 따로 보관한 것을 가져온다. **절대 올리지 않는다** |
| 시험용 모델과 시험 도구 | 만드는 데는 필요하지 않다 |

받은 폴더는 한글이 없는 경로에 둔다. PC 변환기를 만들려면 먼저 `python -m pip install -r 3DViewer_PC/3d_pdf_maker/requirements.txt`를 실행한다.
