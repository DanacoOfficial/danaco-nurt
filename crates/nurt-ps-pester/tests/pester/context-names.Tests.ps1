# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/context-names.Tests.ps1
# Responsibility:   Tests of nested Describe and Context blocks.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.12, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=6 failed=0 skipped=0

Describe 'Outer' {
    It 'runs a test directly in the block' {
        1 | Should -Be 1
    }

    Context 'First context' {
        It 'runs a test in the context' {
            2 | Should -Be 2
        }

        Context 'Nested context' {
            It 'runs a test in the nested context' {
                3 | Should -Be 3
            }
        }
    }

    Context 'Second context' {
        It 'runs a test in the second context' {
            4 | Should -Be 4
        }
    }

    It 'runs a test after the contexts' {
        5 | Should -Be 5
    }

    Describe 'Describe inside Describe' {
        It 'runs a test in the inner Describe' {
            6 | Should -Be 6
        }
    }
}
