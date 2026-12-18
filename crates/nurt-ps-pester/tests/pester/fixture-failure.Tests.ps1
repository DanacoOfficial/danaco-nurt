# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/tests/pester/fixture-failure.Tests.ps1
# Responsibility:   Failures of blocks and fixtures are reported and do not stop the run.
# Dependencies:     Pester
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl
# expect: passed=2 failed=3 skipped=0

Describe 'Block that throws' {
    throw 'the block fails'
}

Describe 'Block after the failed block' {
    It 'still runs' {
        1 | Should -Be 1
    }
}

Describe 'Fixture that throws' {
    AfterAll {
        throw 'AfterAll fails'
    }

    It 'passes although AfterAll fails later' {
        1 | Should -Be 1
    }
}

Describe 'BeforeEach that throws' {
    BeforeEach {
        throw 'BeforeEach fails'
    }

    It 'fails because of the fixture' {
        1 | Should -Be 1
    }
}
