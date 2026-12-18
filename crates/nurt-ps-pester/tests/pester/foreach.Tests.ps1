# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/foreach.Tests.ps1
# Responsibility:   Tests of -ForEach on Describe, Context and It.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=9 failed=0 skipped=0

Describe 'ForEach on It' {
    It 'checks the value <_>' -ForEach @(1, 2, 3) {
        param($n)
        $n | Should -BeGreaterThan 0
    }

    It 'checks the table <name>' -ForEach @(@{ name = 'a'; value = 1 }, @{ name = 'b'; value = 2 }) {
        $value | Should -BeGreaterThan 0
    }
}

Describe 'ForEach on Describe <name>' -ForEach @(@{ name = 'first'; value = 1 }, @{ name = 'second'; value = 2 }) {
    It 'sees the data' {
        $value | Should -BeGreaterThan 0
    }
}

Describe 'ForEach on Context' {
    Context 'context <label>' -ForEach @(@{ label = 'one' }, @{ label = 'two' }) {
        It 'sees the label' {
            $label | Should -Not -BeNullOrEmpty
        }
    }
}
