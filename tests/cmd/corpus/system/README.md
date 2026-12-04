<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           tests/cmd/corpus/system/README.md -->
<!-- Responsibility:   Documents the corpus area system. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.7, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Area system

Cases of the system commands `ver`, `title`, `color`, `cls`, `pause`, `prompt`,
`path`, `date`, `time`, `vol`, `verify`, `break`, `chcp`, `assoc`, `ftype` and of
the native replacements `where`, `find`, `findstr`, `sort`, `more`, `timeout`,
`choice` and `clip` of [spec/cmd.md](../../../../spec/cmd.md) sections 6.1 and
6.2. A case does not print the version of Windows, the date, the time, the volume
serial number or a path outside the case directory, because those differ between
machines. The format of the files is defined in
[tests/cmd/README.md](../../README.md).
