<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           tests/cmd/corpus/processes/README.md -->
<!-- Responsibility:   Documents the corpus area processes. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.7, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Area processes

Cases of sections 3.8 and 7 of [spec/cmd.md](../../../../spec/cmd.md): the
resolution of a command name with `PATH` and `PATHEXT`, the exit codes of
programs, pipes, redirections with the handles 0 to 9 and the device names, and
`start`. The cases need processes and carry `"platform": "windows"` in their run
settings. The format of the files is defined in
[tests/cmd/README.md](../../README.md).
