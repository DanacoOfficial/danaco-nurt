@echo off
setlocal EnableDelayedExpansion
set "s=hello"
echo !s:l=L! !s:~1,3!
