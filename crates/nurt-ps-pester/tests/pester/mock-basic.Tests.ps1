# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/mock-basic.Tests.ps1
# Responsibility:   Tests of Mock and Should -Invoke.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.12, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=6 failed=0 skipped=0

Describe 'Mock' {
    BeforeAll {
        function global:Get-PesterThing { 'real' }
    }

    It 'replaces the command' {
        Mock Get-PesterThing { 'mocked' }
        Get-PesterThing | Should -Be 'mocked'
    }

    It 'restores the command after the test' {
        Get-PesterThing | Should -Be 'real'
    }

    It 'counts the calls' {
        Mock Get-PesterThing { 'counted' }
        $null = Get-PesterThing
        $null = Get-PesterThing
        Should -Invoke Get-PesterThing -Times 2 -Exactly
    }

    It 'accepts a minimum number of calls' {
        Mock Get-PesterThing { 'counted' }
        $null = Get-PesterThing
        $null = Get-PesterThing
        Should -Invoke Get-PesterThing -Times 1
    }

    It 'checks that a command was not called' {
        Mock Get-PesterThing { 'unused' }
        Should -Not -Invoke Get-PesterThing
    }

    It 'fails when the command was not called often enough' {
        Mock Get-PesterThing { 'unused' }
        { Should -Invoke Get-PesterThing -Times 1 -Exactly } | Should -Throw 'was called 0 times'
    }
}
