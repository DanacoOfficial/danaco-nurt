# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/should-throw.Tests.ps1
# Responsibility:   Tests of the operator Should -Throw.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=8 failed=0 skipped=0

Describe 'Should -Throw' {
    It 'passes when the block throws' {
        { throw 'boom' } | Should -Throw
    }

    It 'checks the message by a positional value' {
        { throw 'boom' } | Should -Throw 'boom'
    }

    It 'checks the message by -ExpectedMessage' {
        { throw 'boom' } | Should -Throw -ExpectedMessage 'bo'
    }

    It 'checks the error id' {
        { throw 'boom' } | Should -Throw -ErrorId 'boom'
    }

    It 'passes when the block does not throw and the operator is negated' {
        { 1 } | Should -Not -Throw
    }

    It 'passes for another message when negated' {
        { throw 'boom' } | Should -Not -Throw 'other'
    }

    It 'fails when the block does not throw' {
        { { 1 } | Should -Throw } | Should -Throw 'no exception was thrown'
    }

    It 'fails when the message differs' {
        { { throw 'boom' } | Should -Throw 'other' } | Should -Throw
    }
}
