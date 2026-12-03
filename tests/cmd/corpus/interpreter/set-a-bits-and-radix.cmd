@echo off
set /a a=0x10+010
set /a "b=1<<4"
set /a "c=~0"
set /a "d=5^3"
set /a "e=6&3"
set /a "f=6|1"
echo %a% %b% %c% %d% %e% %f%
