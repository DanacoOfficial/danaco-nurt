function Get-Alpha { 'alpha 2.0.0' }
function Set-Alpha { param($Value) $script:Value = $Value }
Set-Alias -Name ga -Value Get-Alpha
