# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/should-compare.Tests.ps1
# Responsibility:   Tests of the comparison operators of Should.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=7 failed=0 skipped=0

Describe 'Should comparison operators' {
    It 'checks -BeGreaterThan' {
        5 | Should -BeGreaterThan 3
    }

    It 'checks -BeLessThan' {
        3 | Should -BeLessThan 5
    }

    It 'checks -BeGreaterOrEqual with an equal value' {
        5 | Should -BeGreaterOrEqual 5
    }

    It 'checks -BeLessOrEqual with an equal value' {
        5 | Should -BeLessOrEqual 5
    }

    It 'negates -BeGreaterThan' {
        3 | Should -Not -BeGreaterThan 5
    }

    It 'fails -BeLessThan for a greater value' {
        { 5 | Should -BeLessThan 3 } | Should -Throw
    }

    It 'compares strings' {
        'b' | Should -BeGreaterThan 'a'
    }
}
