# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/nested-run.Tests.ps1
# Responsibility:   Tests of the result object of Invoke-Pester.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.12, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=7 failed=0 skipped=0

Describe 'Result of Invoke-Pester' {
    BeforeAll {
        $inner = Join-Path $TestDrive 'inner.Tests.ps1'
        Set-Content -LiteralPath $inner -Value @(
            'Describe ''outer'' {'
            '    Context ''middle'' {'
            '        It ''passes'' { 1 | Should -Be 1 }'
            '        It ''fails'' { 1 | Should -Be 2 }'
            '        It ''is skipped'' -Skip { }'
            '    }'
            '    It ''passes too'' { $true | Should -BeTrue }'
            '}'
        )
        $run = Invoke-Pester -Path $inner -Output None -PassThru
    }

    It 'counts the passed tests' {
        $run.PassedCount | Should -Be 2
    }

    It 'counts the failed tests' {
        $run.FailedCount | Should -Be 1
    }

    It 'counts the skipped tests' {
        $run.SkippedCount | Should -Be 1
    }

    It 'counts all tests' {
        $run.TotalCount | Should -Be 4
    }

    It 'reports the result of the run' {
        $run.Result | Should -Be 'Failed'
    }

    It 'names the path of a test' {
        $run.Tests[0].Path | Should -Be 'outer > middle > passes'
    }

    It 'keeps the message of a failure' {
        $run.Failed[0].ErrorMessage | Should -Match 'Expected 2, but got 1'
    }
}
