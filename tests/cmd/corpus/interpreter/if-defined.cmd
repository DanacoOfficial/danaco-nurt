@echo off
set x=1
if defined x echo 1
if defined y echo 2
if not defined y echo 3
