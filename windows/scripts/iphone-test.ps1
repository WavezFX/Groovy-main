# The iPhone app against the real Groovy (docs/IPHONE_WEB.md). Report only (the workflow step has
# continue-on-error): the CI exe with GROOVY_IPHONE_TEST turns the iPhone server on at 127.0.0.1:47830
# and writes a one-time pairing link; the headless client (tests/iphone-client.mjs, the web app's own
# link code) pairs, asks "what time is it" (a fast path, no AI), "show me my laptop screen" (opens the
# Screen tab, no AI), views the screen for -Seconds, turns control on and taps the middle of the
# primary monitor. The laptop's first-time OK is given by the test switch.
#
# Prints: total private working set of Groovy's processes with the server on and idle, while
# streaming and after; CPU while streaming; the client's fps, first-frame time and round trip; and
# whether the tap landed (the cursor at the primary monitor's middle).
#
#   pwsh scripts/iphone-test.ps1 -Exe release\test\groovy.exe

param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [int]$Seconds = 10
)

$ErrorActionPreference = "Stop"
$Exe = (Resolve-Path $Exe).Path
Add-Type -AssemblyName System.Windows.Forms
Add-Type @"
using System.Runtime.InteropServices;
public static class IphoneWin {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
}
"@
[IphoneWin]::SetProcessDPIAware() | Out-Null

$local = Join-Path $env:LOCALAPPDATA "Groovy"
$log = Join-Path $local "groovy.log"
function Stop-Groovy { Get-Process -Name groovy -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep -Seconds 1 }
function Get-Ids([int]$root) {
  $all = Get-CimInstance Win32_Process -ErrorAction SilentlyContinue
  $ids = @($root); $frontier = @($root)
  while ($frontier.Count -gt 0) {
    $next = @($all | Where-Object { $frontier -contains $_.ParentProcessId -and $ids -notcontains $_.ProcessId } | ForEach-Object { [int]$_.ProcessId })
    $ids += $next; $frontier = $next
  }
  return $ids
}
function Get-Mb([int]$root) {
  $ids = Get-Ids $root
  $perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -ErrorAction SilentlyContinue | Where-Object { $ids -contains [int]$_.IDProcess }
  return [math]::Round((($perf | Measure-Object -Property WorkingSetPrivate -Sum).Sum) / 1MB, 1)
}
function Get-CpuSeconds([int]$root) {
  $s = 0.0
  foreach ($id in (Get-Ids $root)) { $p = Get-Process -Id $id -ErrorAction SilentlyContinue; if ($p) { $s += $p.TotalProcessorTime.TotalSeconds } }
  return $s
}

Stop-Groovy
$linkFile = Join-Path $env:TEMP "groovy-iphone-link.txt"
Remove-Item $linkFile -ErrorAction SilentlyContinue
$env:GROOVY_IPHONE_TEST = $linkFile
$proc = Start-Process -FilePath $Exe -PassThru
Remove-Item Env:GROOVY_IPHONE_TEST
try {
  $deadline = (Get-Date).AddSeconds(60)
  while (-not (Test-Path $linkFile) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
  if (-not (Test-Path $linkFile)) { throw "no pairing link after 60 s (is the iPhone server up? see groovy.log)" }
  $link = (Get-Content $linkFile -Raw).Trim()
  Start-Sleep -Seconds 20
  $idle = Get-Mb $proc.Id
  "iPhone server on, idle: $idle MB"

  [IphoneWin]::SetCursorPos(5, 5) | Out-Null
  $out = Join-Path $env:TEMP "groovy-iphone-client.txt"
  $err = Join-Path $env:TEMP "groovy-iphone-client.err.txt"
  $cpu0 = Get-CpuSeconds $proc.Id
  $t0 = Get-Date
  $client = Start-Process -FilePath node -ArgumentList @("--experimental-strip-types", "--no-warnings", "tests/iphone-client.mjs", $link, "--real", "--seconds", "$Seconds") -NoNewWindow -PassThru -RedirectStandardOutput $out -RedirectStandardError $err
  $peak = 0.0
  while (-not $client.HasExited) {
    $mb = Get-Mb $proc.Id
    if ($mb -gt $peak) { $peak = $mb }
    Start-Sleep -Milliseconds 1500
    if (((Get-Date) - $t0).TotalSeconds -gt ($Seconds + 90)) { $client.Kill(); throw "the client hung" }
  }
  $wall = ((Get-Date) - $t0).TotalSeconds
  $cpu = ((Get-CpuSeconds $proc.Id) - $cpu0) / $wall / [Environment]::ProcessorCount * 100
  Get-Content $out
  Get-Content $err -ErrorAction SilentlyContinue
  $p = New-Object IphoneWin+POINT
  [IphoneWin]::GetCursorPos([ref]$p) | Out-Null
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $cx = $b.X + [math]::Floor($b.Width / 2); $cy = $b.Y + [math]::Floor($b.Height / 2)
  $landed = ([math]::Abs($p.X - $cx) -le 2) -and ([math]::Abs($p.Y - $cy) -le 2)
  Start-Sleep -Seconds 10
  $after = Get-Mb $proc.Id
  ""
  "| | value |"
  "|---|---|"
  "| server on, idle | $idle MB |"
  "| while streaming (highest sample) | $peak MB |"
  "| 10 s after the phone left | $after MB |"
  "| CPU while streaming (whole machine) | $([math]::Round($cpu, 1)) % |"
  "| tap at the middle | cursor ($($p.X), $($p.Y)), expected ($cx, $cy): $(if ($landed) { 'landed' } else { 'MISSED' }) |"
  if (Test-Path $log) { Select-String -Path $log -SimpleMatch "iphone" | Select-Object -Last 12 | ForEach-Object { $_.Line } }
  if ($client.ExitCode -ne 0) { throw "the headless client failed ($($client.ExitCode))" }
  if (-not $landed) { throw "the tap didn't land at the middle of the screen" }
} finally {
  Stop-Groovy
  Remove-Item $linkFile -ErrorAction SilentlyContinue
}
