# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/should-contain.Tests.ps1
# Responsibility:   Tests of the operators Should -Contain and Should -HaveCount.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=7 failed=0 skipped=0

Describe 'Should -Contain and -HaveCount' {
    It 'finds an element' {
        @(1, 2, 3) | Should -Contain 2
    }

    It 'does not find a missing element' {
        @('a', 'b') | Should -Not -Contain 'c'
    }

    It 'fails for a missing element' {
        { @(1, 2) | Should -Contain 5 } | Should -Throw
    }

    It 'counts three elements' {
        @(1, 2, 3) | Should -HaveCount 3
    }

    It 'counts an empty array' {
        @() | Should -HaveCount 0
    }

    It 'counts a single value as one element' {
        'x' | Should -HaveCount 1
    }

    It 'fails for another count' {
        { @(1, 2) | Should -HaveCount 3 } | Should -Throw
    }
}
