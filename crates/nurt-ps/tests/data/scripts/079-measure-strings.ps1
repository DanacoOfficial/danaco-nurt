$m = 'one', 'three', 'five' | Measure-Object -Property Length -Sum
$m.Sum
('a b c' | Measure-Object -Word).Words
