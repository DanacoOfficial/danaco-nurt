('a1b2c3' -split '\d') -join '|'
('a,b;c' -split '[,;]').Count
('a b c d' -split ' ', 2) -join '|'
('x.y.z' -split '.', 0, 'SimpleMatch') -join '|'
