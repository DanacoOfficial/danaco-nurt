@echo off
echo one>out.txt
echo two>>out.txt
set /p v=<out.txt
echo [%v%]
