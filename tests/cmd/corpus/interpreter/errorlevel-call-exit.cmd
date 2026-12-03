@echo off
call :fail
if errorlevel 1 echo failed
echo %ERRORLEVEL%
exit /b 3
:fail
exit /b 2
