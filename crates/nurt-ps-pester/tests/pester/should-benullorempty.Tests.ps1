# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/should-benullorempty.Tests.ps1
# Responsibility:   Tests of the operator Should -BeNullOrEmpty.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=6 failed=0 skipped=0

Describe 'Should -BeNullOrEmpty' {
    It 'accepts $null' {
        $null | Should -BeNullOrEmpty
    }

    It 'accepts an empty string' {
        '' | Should -BeNullOrEmpty
    }

    It 'accepts an empty array' {
        @() | Should -BeNullOrEmpty
    }

    It 'rejects a string with text when negated' {
        'x' | Should -Not -BeNullOrEmpty
    }

    It 'rejects an array with an element when negated' {
        @(1) | Should -Not -BeNullOrEmpty
    }

    It 'fails for a value' {
        { 5 | Should -BeNullOrEmpty } | Should -Throw
    }
}
