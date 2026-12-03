@echo off
echo one two| findstr /c:"two"
echo %ERRORLEVEL%
