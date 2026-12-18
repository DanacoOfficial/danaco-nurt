# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/should-because.Tests.ps1
# Responsibility:   Tests of -Because and of the messages of failed assertions.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=4 failed=0 skipped=0

Describe 'Should messages' {
    It 'appends the reason of -Because' {
        { 1 | Should -Be 2 -Because 'reasons' } | Should -Throw '*because reasons*'
    }

    It 'names the expected and the actual value' {
        { 'a' | Should -Be 'b' } | Should -Throw "Expected 'b', but got 'a'"
    }

    It 'names the negated expectation' {
        { 1 | Should -Not -Be 1 } | Should -Throw 'to be different from the actual value'
    }

    It 'formats an array' {
        { @(1, 2) | Should -Be @(1, 3) } | Should -Throw 'Expected @(1, 3), but got @(1, 2)'
    }
}
