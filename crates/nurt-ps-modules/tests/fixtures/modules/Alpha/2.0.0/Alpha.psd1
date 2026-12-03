@{
    RootModule            = 'Alpha.psm1'
    ModuleVersion         = '2.0.0'
    GUID                  = '11111111-1111-1111-1111-111111111111'
    Author                = 'Fixture Author'
    CompanyName           = 'Fixture Company'
    Copyright             = '(c) Fixture Company'
    Description           = 'Alpha module'
    PowerShellVersion     = '5.1'
    CompatiblePSEditions  = @('Desktop', 'Core')
    FunctionsToExport     = @('Get-Alpha', 'Set-Alpha')
    CmdletsToExport       = @()
    AliasesToExport       = @('ga')
    PrivateData           = @{
        PSData = @{
            Tags       = @('alpha', 'fixture')
            ProjectUri = 'https://example.org/alpha'
        }
    }
}
