enum Color { Red; Green = 5; Blue }
[Color]::Green
[int][Color]::Blue
[Color]'Red'
[enum]::GetNames([Color]) -join ','
