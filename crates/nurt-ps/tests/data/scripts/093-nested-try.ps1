try {
    try {
        throw 'inner'
    } catch {
        "inner caught $_"
        throw 'outer'
    }
} catch {
    "outer caught $_"
}
