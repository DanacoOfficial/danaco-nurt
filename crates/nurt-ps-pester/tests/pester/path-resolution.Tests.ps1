# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/path-resolution.Tests.ps1
# Responsibility:   Tests of the search for test files by Invoke-Pester.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.11, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=4 failed=0 skipped=0

Describe 'Search for test files' {
    BeforeAll {
        $root = Join-Path $TestDrive 'tests'
        $nested = Join-Path $root 'nested'
        $null = New-Item -ItemType Directory -Path $nested -Force
        $body = @('Describe ''d'' {', '    It ''i'' { 1 | Should -Be 1 }', '}')
        Set-Content -LiteralPath (Join-Path $root 'a.Tests.ps1') -Value $body
        Set-Content -LiteralPath (Join-Path $nested 'b.Tests.ps1') -Value $body
        Set-Content -LiteralPath (Join-Path $root 'helper.ps1') -Value @('throw ''must not run''')
    }

    It 'finds the test files of a directory and its subdirectories' {
        $run = Invoke-Pester -Path $root -Output None -PassThru
        $run.PassedCount | Should -Be 2
    }

    It 'ignores files that are not test files' {
        $run = Invoke-Pester -Path $root -Output None -PassThru
        $run.FailedCount | Should -Be 0
    }

    It 'runs one file by its path' {
        $run = Invoke-Pester -Path (Join-Path $root 'a.Tests.ps1') -Output None -PassThru
        $run.PassedCount | Should -Be 1
    }

    It 'fails for a path that does not exist' {
        { Invoke-Pester -Path (Join-Path $root 'missing') -Output None } | Should -Throw 'was not found'
    }
}
