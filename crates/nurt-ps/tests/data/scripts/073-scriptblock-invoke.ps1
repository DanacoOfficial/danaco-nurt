$sb = { param($a, $b) "$a and $b" }
& $sb 'x' 'y'
$sb.Invoke('p', 'q')
$sq = { $args[0] * $args[0] }
& $sq 6
