@echo off
if "a"=="a" echo 1
if "a"=="b" echo 2
if not "a"=="b" echo 3
if /i ABC==abc echo 4
if ABC==abc echo 5
