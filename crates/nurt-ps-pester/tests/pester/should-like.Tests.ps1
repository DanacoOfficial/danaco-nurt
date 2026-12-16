# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/should-like.Tests.ps1
# Responsibility:   Tests of the operator Should -Like.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.12, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=3 failed=0 skipped=0

Describe 'Should -Like' {
    It 'matches a wildcard' {
        'hello' | Should -Like 'h*o'
    }

    It 'does not match another wildcard' {
        'hello' | Should -Not -Like 'x*'
    }

    It 'fails for a non-matching wildcard' {
        { 'hello' | Should -Like 'x*' } | Should -Throw
    }
}
