@echo off
set /a n=0
:again
set /a n+=1
if %n% lss 3 goto again
echo n=%n%
