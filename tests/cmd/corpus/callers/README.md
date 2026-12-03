<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           tests/cmd/corpus/callers/README.md -->
<!-- Responsibility:   Documents the corpus area callers. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.6, 2026-12-03 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Area callers

Cases of the command lines that other programs write, listed in
[spec/cmd.md](../../../../spec/cmd.md) section 2.3: Rust `std::process::Command`
for a batch file, Node.js and npm (`/d /s /c`), Python `subprocess`, MSBuild
`Exec` and the Visual Studio Developer Command Prompt (`/k`). Every case has
`command_line` in its run settings; the script of the case is started through
the marker `{SCRIPT}`. The format of the files is defined in
[tests/cmd/README.md](../../README.md).
