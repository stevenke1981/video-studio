@echo off
setlocal
REM ─────────────────────────────────────────────────────────────────────────
REM  Video Studio — Qt/CXX-Qt GUI build & run helper (Windows / MSVC)
REM
REM  Usage:
REM    qt.bat                     -> cargo build -p video-studio-qt
REM    qt.bat run -p video-studio-qt
REM    qt.bat build --release -p video-studio-qt
REM
REM  Sets up the MSVC toolchain (via vswhere) and the Qt 6 environment so the
REM  CXX-Qt build can locate qmake/CMake and the correct MSVC link.exe.
REM ─────────────────────────────────────────────────────────────────────────

REM ── Locate MSVC vcvarsall.bat via vswhere ────────────────────────────────
set "VSWHERE=C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe"
for /f "usebackq delims=" %%i in (`"%VSWHERE%" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "VS_PATH=%%i"
if not defined VS_PATH (
    echo [qt.bat] ERROR: MSVC Build Tools with C++ workload not found.
    exit /b 1
)
call "%VS_PATH%\VC\Auxiliary\Build\vcvarsall.bat" x64 || exit /b 1

REM ── Qt 6 environment ─────────────────────────────────────────────────────
set "QT_DIR=C:\Qt\6.7.3\msvc2019_64"
if not exist "%QT_DIR%\bin\qmake.exe" (
    echo [qt.bat] ERROR: Qt not found at %QT_DIR%.
    exit /b 1
)
set "PATH=%QT_DIR%\bin;%PATH%"
set "CMAKE_PREFIX_PATH=%QT_DIR%"
set "QML_IMPORT_PATH=%QT_DIR%\qml"
set "QML2_IMPORT_PATH=%QT_DIR%\qml"

REM ── Force MSVC to treat generated C++ sources as UTF-8 ───────────────────
REM  qmlcachegen embeds the QML's UTF-8 string literals (Chinese UI text) into
REM  the generated .cpp as QStringLiteral. Without /utf-8, cl.exe decodes them
REM  with the system ANSI code page (950/Big5 here) and fails with C2001
REM  "newline in constant" / C4819. cc-rs forwards CXXFLAGS to cl.exe.
set "CXXFLAGS=/utf-8"

REM ── Run cargo (default: build) ───────────────────────────────────────────
if "%~1"=="" (
    cargo build -p video-studio-qt
) else (
    cargo %*
)
endlocal
