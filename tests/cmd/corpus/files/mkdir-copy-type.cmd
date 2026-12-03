@echo off
mkdir sub
echo data> sub\a.txt
copy sub\a.txt b.txt >nul
type b.txt
