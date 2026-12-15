# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/should-beexactly.Tests.ps1
# Responsibility:   Tests of the operator Should -BeExactly.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.11, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=3 failed=0 skipped=0

Describe 'Should -BeExactly' {
    It 'accepts the same case' {
        'abc' | Should -BeExactly 'abc'
    }

    It 'rejects a different case' {
        { 'ABC' | Should -BeExactly 'abc' } | Should -Throw
    }

    It 'passes for a different case when negated' {
        'a' | Should -Not -BeExactly 'A'
    }
}
