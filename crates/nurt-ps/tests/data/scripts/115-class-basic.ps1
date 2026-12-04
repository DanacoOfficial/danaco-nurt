class Point {
    [int]$X
    [int]$Y
    Point([int]$x, [int]$y) { $this.X = $x; $this.Y = $y }
    [int] Sum() { return $this.X + $this.Y }
    [string] ToString() { return "($($this.X), $($this.Y))" }
}
$p = [Point]::new(2, 3)
$p.Sum()
"$p"
$p.X = 10
$p.Sum()
