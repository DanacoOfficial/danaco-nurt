# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/output.Tests.ps1
# Responsibility:   Tests of the -Output and -PassThru parameters of Invoke-Pester.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=5 failed=0 skipped=0

Describe 'Output of Invoke-Pester' {
    BeforeAll {
        $sample = Join-Path $TestDrive 'sample.Tests.ps1'
        Set-Content -LiteralPath $sample -Value @(
            'Describe ''d'' {'
            '    It ''one'' { 1 | Should -Be 1 }'
            '}'
        )
    }

    It 'writes nothing with -Output None' {
        $text = Invoke-Pester -Path $sample -Output None 6>&1 | Out-String
        $text | Should -BeNullOrEmpty
    }

    It 'returns nothing without -PassThru' {
        $result = Invoke-Pester -Path $sample -Output None
        $result | Should -BeNullOrEmpty
    }

    It 'returns the result object with -PassThru' {
        $result = Invoke-Pester -Path $sample -Output None -PassThru
        $result.PassedCount | Should -Be 1
    }

    It 'writes the summary with -Output Normal' {
        $text = Invoke-Pester -Path $sample -Output Normal 6>&1 | Out-String
        $text | Should -Match 'Tests Passed: 1, Failed: 0, Skipped: 0'
    }

    It 'rejects an unknown output level' {
        { Invoke-Pester -Path $sample -Output 'Loud' } | Should -Throw
    }
}
