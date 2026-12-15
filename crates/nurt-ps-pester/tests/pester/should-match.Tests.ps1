# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/should-match.Tests.ps1
# Responsibility:   Tests of the operators Should -Match and Should -MatchExactly.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.11, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=5 failed=0 skipped=0

Describe 'Should -Match' {
    It 'matches a regular expression' {
        'abc123' | Should -Match '\d+'
    }

    It 'ignores case' {
        'ABC' | Should -Match 'abc'
    }

    It 'does not match' {
        { 'abc' | Should -Match '^x' } | Should -Throw
    }

    It 'respects case with -MatchExactly' {
        'ABC' | Should -Not -MatchExactly 'abc'
    }

    It 'accepts the same case with -MatchExactly' {
        'abc' | Should -MatchExactly 'a.c'
    }
}
