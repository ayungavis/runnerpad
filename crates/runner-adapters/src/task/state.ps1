try {
    $scheduler.GetFolder('\').GetTask($path).State
} catch {
    if (-not (Test-Missing $_)) { throw }
    0
}
