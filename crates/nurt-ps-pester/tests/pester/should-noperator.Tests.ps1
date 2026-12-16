# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/should-noperator.Tests.ps1
# Responsibility:   Tests of the pipeline forms of Should.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.12, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=6 failed=0 skipped=0

Describe 'Pipeline forms of Should' {
    It 'needs an operator' {
        { 1 | Should } | Should -Throw '*assertion operator*'
    }

    It 'takes a single value from the pipeline' {
        @(7) | Should -Be 7
    }

    It 'takes several values as one collection' {
        'a', 'b' | Should -HaveCount 2
    }

    It 'takes $null as a value' {
        $null | Should -Be $null
    }

    It 'compares $null with a value' {
        $null | Should -Not -Be 1
    }

    It 'takes the value of an expression' {
        (1 + 2) | Should -Be 3
    }
}
