@echo off
setlocal EnableDelayedExpansion
set x=1
if 1==1 (
set x=2
echo !x! %x%
)
