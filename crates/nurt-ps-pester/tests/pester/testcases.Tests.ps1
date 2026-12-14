# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/testcases.Tests.ps1
# Responsibility:   Pester tests of -TestCases: one test run once for each set of named parameters.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=7 failed=0 skipped=0

Describe 'TestCases' {
    It 'adds <a> and <b>' -TestCases @(
        @{ a = 1; b = 2; sum = 3 }
        @{ a = 2; b = 3; sum = 5 }
        @{ a = 10; b = 5; sum = 15 }
    ) {
        ($a + $b) | Should -Be $sum
    }

    It 'binds the keys to parameters' -TestCases @(
        @{ first = 'x'; second = 'y' }
        @{ first = 'p'; second = 'q' }
    ) {
        param($first, $second)
        ($first + $second) | Should -Match '^[a-z]{2}$'
    }

    It 'has the case values after the test' {
        Get-Variable -Name a -Scope Global -ErrorAction SilentlyContinue | Should -BeNullOrEmpty
    }

    It 'expands the names of the cases' {
        $file = Join-Path $TestDrive 'names.Tests.ps1'
        Set-Content -LiteralPath $file -Value @(
            'Describe ''d'' {'
            '    It ''item <v>'' -TestCases @(@{ v = ''one'' }, @{ v = ''two'' }) { }'
            '}'
        )
        $run = Invoke-Pester -Path $file -Output None -PassThru
        (@($run.Tests | ForEach-Object { $_.Name }) -join ',') | Should -Be 'item one,item two'
    }
}
