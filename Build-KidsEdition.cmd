@echo off
setlocal
set "ROOT=%~dp0"
set "VCVARS="
if exist "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" (
    set "VCVARS=C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat"
) else if exist "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" (
    set "VCVARS=C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat"
) else if exist "C:\Program Files\Microsoft Visual Studio\2022\Professional\VC\Auxiliary\Build\vcvars64.bat" (
    set "VCVARS=C:\Program Files\Microsoft Visual Studio\2022\Professional\VC\Auxiliary\Build\vcvars64.bat"
)
if defined VCVARS (
    call "%VCVARS%" >nul 2>&1
)
cd /d "%ROOT%"
echo ============================================================================
echo  GTA VI Kids ^& Halal Edition (Under-18 Fursuit Mode) v1.1.0 - Build ^& Test
echo ============================================================================
cargo test -- --nocapture
if errorlevel 1 exit /b 1
cargo build --release
if errorlevel 1 exit /b 1
echo.
echo [OK] Built single drop-in DLL:
echo   %CD%\target\release\GTA6KidsEdition.dll
endlocal
