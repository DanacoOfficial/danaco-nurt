@echo off
call :a
echo done
goto :eof
:a
echo in a
call :b
echo out a
exit /b 0
:b
echo in b
