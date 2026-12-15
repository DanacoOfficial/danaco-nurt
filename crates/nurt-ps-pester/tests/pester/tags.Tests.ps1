# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/tags.Tests.ps1
# Responsibility:   Tests of -Tag and -ExcludeTag of Invoke-Pester.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.11, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=4 failed=0 skipped=0

Describe 'Tags' {
    BeforeAll {
        $sample = Join-Path $TestDrive 'sample.Tests.ps1'
        Set-Content -LiteralPath $sample -Value @(
            'Describe ''d'' -Tag ''block'' {'
            '    It ''one'' -Tag ''a'' { }'
            '    It ''two'' -Tag ''b'' { }'
            '}'
            'Describe ''e'' {'
            '    It ''three'' { }'
            '}'
        )
    }

    It 'runs every test without a filter' {
        $run = Invoke-Pester -Path $sample -Output None -PassThru
        $run.PassedCount | Should -Be 3
    }

    It 'runs the tests with a tag' {
        $run = Invoke-Pester -Path $sample -Output None -PassThru -Tag 'a'
        $run.PassedCount | Should -Be 1
        $run.NotRunCount | Should -Be 2
    }

    It 'inherits the tag of the block' {
        $run = Invoke-Pester -Path $sample -Output None -PassThru -Tag 'block'
        $run.PassedCount | Should -Be 2
    }

    It 'leaves out the tests with an excluded tag' {
        $run = Invoke-Pester -Path $sample -Output None -PassThru -ExcludeTag 'b'
        $run.PassedCount | Should -Be 2
        $run.NotRunCount | Should -Be 1
    }
}
