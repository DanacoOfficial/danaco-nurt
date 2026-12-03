@echo off
set x=1
call :f
echo %x%
goto :eof
:f
setlocal
set x=2
