# Real use (report only): what the owner had open on 31 Dec when the System
# page read 537 MB, 509 MB of it "Island and windows".
#
# Music plays (GROOVY_SMOKE_VIEW=music: the compact island shows the track and
# Groovy dances, the media session's reports every 2 s, a new track and cover
# every 20 s), Settings sits open in front on System, the island stays out.
# Every 30 s for -Seconds: each Groovy process's private working set and
# private bytes, its WebView2 role, and (from Groovy's log, worktest.rs
# start_real_use) which window each WebView2 process serves, the browser
# process per window and each page's JS heap and DOM counters. Then "Free
# memory now" runs and everything is read again.
# It reports; it fails only if Groovy dies or Settings never opens.

param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [int]$Seconds = 360,
  # Before the fix: the same without the settle above the idle target (ceiling.rs).
  [switch]$NoSettle
)

$ErrorActionPreference = "Stop"
$Exe = (Resolve-Path $Exe).Path
$log = Join-Path (Join-Path $env:LOCALAPPDATA "Groovy") "groovy.log"

function Stop-Groovy {
  Get-Process -Name groovy -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 1
}

# Every process under Groovy: pid, role, private working set, private bytes (MB).
function Get-Rows([int]$root) {
  $all = Get-CimInstance Win32_Process -ErrorAction SilentlyContinue
  $tree = @($all | Where-Object { $_.ProcessId -eq $root })
  $frontier = @($root)
  while ($frontier.Count -gt 0) {
    $next = @($all | Where-Object { $frontier -contains $_.ParentProcessId -and $_.ProcessId -ne $root })
    $tree += $next
    $frontier = @($next | ForEach-Object { $_.ProcessId })
  }
  $ids = @($tree | ForEach-Object { [int]$_.ProcessId })
  $perf = @(Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -ErrorAction SilentlyContinue | Where-Object { $ids -contains [int]$_.IDProcess })
  $rows = @()
  foreach ($p in $tree) {
    $pid2 = [int]$p.ProcessId
    $role = if ($pid2 -eq $root) { "groovy.exe" } elseif ($p.CommandLine -match '--type=([a-z-]+)') { $Matches[1] } elseif ($p.Name -match 'msedgewebview2') { "browser" } else { $p.Name }
    if ($p.CommandLine -match '--utility-sub-type=([A-Za-z.]+)') { $role = "${role}:$($Matches[1].Split('.')[-1])" }
    $ws = ($perf | Where-Object { [int]$_.IDProcess -eq $pid2 } | Select-Object -First 1).WorkingSetPrivate
    $rows += [pscustomobject]@{ Pid = $pid2; Role = $role; WsMB = [math]::Round(([double]$ws) / 1MB, 1); PrivateMB = [math]::Round(([double]$p.PrivatePageCount) / 1MB, 1) }
  }
  return $rows
}

function Format-Rows($rows) {
  $total = [math]::Round(($rows | Measure-Object -Property WsMB -Sum).Sum, 1)
  $private = [math]::Round(($rows | Measure-Object -Property PrivateMB -Sum).Sum, 1)
  $list = ($rows | Sort-Object WsMB -Descending | ForEach-Object { "$($_.Role)#$($_.Pid) $($_.WsMB)/$($_.PrivateMB)" }) -join ", "
  return "$total MB ws, $private MB private ($list)"
}

function Wait-Log([string]$text, [int]$seconds) {
  $deadline = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $deadline) {
    if ((Test-Path $log) -and (Select-String -Path $log -SimpleMatch $text -Quiet)) { return $true }
    Start-Sleep -Milliseconds 500
  }
  return $false
}

Stop-Groovy
Remove-Item $log -Force -ErrorAction SilentlyContinue
$samples = [ordered]@{}
$failed = $null
$first = $null
$last = $null
$env:GROOVY_SMOKE_VIEW = "music"
$env:GROOVY_REAL_USE = "$Seconds"
if ($NoSettle) { $env:GROOVY_NO_SETTLE = "1" }
$with = if ($NoSettle) { ", without the settle (before)" } else { "" }
try {
  $proc = Start-Process -FilePath $Exe -PassThru
  Start-Sleep -Seconds 12
  $samples["island alone, music playing"] = Format-Rows (Get-Rows $proc.Id)
  Start-Process -FilePath $Exe -ArgumentList "--settings", "system" | Out-Null
  if (-not (Wait-Log "control centre opened" 30)) {
    $failed = "Settings did not open"
  } else {
    $start = Get-Date
    while (((Get-Date) - $start).TotalSeconds -lt ($Seconds - 5)) {
      Start-Sleep -Seconds 30
      $rows = Get-Rows $proc.Id
      if (-not $first) { $first = $rows }
      $last = $rows
      $samples["Settings on System in front, music, t=$([int]((Get-Date) - $start).TotalSeconds)s"] = Format-Rows $rows
      $proc.Refresh()
      if ($proc.HasExited) { $failed = "Groovy exited during the real-use test (code $($proc.ExitCode))"; break }
    }
    if (-not $failed) {
      [void](Wait-Log "real use: done" 90)
      $samples["after Free memory now"] = Format-Rows (Get-Rows $proc.Id)
    }
    # Growth per role, first sample to last.
    if ($first -and $last) {
      $growth = @()
      foreach ($role in ($last | ForEach-Object { $_.Role } | Sort-Object -Unique)) {
        $a = ($first | Where-Object { $_.Role -eq $role } | Measure-Object -Property WsMB -Sum).Sum
        $b = ($last | Where-Object { $_.Role -eq $role } | Measure-Object -Property WsMB -Sum).Sum
        $growth += "$role $([math]::Round($a, 1)) -> $([math]::Round($b, 1))"
      }
      $samples["growth over the run (ws MB)"] = $growth -join ", "
    }
    $proc.Refresh()
    if ($proc.HasExited -and -not $failed) { $failed = "Groovy exited during the real-use test (code $($proc.ExitCode))" }
  }
} catch {
  $failed = "$_"
} finally {
  Remove-Item Env:GROOVY_SMOKE_VIEW, Env:GROOVY_REAL_USE, Env:GROOVY_NO_SETTLE -ErrorAction SilentlyContinue
  Stop-Groovy
}

Write-Host "`nReal-use test (music, Settings on System in front, $Seconds s$with):"
foreach ($k in $samples.Keys) { Write-Host "  $k = $($samples[$k])" }
$lines = @()
if (Test-Path $log) {
  $lines = @(Select-String -Path $log -Pattern "real use:|webview report|memory:|control centre|island:|settled" | ForEach-Object { $_.Line })
  $lines | ForEach-Object { Write-Host "  $_" }
  if ($failed) { Write-Host "  last lines of the log:"; Get-Content $log -Tail 40 | ForEach-Object { Write-Host "    $_" } }
}
if ($env:GITHUB_STEP_SUMMARY) {
  "### Real use: music, Settings on System in front ($Seconds s$with, report only)" | Out-File -Append $env:GITHUB_STEP_SUMMARY
  foreach ($k in $samples.Keys) { "- ${k}: **$($samples[$k])**" | Out-File -Append $env:GITHUB_STEP_SUMMARY }
  $lines | Where-Object { $_ -match "real use:|processes:|browser process per window|Free memory" } | Select-Object -Last 12 | ForEach-Object { "- ``$_``" | Out-File -Append $env:GITHUB_STEP_SUMMARY }
  if ($failed) { "- ❌ $failed" | Out-File -Append $env:GITHUB_STEP_SUMMARY }
}
if ($failed) { Write-Host "::error::$failed"; exit 1 }
