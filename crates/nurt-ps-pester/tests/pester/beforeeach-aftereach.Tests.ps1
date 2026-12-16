# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/beforeeach-aftereach.Tests.ps1
# Responsibility:   Tests of the order of BeforeAll, BeforeEach, AfterEach and AfterAll.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.11, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=5 failed=0 skipped=0

Describe 'Fixtures' {
    BeforeAll {
        $global:PesterLog = @('all')
    }

    BeforeEach {
        $global:PesterLog += 'before'
    }

    AfterEach {
        $global:PesterLog += 'after'
    }

    AfterAll {
        $global:PesterLog += 'end'
        $global:PesterFinalLog = $global:PesterLog -join ','
    }

    It 'runs BeforeAll first and BeforeEach before the test' {
        ($global:PesterLog -join ',') | Should -Be 'all,before'
    }

    It 'runs AfterEach after each test' {
        ($global:PesterLog -join ',') | Should -Be 'all,before,after,before'
    }

    Context 'inner block' {
        BeforeEach {
            $global:PesterLog += 'inner'
        }

        It 'runs the BeforeEach of the outer block first' {
            ($global:PesterLog | Select-Object -Last 2) -join ',' | Should -Be 'before,inner'
        }
    }
}

Describe 'After the block' {
    It 'has run AfterAll' {
        $global:PesterFinalLog | Should -Match ',end$'
    }

    It 'has run AfterEach after the last test' {
        $global:PesterFinalLog | Should -Match 'after,end$'
    }

    AfterAll {
        Remove-Variable -Name PesterLog, PesterFinalLog -Scope Global -ErrorAction SilentlyContinue
    }
}
