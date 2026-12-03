<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           tests/cmd/corpus/files/README.md -->
<!-- Responsibility:   Documents the corpus area files. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.6, 2026-12-03 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Area files

Cases of the file commands of [spec/cmd.md](../../../../spec/cmd.md) section 6.1:
`dir`, `copy`, `move`, `del`, `ren`, `md`, `rd`, `type`, `cd`, `pushd`, `popd` and
`mklink`. A case works only inside the case directory; the content of the
directory at the start comes from `<case>.files/`. The script of the case is in
the case directory too, so a case that lists the directory selects files with a
pattern. The cases need the file system and carry `"platform": "windows"` in
their run settings. The format of the files is defined in
[tests/cmd/README.md](../../README.md).
