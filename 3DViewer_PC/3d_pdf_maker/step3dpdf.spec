# pyinstaller step3dpdf.spec --noconfirm
from PyInstaller.utils.hooks import collect_dynamic_libs
a = Analysis(['main.py'], binaries=[('step3dpdf/prcwriter.dll', 'step3dpdf')] + collect_dynamic_libs('cadquery_ocp'), datas=[('licenses', 'licenses')],
             hiddenimports=['step3dpdf.stepviews', 'step3dpdf.convert', 'step3dpdf.model'],
             excludes=['tkinter', 'matplotlib', 'scipy', 'pandas', 'IPython', 'vtk', 'vtkmodules', 'PySide6.QtWebEngineCore', 'PySide6.QtWebEngineWidgets', 'PySide6.QtQml', 'PySide6.QtQuick', 'PySide6.Qt3DCore', 'pymupdf', 'fitz', 'reportlab', 'playwright', 'torch', 'cv2'])
exe = EXE(PYZ(a.pure), a.scripts, exclude_binaries=True, name='STEP_3D_PDF_변환기', console=False, icon='app.ico')
coll = COLLECT(exe, a.binaries, a.datas, name='STEP_3D_PDF_변환기')
