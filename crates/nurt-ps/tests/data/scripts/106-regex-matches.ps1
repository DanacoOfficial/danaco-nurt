$text = 'a1 b22 c333'
$found = [regex]::Matches($text, '\d+')
$found.Count
($found | ForEach-Object Value) -join ','
[regex]::IsMatch('abc', '^a')
[regex]::Replace('a-b-c', '-', '')
