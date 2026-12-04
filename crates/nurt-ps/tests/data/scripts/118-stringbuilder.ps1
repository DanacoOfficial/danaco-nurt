$sb = [System.Text.StringBuilder]::new()
[void]$sb.Append('a')
[void]$sb.Append('b').Append('c')
[void]$sb.AppendLine('!')
[void]$sb.Insert(0, '>')
$sb.ToString().TrimEnd()
$sb.Length
