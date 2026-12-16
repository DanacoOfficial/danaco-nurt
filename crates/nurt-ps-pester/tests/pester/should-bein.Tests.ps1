# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/should-bein.Tests.ps1
# Responsibility:   Tests of the operator Should -BeIn.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.12, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=3 failed=0 skipped=0

Describe 'Should -BeIn' {
    It 'finds the value in the collection' {
        2 | Should -BeIn @(1, 2, 3)
    }

    It 'does not find another value' {
        5 | Should -Not -BeIn @(1, 2)
    }

    It 'fails for a missing value' {
        { 5 | Should -BeIn @(1, 2) } | Should -Throw 'to be found in collection'
    }
}
