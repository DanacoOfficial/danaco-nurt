# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/mock-parameters.Tests.ps1
# Responsibility:   Tests of the parameters of mocked commands and of -ParameterFilter.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=5 failed=0 skipped=0

Describe 'Mock parameters' {
    BeforeAll {
        function global:Get-PesterNamed {
            param($Name)
            "real $Name"
        }
    }

    It 'passes the parameters to the mock as variables' {
        Mock Get-PesterNamed { "mock $Name" }
        Get-PesterNamed -Name 'x' | Should -Be 'mock x'
    }

    It 'binds positional arguments' {
        Mock Get-PesterNamed { "mock $Name" }
        Get-PesterNamed 'y' | Should -Be 'mock y'
    }

    It 'selects a mock by the parameter filter' {
        Mock Get-PesterNamed { 'filtered' } -ParameterFilter { $Name -eq 'a' }
        Get-PesterNamed -Name 'a' | Should -Be 'filtered'
    }

    It 'calls the original command when no filter matches' {
        Mock Get-PesterNamed { 'filtered' } -ParameterFilter { $Name -eq 'a' }
        Get-PesterNamed -Name 'b' | Should -Be 'real b'
    }

    It 'counts only the calls that match the filter' {
        Mock Get-PesterNamed { 'any' }
        $null = Get-PesterNamed -Name 'a'
        $null = Get-PesterNamed -Name 'b'
        $null = Get-PesterNamed -Name 'a'
        Should -Invoke Get-PesterNamed -Times 2 -Exactly -ParameterFilter { $Name -eq 'a' }
    }
}
