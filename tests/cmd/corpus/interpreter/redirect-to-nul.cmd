@echo off
echo hidden>nul
echo shown
nosuchcmd2 2>nul
echo end
exit /b 0
