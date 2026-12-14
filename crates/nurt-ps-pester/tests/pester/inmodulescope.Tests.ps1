# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/inmodulescope.Tests.ps1
# Responsibility:   Pester tests of InModuleScope: running a script block in the scope of a module.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=4 failed=0 skipped=0

Describe 'InModuleScope' {
    BeforeAll {
        $modulePath = Join-Path $TestDrive 'PesterScopeSample.psm1'
        Set-Content -LiteralPath $modulePath -Value @(
            'function Get-Hidden { ''hidden value'' }'
            'function Get-Shown { Get-Hidden }'
            'Export-ModuleMember -Function Get-Shown'
        )
        Import-Module $modulePath -Force -Global
    }

    AfterAll {
        Remove-Module PesterScopeSample -ErrorAction SilentlyContinue
    }

    It 'calls an exported function' {
        Get-Shown | Should -Be 'hidden value'
    }

    It 'hides a private function outside the module' {
        Get-Command Get-Hidden -ErrorAction SilentlyContinue | Should -BeNullOrEmpty
    }

    It 'reaches a private function inside the module scope' {
        InModuleScope PesterScopeSample { Get-Hidden } | Should -Be 'hidden value'
    }

    It 'fails for a module that is not loaded' {
        { InModuleScope PesterNoSuchModule { 1 } } | Should -Throw "No module named 'PesterNoSuchModule' is currently loaded."
    }
}
