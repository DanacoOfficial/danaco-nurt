# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/should-exist.Tests.ps1
# Responsibility:   Tests of the operators Should -Exist and Should -FileContentMatch.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.12, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=6 failed=0 skipped=0

Describe 'Should -Exist and -FileContentMatch' {
    BeforeAll {
        $present = Join-Path $TestDrive 'present.txt'
        Set-Content -LiteralPath $present -Value @('first line', 'hello world')
        $absent = Join-Path $TestDrive 'absent.txt'
    }

    It 'finds an existing file' {
        $present | Should -Exist
    }

    It 'does not find a missing file' {
        $absent | Should -Not -Exist
    }

    It 'fails for a missing file' {
        { $absent | Should -Exist } | Should -Throw 'to exist'
    }

    It 'finds a line that matches' {
        $present | Should -FileContentMatch 'hello'
    }

    It 'does not find a line that does not match' {
        $present | Should -Not -FileContentMatch 'zzz'
    }

    It 'fails for a missing match' {
        { $present | Should -FileContentMatch 'zzz' } | Should -Throw
    }
}
