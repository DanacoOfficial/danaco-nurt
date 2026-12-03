@echo off
echo data>f.txt
if exist f.txt echo 1
if exist g.txt echo 2
if not exist g.txt echo 3
if exist *.txt echo 4
