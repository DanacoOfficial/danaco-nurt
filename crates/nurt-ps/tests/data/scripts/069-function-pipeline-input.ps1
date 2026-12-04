function Double {
    process { $_ * 2 }
}
(1, 2, 3 | Double) -join ','
function Sum-Input {
    begin { $s = 0 }
    process { $s += $_ }
    end { $s }
}
1..5 | Sum-Input
