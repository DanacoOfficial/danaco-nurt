# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/should-haveparameter.Tests.ps1
# Responsibility:   Tests of the operator Should -HaveParameter.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.12, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=6 failed=0 skipped=0

Describe 'Should -HaveParameter' {
    BeforeAll {
        function global:Test-PesterParameter {
            param(
                [Parameter(Mandatory = $true)] [string] $Name,
                [int] $Count = 3
            )
        }
    }

    It 'finds a parameter' {
        'Test-PesterParameter' | Should -HaveParameter 'Name'
    }

    It 'checks the type' {
        'Test-PesterParameter' | Should -HaveParameter 'Count' -Type [int]
    }

    It 'checks that a parameter is mandatory' {
        'Test-PesterParameter' | Should -HaveParameter 'Name' -Mandatory
    }

    It 'checks the default value' {
        'Test-PesterParameter' | Should -HaveParameter 'Count' -DefaultValue 3
    }

    It 'does not find another parameter' {
        'Test-PesterParameter' | Should -Not -HaveParameter 'Missing'
    }

    It 'fails for a missing parameter' {
        { 'Test-PesterParameter' | Should -HaveParameter 'Missing' } | Should -Throw 'does not have that parameter'
    }
}
