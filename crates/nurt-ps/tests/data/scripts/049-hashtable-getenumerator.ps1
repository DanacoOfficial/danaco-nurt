$h = @{ b = 2; a = 1; c = 3 }
$h.GetEnumerator() | Sort-Object Name | ForEach-Object { '{0}:{1}' -f $_.Name, $_.Value }
