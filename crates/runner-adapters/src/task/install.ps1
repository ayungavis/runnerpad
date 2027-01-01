$user = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$definition = $env:RUNNERPAD_XML.Replace('RUNNERPAD_USER', $user)
$createOrUpdate = 6
$interactiveToken = 3
[void]$scheduler.GetFolder('\').RegisterTask($path, $definition, $createOrUpdate, $null, $null, $interactiveToken)
