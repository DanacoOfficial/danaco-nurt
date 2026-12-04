function Show-Flag([switch]$Loud) {
    if ($Loud) { 'LOUD' } else { 'quiet' }
}
Show-Flag
Show-Flag -Loud
Show-Flag -Loud:$false
