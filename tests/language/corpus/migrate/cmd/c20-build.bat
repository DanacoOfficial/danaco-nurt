@echo off
rem Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
rem Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
rem https://github.com/DanacoOfficial | support@danaco-group.pl
rem A build script: operators, a change of directory and constructs without an equivalent.
cd /d D:\srv\app
mkdir D:\srv\app\out && copy /y D:\srv\app\app.conf D:\srv\app\out\
echo start & echo next
del D:\srv\app\old.log >nul 2>&1
rd D:\srv\app\gone || echo not removed
set TARGET=release
if exist D:\srv\app\out\app.conf (
  echo found
)
for %%f in (D:\srv\app\*.log) do del %%f
:finish
goto finish
