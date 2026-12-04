@echo off
set x=1 && echo C || echo D
echo E & echo F
nosuchcmd2 2>nul && echo A || echo B
exit /b 0
