$root = $scheduler.GetFolder('\')
try {
    $root.DeleteTask($path, 0)
} catch {
    if (-not (Test-Missing $_)) { throw }
}
try { $root.DeleteFolder('runnerpad', 0) } catch { }
