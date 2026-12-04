<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           tests/cmd/corpus/interpreter/README.md -->
<!-- Responsibility:   Documents the corpus area interpreter. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.7, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Area interpreter

Cases of phase 7 for the statements and variable commands of
[spec/cmd.md](../../../../spec/cmd.md): `set`, `set /a`, `if`, `goto`, `call`,
`exit`, `setlocal`, `endlocal`, `shift`, `echo` and the display of lines with
echo on. The cases named `errorlevel-<command>-<outcome>` record the effect of
every internal command on `ERRORLEVEL` and decide the table of section 6.3 of the
specification. The format of the files is defined in
[tests/cmd/README.md](../../README.md).
