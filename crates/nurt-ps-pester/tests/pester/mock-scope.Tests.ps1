# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/mock-scope.Tests.ps1
# Responsibility:   Tests of the scope of mocks.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.11, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=5 failed=0 skipped=0

function global:Get-PesterScoped { 'real' }

Describe 'Mock scope' {
    BeforeAll {
        Mock Get-PesterScoped { 'describe' }
    }

    Context 'inner block' {
        BeforeAll {
            Mock Get-PesterScoped { 'inner' }
        }

        It 'uses the mock of the inner block' {
            Get-PesterScoped | Should -Be 'inner'
        }

        It 'counts the calls of the test only' {
            $null = Get-PesterScoped
            Should -Invoke Get-PesterScoped -Times 1 -Exactly
        }
    }

    It 'uses the mock of the outer block after the inner block' {
        Get-PesterScoped | Should -Be 'describe'
    }

    It 'prefers the mock of the test' {
        Mock Get-PesterScoped { 'test' }
        Get-PesterScoped | Should -Be 'test'
    }
}

Describe 'After the block with the mock' {
    AfterAll {
        Remove-Item -Path 'Function:\Get-PesterScoped' -ErrorAction SilentlyContinue
    }

    It 'finds the original command again' {
        Get-PesterScoped | Should -Be 'real'
    }
}
