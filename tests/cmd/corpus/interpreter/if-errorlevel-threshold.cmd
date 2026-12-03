@echo off
nosuchcmd2 2>nul
if errorlevel 9009 echo 1
if errorlevel 9010 echo 2
if not errorlevel 9010 echo 3
