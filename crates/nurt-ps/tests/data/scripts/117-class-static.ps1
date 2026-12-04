class Counter {
    static [int]$Total = 0
    static [void] Bump() { [Counter]::Total++ }
}
[Counter]::Bump()
[Counter]::Bump()
[Counter]::Total
