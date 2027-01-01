$task = $scheduler.GetFolder('\').GetTask($path)
$task.Enabled = $true
[void]$task.Run($null)
