# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/module/Pester.psd1
# Responsibility:   Manifest of the Pester 5 subset built into the PowerShell interpreter.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.13, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

@{
    RootModule           = 'Pester.psm1'
    ModuleVersion        = '5.5.0'
    GUID                 = '7c1d6a52-3b0e-4f4a-9a8e-2d5b9e6f1c37'
    Author               = 'Danaco Official'
    CompanyName          = 'Danaco Holding Group Sp. z o.o.'
    Copyright            = '(c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.'
    Description          = 'Subset of the Pester 5 test framework built into the PowerShell interpreter of Danaco Nurt.'
    PowerShellVersion    = '7.0'
    CompatiblePSEditions = @('Core')
    FunctionsToExport    = @(
        'Describe'
        'Context'
        'It'
        'BeforeAll'
        'AfterAll'
        'BeforeEach'
        'AfterEach'
        'BeforeDiscovery'
        'Should'
        'Mock'
        'InModuleScope'
        'Set-ItResult'
        'Invoke-Pester'
        'Invoke-PesterMockDispatch'
    )
    CmdletsToExport      = @()
    VariablesToExport    = @()
    AliasesToExport      = @()
    PrivateData          = @{
        PSData = @{
            Tags = @('Testing', 'Pester')
        }
    }
}
