@echo off
set /a n=3+4*2
echo %n%
set /a n*=2
echo %n%
set /a m=n/5,k=n%%5
echo %m% %k%
