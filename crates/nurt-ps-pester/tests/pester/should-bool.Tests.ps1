# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/should-bool.Tests.ps1
# Responsibility:   Tests of the operators Should -BeTrue and Should -BeFalse.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.11, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=5 failed=0 skipped=0

Describe 'Should -BeTrue and -BeFalse' {
    It 'accepts $true' {
        $true | Should -BeTrue
    }

    It 'accepts $false' {
        $false | Should -BeFalse
    }

    It 'accepts the result of a comparison' {
        (1 -eq 1) | Should -BeTrue
    }

    It 'rejects $false for -BeTrue' {
        { $false | Should -BeTrue } | Should -Throw
    }

    It 'passes for $false when -BeTrue is negated' {
        $false | Should -Not -BeTrue
    }
}
