# Groovy Studio Edition (Beta), CI (report only: the workflow step has continue-on-error).
# The Studio build (cargo feature `studio`) started as a user starts it, then:
#   studio-idle      its idle total at 30 s (all of Groovy's processes, private working set, as
#                    docs/GROOVY_SPEC.md section 8 counts) and CPU over 15 s
#   studio-creator.png   Settings -> Studio Beta -> Creator (`groovy --settings creator`)
#   studio-plan.png      `groovy --plan "..."`: the plan card under the pill and the Creator page's plan
#   studio-skills.png    the Skills library (`groovy --settings skillslib`)
#   studio-*-ar.png      the same in Arabic, mirrored
# Prints one table and the "creator:" log lines (how long each plan took). The user's
# settings.json is put back.
#
#   pwsh scripts/studio-test.ps1 -Exe release\studio\groovy.exe -OutDir studio-shots

param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [string]$OutDir = "studio-shots"
)

$ErrorActionPreference = "Stop"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $OutDir | Out-Null
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System.Runtime.InteropServices;
public static class StudioWin {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "FindWindowW")] public static extern System.IntPtr FindClass(string cls, System.IntPtr title);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(System.IntPtr h, out RECT r);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
}
"@
[StudioWin]::SetProcessDPIAware() | Out-Null

$local = Join-Path $env:LOCALAPPDATA "Groovy"
$roaming = Join-Path $env:APPDATA "Groovy"
$log = Join-Path $local "groovy.log"
$settings = Join-Path $roaming "settings.json"
$backup = "$settings.studio-test"
if (Test-Path $settings) { Copy-Item $settings $backup -Force }

function Stop-Groovy { Get-Process -Name groovy -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep -Seconds 1 }
function Count-Log([string]$text) { if (-not (Test-Path $log)) { return 0 }; return @(Select-String -Path $log -SimpleMatch $text -ErrorAction SilentlyContinue).Count }
function Wait-Log([string]$text, [int]$count, [int]$seconds) {
  $deadline = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $deadline) { if ((Count-Log $text) -ge $count) { return $true }; Start-Sleep -Milliseconds 500 }
  return $false
}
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
  return [math]::Round((($perf | Measure-Object -Property WorkingSetPrivate -Sum).Sum) / 1MB, 1), $ids.Count
}
function Get-CpuSeconds([int]$root) {
  $s = 0.0
  foreach ($id in (Get-Ids $root)) { $p = Get-Process -Id $id -ErrorAction SilentlyContinue; if ($p) { $s += $p.TotalProcessorTime.TotalSeconds } }
  return $s
}
function Rect-Of([string]$cls) {
  $h = [StudioWin]::FindClass($cls, [System.IntPtr]::Zero)
  $r = New-Object StudioWin+RECT
  if ($h -ne [System.IntPtr]::Zero) { [StudioWin]::GetWindowRect($h, [ref]$r) | Out-Null; return $r }
  return $null
}
function Shot([string]$name, $rects) {
  $rs = @($rects | Where-Object { $null -ne $_ })
  if ($rs.Count -eq 0) { Write-Host "  ${name}: no window to shoot"; return }
  $x = [math]::Max(0, ($rs | ForEach-Object { $_.Left } | Measure-Object -Minimum).Minimum - 20)
  $y = [math]::Max(0, ($rs | ForEach-Object { $_.Top } | Measure-Object -Minimum).Minimum - 20)
  $r = ($rs | ForEach-Object { $_.Right } | Measure-Object -Maximum).Maximum + 20
  $b = ($rs | ForEach-Object { $_.Bottom } | Measure-Object -Maximum).Maximum + 20
  $bmp = New-Object System.Drawing.Bitmap ([int]($r - $x)), ([int]($b - $y))
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($x, $y, 0, 0, $bmp.Size)
  $g.Dispose()
  $bmp.Save((Join-Path $OutDir $name))
  $bmp.Dispose()
  Write-Host "  ${name}: $($r - $x) x $($b - $y)"
}

$rows = @()
$request = "make me a 20-second motion intro for my channel"
try {
  foreach ($lang in @("", "ar")) {
    $s = if (Test-Path $backup) { Get-Content $backup -Raw | ConvertFrom-Json -AsHashtable } else { @{} }
    if ($lang -eq "") { $s.Remove("language") } else { $s["language"] = $lang }
    New-Item -ItemType Directory -Force $roaming | Out-Null
    $s | ConvertTo-Json -Depth 40 | Set-Content -Path $settings -Encoding utf8
    Remove-Item $log -Force -ErrorAction SilentlyContinue
    $suffix = $(if ($lang -eq "ar") { "-ar" } else { "" })
    $proc = Start-Process -FilePath $Exe -PassThru
    if ($lang -eq "") {
      Start-Sleep -Seconds 30
      $mb, $n = Get-Mb $proc.Id
      $c0 = Get-CpuSeconds $proc.Id; Start-Sleep -Seconds 15; $cpu = [math]::Round(((Get-CpuSeconds $proc.Id) - $c0) / 15 / [Environment]::ProcessorCount * 100, 3)
      $native = (Count-Log "native island: on") -gt 0
      $rows += "| Studio idle at 30 s (native island: $native), CPU $cpu % | $mb | $n |"
    } else {
      Start-Sleep -Seconds 15
    }
    & $Exe --settings creator
    $seen = Wait-Log "native settings: opened on creator" 1 30
    Start-Sleep -Seconds 2
    $mb, $n = Get-Mb $proc.Id
    $rows += "| Creator page open$suffix ($seen) | $mb | $n |"
    Shot "studio-creator$suffix.png" @((Rect-Of "GroovyNativeSettings"))

    & $Exe --plan $request
    $card = Wait-Log "creator: plan card shown" 1 40
    Start-Sleep -Milliseconds 1500
    $mb, $n = Get-Mb $proc.Id
    $rows += "| plan card shown$suffix ($card) | $mb | $n |"
    Shot "studio-plan$suffix.png" @((Rect-Of "GroovyNativeSettings"), (Rect-Of "GroovyNativeSheet"), (Rect-Of "GroovyNativeIsland"))

    & $Exe --settings skillslib
    $lib = Wait-Log "native settings: opened on skillslib" 1 30
    Start-Sleep -Seconds 4
    $mb, $n = Get-Mb $proc.Id
    $rows += "| Skills library open$suffix ($lib) | $mb | $n |"
    Shot "studio-skills$suffix.png" @((Rect-Of "GroovyNativeSettings"))

    if ($lang -eq "") {
      # Back to rest: how much the Studio pages leave behind once the window is gone.
      Start-Sleep -Seconds 20
      $mb, $n = Get-Mb $proc.Id
      $rows += "| 20 s later, Skills library still open | $mb | $n |"
    }
    if (Test-Path $log) { Select-String -Path $log -Pattern "creator:|native settings: opened|native sheet" | Select-Object -First 20 | ForEach-Object { "log: " + $_.Line } | Write-Host }
    Stop-Groovy
  }
} finally {
  Stop-Groovy
  if (Test-Path $backup) { Move-Item $backup $settings -Force } else { Remove-Item $settings -ErrorAction SilentlyContinue }
}
"| Studio Edition (Beta) | MB (all processes) | processes |"
"|---|---|---|"
$rows
