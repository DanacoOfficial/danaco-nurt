# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/failing.Tests.ps1
# Responsibility:   Failing tests: the run reports every failure.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.11, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=2 failed=3 skipped=0

Describe 'Failures' {
    It 'passes before the failures' {
        1 | Should -Be 1
    }

    It 'fails on a wrong assertion' {
        2 | Should -Be 3
    }

    It 'fails on an exception' {
        throw 'unexpected error'
    }

    It 'fails on a non-terminating error that is made terminating' {
        Write-Error 'reported error' -ErrorAction Stop
    }

    It 'passes after the failures' {
        'ok' | Should -Be 'ok'
    }
}
