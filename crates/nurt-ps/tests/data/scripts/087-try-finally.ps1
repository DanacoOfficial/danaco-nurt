function Test-Finally {
    try { 'in try'; return 'returned' }
    finally { 'in finally' }
}
Test-Finally
