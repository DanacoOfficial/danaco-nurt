# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/mock-cmdlet.Tests.ps1
# Responsibility:   Tests of Mock on a cmdlet.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.11, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=3 failed=0 skipped=0

Describe 'Mock of a cmdlet' {
    It 'replaces the cmdlet' {
        Mock Get-Date { [datetime] '2001-02-03' }
        (Get-Date).Year | Should -Be 2001
    }

    It 'restores the cmdlet after the test' {
        (Get-Date).Year | Should -BeGreaterThan 2020
    }

    It 'fails for a command that does not exist' {
        { Mock Get-PesterMissingCommand { 1 } } | Should -Throw 'Could not find the command'
    }
}
