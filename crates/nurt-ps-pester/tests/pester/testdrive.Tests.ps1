# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/testdrive.Tests.ps1
# Responsibility:   Pester tests of $TestDrive: the temporary drive that a block gets and that is removed after it.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=6 failed=0 skipped=0

Describe 'TestDrive of the first block' {
    It 'is a directory' {
        $TestDrive | Should -Exist
        (Test-Path -LiteralPath $TestDrive -PathType Container) | Should -BeTrue
    }

    It 'accepts files' {
        $file = Join-Path $TestDrive 'data.txt'
        Set-Content -LiteralPath $file -Value 'content'
        (Get-Content -LiteralPath $file) | Should -Be 'content'
    }

    It 'keeps the files between the tests of the block' {
        (Join-Path $TestDrive 'data.txt') | Should -Exist
    }

    AfterAll {
        $global:PesterFirstDrive = $TestDrive
    }
}

Describe 'TestDrive of the second block' {
    It 'is another directory' {
        $TestDrive | Should -Not -Be $global:PesterFirstDrive
    }

    It 'has no file of the first block' {
        (Join-Path $TestDrive 'data.txt') | Should -Not -Exist
    }

    It 'has removed the first directory' {
        $global:PesterFirstDrive | Should -Not -Exist
    }

    AfterAll {
        Remove-Variable -Name PesterFirstDrive -Scope Global -ErrorAction SilentlyContinue
    }
}
