@echo off
rem Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
rem Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
rem https://github.com/DanacoOfficial | support@danaco-group.pl
rem C04 and C05: mkdir and rmdir.
mkdir D:\srv\app\logs
md D:\srv\app\out\reports D:\srv\app\out\tmp
rd /s /q D:\srv\app\build
rmdir D:\srv\app\empty
