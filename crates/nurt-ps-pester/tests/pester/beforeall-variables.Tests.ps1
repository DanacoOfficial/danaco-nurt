# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/beforeall-variables.Tests.ps1
# Responsibility:   Tests of the values that fixtures hand to the tests of a block.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.12, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=6 failed=0 skipped=0

Describe 'Values of fixtures' {
    BeforeAll {
        $shared = 41
        function Get-PesterShared { 'from the fixture' }
    }

    BeforeEach {
        $perTest = 'fresh'
    }

    It 'sees a variable of BeforeAll' {
        $shared + 1 | Should -Be 42
    }

    It 'sees a function of BeforeAll' {
        Get-PesterShared | Should -Be 'from the fixture'
    }

    It 'sees a variable of BeforeEach' {
        $perTest | Should -Be 'fresh'
    }

    Context 'inner block' {
        BeforeAll {
            $inner = $shared + 1
        }

        It 'sees the variables of both blocks' {
            ($shared + $inner) | Should -Be 83
        }
    }
}

Describe 'Next block' {
    It 'does not see the variable of the earlier block' {
        $shared | Should -BeNullOrEmpty
    }

    It 'does not see the function of the earlier block' {
        Get-Command Get-PesterShared -ErrorAction SilentlyContinue | Should -BeNullOrEmpty
    }
}
