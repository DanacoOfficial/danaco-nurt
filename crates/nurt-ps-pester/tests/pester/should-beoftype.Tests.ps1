# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/should-beoftype.Tests.ps1
# Responsibility:   Tests of the operator Should -BeOfType.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.11, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=4 failed=0 skipped=0

Describe 'Should -BeOfType' {
    It 'accepts a type literal' {
        1 | Should -BeOfType [int]
    }

    It 'accepts a type name' {
        'text' | Should -BeOfType 'string'
    }

    It 'rejects another type' {
        { 1 | Should -BeOfType [string] } | Should -Throw
    }

    It 'passes for another type when negated' {
        1 | Should -Not -BeOfType [string]
    }
}
