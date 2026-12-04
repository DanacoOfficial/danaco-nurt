function Show-Args($First, $Second) { "$First/$Second" }
$h = @{ First = 'a'; Second = 'b' }
Show-Args @h
$arr = 'x', 'y'
Show-Args @arr
