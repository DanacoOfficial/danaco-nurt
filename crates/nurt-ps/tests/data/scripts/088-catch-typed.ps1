try {
    [int]'abc'
} catch [System.Management.Automation.RuntimeException] {
    'runtime exception'
} catch {
    'other'
}
try {
    1 / 0
} catch [System.DivideByZeroException] {
    'divide by zero'
} catch {
    "other: $($_.Exception.GetType().Name)"
}
