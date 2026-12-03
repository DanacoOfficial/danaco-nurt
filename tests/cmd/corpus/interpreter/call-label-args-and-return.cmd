@echo off
call :sub one "two three"
echo back %errorlevel%
goto :eof
:sub
echo [%1] [%2] [%3]
exit /b 3
