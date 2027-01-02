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
if ($listeners -or @($task.GetInstances(0))) {
    $source = 'using System; using System.Runtime.InteropServices;
        public static class RunnerProcess {
            [DllImport("kernel32.dll")] public static extern bool FreeConsole();
            [DllImport("kernel32.dll")] public static extern bool AttachConsole(int process);
            [DllImport("kernel32.dll")] public static extern bool SetConsoleCtrlHandler(IntPtr handler, bool ignore);
            [DllImport("kernel32.dll")] public static extern bool GenerateConsoleCtrlEvent(int kind, int group);
            [DllImport("ntdll.dll")] static extern int NtQueryInformationProcess(IntPtr process, int kind, [Out] IntPtr[] data, int size, out int length);
            public static int Parent(IntPtr process) {
                IntPtr[] data = new IntPtr[6];
                int length;
                return NtQueryInformationProcess(process, 0, data, data.Length * IntPtr.Size, out length) == 0 ? data[5].ToInt32() : 0;
            }
        }'
    $options = [CodeDom.Compiler.CompilerParameters]::new()
    $options.GenerateInMemory = $true
    $compiled = [Microsoft.CSharp.CSharpCodeProvider]::new().CompileAssemblyFromSource($options, $source)
    $native = $compiled.CompiledAssembly.GetType('RunnerProcess')
    $asked = @(foreach ($listener in $listeners) {
        [void]$native::FreeConsole()
        if ($native::AttachConsole($listener.Id)) {
            [void]$native::SetConsoleCtrlHandler([IntPtr]::Zero, $true)
            [void]$native::GenerateConsoleCtrlEvent(0, 0)
            $listener
        }
    })
    $deadline = [DateTime]::UtcNow.AddSeconds(30)
    foreach ($listener in $asked) {
        $left = ($deadline - [DateTime]::UtcNow).TotalMilliseconds
        [void]$listener.WaitForExit([Math]::Max(0, $left))
    }
}

$tree = @(foreach ($instance in $task.GetInstances(0)) {
    try { [Diagnostics.Process]::GetProcessById($instance.EnginePID) } catch { }
})
$parents = @{}
if ($tree) {
    foreach ($process in [Diagnostics.Process]::GetProcesses()) {
        try { $parents[$process] = $native::Parent($process.Handle) } catch { }
    }
}
for ($i = 0; $i -lt $tree.Count; $i++) {
    foreach ($process in $parents.Keys) {
        if ($parents[$process] -eq $tree[$i].Id -and $process.StartTime -ge $tree[$i].StartTime) { $tree += $process }
    }
}
$task.Stop(0)
$left = $tree + @(Get-App 'Runner.Listener', 'Runner.Worker')
foreach ($process in $left) { try { $process.Kill() } catch { } }
foreach ($process in $left) { try { [void]$process.WaitForExit(10000) } catch { } }
