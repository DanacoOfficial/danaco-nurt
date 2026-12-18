# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/should-be.Tests.ps1
# Responsibility:   Tests of the operator Should -Be.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=6 failed=0 skipped=0

Describe 'Should -Be' {
    It 'compares integers' {
        1 | Should -Be 1
    }

    It 'compares strings without regard to case' {
        'ABC' | Should -Be 'abc'
    }

    It 'compares arrays element by element' {
        @(1, 2, 3) | Should -Be @(1, 2, 3)
    }

    It 'fails for different values' {
        { 1 | Should -Be 2 } | Should -Throw 'Expected 2, but got 1'
    }

    It 'passes for different values when negated' {
        1 | Should -Not -Be 2
    }

    It 'fails for equal values when negated' {
        { 1 | Should -Not -Be 1 } | Should -Throw
    }
}
