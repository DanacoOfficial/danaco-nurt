# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/skip.Tests.ps1
# Responsibility:   Tests of -Skip and Set-ItResult.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=2 failed=0 skipped=5

Describe 'Skip' {
    It 'skips a test' -Skip {
        throw 'must not run'
    }

    It 'runs a test with -Skip:$false' -Skip:$false {
        1 | Should -Be 1
    }

    It 'skips a test without a script block'

    Context 'skipped block' -Skip {
        It 'skips the tests of the block' {
            throw 'must not run'
        }
    }
}

Describe 'Set-ItResult' {
    It 'marks the test as skipped and ends it' {
        Set-ItResult -Skipped -Because 'a reason'
        throw 'must not run'
    }

    It 'marks the test as skipped for -Inconclusive' {
        Set-ItResult -Inconclusive -Because 'a reason'
        throw 'must not run'
    }

    It 'runs a normal test after a skipped one' {
        $true | Should -BeTrue
    }
}
