@echo off
rem Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
rem Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
rem https://github.com/DanacoOfficial | support@danaco-group.pl
rem C06 to C10 and C12: copy, move, delete, rename, type and dir.
copy /y D:\etc\app.conf D:\srv\backup\app.conf
copy D:\srv\app\static\*.css D:\srv\www\
move /y D:\srv\app\report.txt D:\srv\app\archive\
del /q D:\srv\app\old.log D:\srv\app\older.log
del /q D:\srv\app\build\*.tmp
ren D:\srv\app\app.conf app.conf.bak
type D:\srv\app\app.conf.bak
dir D:\srv\app
