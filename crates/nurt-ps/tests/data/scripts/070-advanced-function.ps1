function Get-Label {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory, ValueFromPipeline)]
        [string]$Text,
        [int]$Width = 6
    )
    process { $Text.PadRight($Width, '.') + '|' }
}
'a', 'bcd' | Get-Label
Get-Label -Text 'x' -Width 3
