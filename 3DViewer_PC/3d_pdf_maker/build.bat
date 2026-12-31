@echo off
chcp 65001 >nul
cd /d "%~dp0"
set PY=python
if exist C:\Python314\python.exe set PY=C:\Python314\python.exe
"%PY%" -X utf8 build.py
if not "%1"=="auto" pause
