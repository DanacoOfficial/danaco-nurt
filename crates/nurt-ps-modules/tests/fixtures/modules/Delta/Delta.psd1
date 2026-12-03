# Module with nested modules, required modules and processing files.
@{
    RootModule        = 'Delta.psm1'
    ModuleVersion     = '0.3'
    NestedModules     = @(
        'Nested/Inner.psm1',
        @{ ModuleName = 'Beta'; ModuleVersion = '1.0' }
    )
    RequiredModules   = @(
        'Gamma',
        @{ ModuleName = 'Alpha'; ModuleVersion = '1.0.0'; MaximumVersion = '2.0.0' }
    )
    ScriptsToProcess  = @('init.ps1')
    TypesToProcess    = @('Delta.types.ps1xml')
    FormatsToProcess  = @('Delta.format.ps1xml')
    FunctionsToExport = @('Get-Delta', 'Get-Delta2')
    CmdletsToExport   = @('Get-DeltaCmd')
    VariablesToExport = @('DeltaVar')
    AliasesToExport   = @('gd')
}
