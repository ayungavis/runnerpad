$task = $scheduler.GetFolder('\').GetTask($path)
$task.Enabled = $false

function Get-App([string[]]$names) {
    $bin = $env:RUNNERPAD_FOLDER + '\bin'
    foreach ($name in $names) {
        foreach ($process in [Diagnostics.Process]::GetProcessesByName($name)) {
            if ($process.Path -and $process.Path.StartsWith($bin, 'OrdinalIgnoreCase')) { $process }
        }
    }
}

$listeners = @(Get-App 'Runner.Listener')
if ($listeners) {
    $source = 'using System; using System.Runtime.InteropServices;
        public static class RunnerConsole {
            [DllImport("kernel32.dll")] public static extern bool FreeConsole();
            [DllImport("kernel32.dll")] public static extern bool AttachConsole(int process);
            [DllImport("kernel32.dll")] public static extern bool SetConsoleCtrlHandler(IntPtr handler, bool ignore);
            [DllImport("kernel32.dll")] public static extern bool GenerateConsoleCtrlEvent(int kind, int group);
        }'
    $options = [CodeDom.Compiler.CompilerParameters]::new()
    $options.GenerateInMemory = $true
    $compiled = [Microsoft.CSharp.CSharpCodeProvider]::new().CompileAssemblyFromSource($options, $source)
    $console = $compiled.CompiledAssembly.GetType('RunnerConsole')
    foreach ($listener in $listeners) {
        [void]$console::FreeConsole()
        if ($console::AttachConsole($listener.Id)) {
            [void]$console::SetConsoleCtrlHandler([IntPtr]::Zero, $true)
            [void]$console::GenerateConsoleCtrlEvent(0, 0)
        }
    }
    $deadline = [DateTime]::UtcNow.AddSeconds(30)
    foreach ($listener in $listeners) {
        $left = ($deadline - [DateTime]::UtcNow).TotalMilliseconds
        [void]$listener.WaitForExit([Math]::Max(0, $left))
    }
}

$launchers = @(foreach ($instance in $task.GetInstances(0)) { $instance.EnginePID })
$running = @(([wmisearcher]'SELECT ProcessId, ParentProcessId FROM Win32_Process').Get())
for ($i = 0; $i -lt $launchers.Count; $i++) {
    foreach ($process in $running) {
        if ($process.ParentProcessId -eq $launchers[$i]) { $launchers += $process.ProcessId }
    }
}
$task.Stop(0)
$left = @(foreach ($id in $launchers) { try { [Diagnostics.Process]::GetProcessById($id) } catch { } })
$left += @(Get-App 'Runner.Listener', 'Runner.Worker')
foreach ($process in $left) { try { $process.Kill() } catch { } }
foreach ($process in $left) { try { [void]$process.WaitForExit(10000) } catch { } }
