@goto :start
rem Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
rem Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
rem https://github.com/DanacoOfficial | support@danaco-group.pl
rem
rem Module:           tools/cmd-oracle/record.cmd
rem Responsibility:   Records the expected results of the corpus tests/cmd/corpus from the real cmd.exe.
rem Dependencies:     cmd.exe, Windows PowerShell 5.1, tools/cmd-oracle/record.ps1
rem Author:           Danaco Official
rem Version:          0.1.12, 2026-12-04
rem License:          see the LICENSE file or https://www.danaco-group.pl
rem
rem Usage:   record.cmd [filter]
rem          filter: text that the full path of a case must contain, without
rem                  regard to case; without it every case is recorded.
rem Variable NURT_ORACLE_WORK: work directory (default %SystemDrive%\nurt-oracle).
rem Exit code: 0 all cases recorded, 1 at least one case failed, 2 setup error.
rem The lines above are never executed: the first line jumps over them, so the
rem characters of the header are not parsed.

:start
@echo off
setlocal EnableExtensions DisableDelayedExpansion

set "HERE=%~dp0"
for %%I in ("%HERE%..\..") do set "ROOT=%%~fI"
set "CORPUS=%ROOT%\tests\cmd\corpus"
set "FILTER=%~1"
if not defined NURT_ORACLE_WORK set "NURT_ORACLE_WORK=%SystemDrive%\nurt-oracle"
set "WORK=%NURT_ORACLE_WORK%"
set "PS=%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe"
set "FINDSTR=%SystemRoot%\System32\findstr.exe"
set "RECORDER=%HERE%record.ps1"
set "COUNT=0"
set "FAILED=0"

if not exist "%CORPUS%" goto :no_corpus
if not exist "%PS%" goto :no_powershell
if not exist "%WORK%" mkdir "%WORK%"
if not exist "%WORK%" goto :no_work

for /r "%CORPUS%" %%F in (*.cmd) do call :record "%%~fF"

cd /d "%WORK%"
if exist "%WORK%\run" rd /s /q "%WORK%\run"
echo record.cmd: recorded %COUNT% case(s), %FAILED% failure(s)
if not "%FAILED%"=="0" exit /b 1
exit /b 0

:record
set "CASE=%~f1"
set "NAME=%~n1"
set "BASE=%~dpn1"
set "RUN=%WORK%\run"
cd /d "%WORK%"
set "TEST=%CASE:.files\=%"
if not "%TEST%"=="%CASE%" exit /b 0
if not defined FILTER goto :filter_ok
echo %CASE%| "%FINDSTR%" /i /l /c:"%FILTER%" >nul
if errorlevel 1 exit /b 0
:filter_ok
if exist "%RUN%" rd /s /q "%RUN%"
mkdir "%RUN%\case" "%RUN%\meta"
if errorlevel 1 goto :fail_case
if exist "%BASE%.files" xcopy "%BASE%.files" "%RUN%\case" /e /i /q /y >nul
copy /y "%CASE%" "%RUN%\case\%NAME%.cmd" >nul
if errorlevel 1 goto :fail_case
"%PS%" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "%RECORDER%" -Mode Prepare -Case "%CASE%" -Run "%RUN%"
if errorlevel 1 goto :fail_case
call "%RUN%\meta\launch.cmd"
"%PS%" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "%RECORDER%" -Mode Finish -Case "%CASE%" -Run "%RUN%"
if errorlevel 1 goto :fail_case
set /a COUNT+=1
exit /b 0

:fail_case
>&2 echo record.cmd: failed: %CASE%
set /a FAILED+=1
exit /b 0

:no_corpus
>&2 echo record.cmd: the directory %CORPUS% does not exist
exit /b 2

:no_powershell
>&2 echo record.cmd: Windows PowerShell was not found at %PS%
exit /b 2

:no_work
>&2 echo record.cmd: the work directory %WORK% cannot be created
exit /b 2
