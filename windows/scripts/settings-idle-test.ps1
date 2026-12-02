# Idle with Settings open (round 4A item 3; docs/GROOVY_SPEC.md section 8:
# under 150 MB idle, Settings open included).
#
# Launches the CI exe, opens Settings on Home, and reads the private working
# set of every Groovy process (WebView2 included):
#   1. with Settings in front, 20 s after it opened;
#   2. with Settings left open behind another window for 30 s (its webview on
#      the Low memory target, the island asleep, memory handed back);
#   3. after Settings closed itself for sitting unused (the test shortens the
#      ten minutes to 45 s with GROOVY_HUB_IDLE_SECS).
#   4. (round 4F item 8) opened again, three pages visited, closed by the user
#      (the window's close message): 10 s later, the total and the renderers
#      against the island's idle just before (done when within 5 MB, one renderer).
#   5. (Settings boards) opened in front on each page with a board, 10 s each:
#      the total per page and the highest, report only.
# It reports; it fails only if Groovy dies or Settings never opens.

#
# -ExtraArgs (round 4F item 4): runs the same with extra WebView2 arguments,
# through WebView2's own environment switch, e.g. "--renderer-process-limit=1"
# (the island and Settings share one renderer); the shipped exe is unchanged.

param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [int]$BudgetMB = 150,
  [string]$ExtraArgs = ""
)

$ErrorActionPreference = "Stop"
$Exe = (Resolve-Path $Exe).Path
$log = Join-Path (Join-Path $env:LOCALAPPDATA "Groovy") "groovy.log"
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

function Stop-Groovy {
  Get-Process -Name groovy -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 1
}

function Get-Total([int]$root) {
  $all = Get-CimInstance Win32_Process -ErrorAction SilentlyContinue
  $tree = @()
  $frontier = @($root)
  while ($frontier.Count -gt 0) {
    $next = @($all | Where-Object { $frontier -contains $_.ParentProcessId -and $_.ProcessId -ne $root })
    $tree += $next
    $frontier = @($next | ForEach-Object { $_.ProcessId })
  }
  $ids = @($root) + @($tree | ForEach-Object { [int]$_.ProcessId })
  $kinds = [ordered]@{}
  $total = 0.0
  $perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -ErrorAction SilentlyContinue | Where-Object { $ids -contains [int]$_.IDProcess }
  foreach ($p in $perf) {
    $line = ($tree | Where-Object { $_.ProcessId -eq [int]$p.IDProcess } | Select-Object -First 1).CommandLine
    $kind = if ([int]$p.IDProcess -eq $root) { "groovy.exe" } elseif ($line -match '--type=([a-z-]+)') { $Matches[1] } else { "browser" }
    $mb = $p.WorkingSetPrivate / 1MB
    $kinds[$kind] = [math]::Round(([double]($kinds[$kind] ?? 0)) + $mb, 1)
    $total += $mb
  }
  $renderers = @($tree | Where-Object { $_.CommandLine -match '--type=renderer' }).Count
  return @{ Total = [math]::Round($total, 1); Renderers = $renderers; Parts = (($kinds.GetEnumerator() | ForEach-Object { "$($_.Key) $($_.Value)" }) -join ", ") }
}

function Wait-Log([string]$text, [int]$seconds) {
  $deadline = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $deadline) {
    if ((Test-Path $log) -and (Select-String -Path $log -SimpleMatch $text -Quiet)) { return $true }
    Start-Sleep -Milliseconds 500
  }
  return $false
}

$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
[System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point ($screen.Width - 40), ($screen.Height - 80)

Stop-Groovy
Remove-Item $log -Force -ErrorAction SilentlyContinue
$metrics = [ordered]@{}
$failed = $null
$other = $null
if ($ExtraArgs) {
  $base = (Get-Content (Join-Path $PSScriptRoot "..\src-tauri\tauri.conf.json") -Raw | ConvertFrom-Json).app.windows[0].additionalBrowserArgs
  $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "$base $ExtraArgs"
}
$env:GROOVY_SLEEP_TEST = "1"
$env:GROOVY_HUB_IDLE_SECS = "45"
try {
  $proc = Start-Process -FilePath $Exe -PassThru
  Start-Sleep -Seconds 12
  $alone = Get-Total $proc.Id
  $metrics["island alone (MB)"] = "$($alone.Total) ($($alone.Parts))"

  Start-Process -FilePath $Exe -ArgumentList "--settings", "home" | Out-Null
  if (-not (Wait-Log "control centre opened" 30)) {
    $failed = "Settings did not open"
  } else {
    Start-Sleep -Seconds 20
    $front = Get-Total $proc.Id
    $metrics["Settings open, in front, 20 s (MB, limit $BudgetMB)"] = "$($front.Total), $($front.Renderers) renderers ($($front.Parts))"

    # Another window takes the focus: Settings sits open behind it.
    $other = Start-Process -FilePath "notepad.exe" -PassThru
    Start-Sleep -Seconds 30
    $behind = Get-Total $proc.Id
    $metrics["Settings open, left behind another window, 30 s (MB, limit $BudgetMB)"] = "$($behind.Total), $($behind.Renderers) renderers ($($behind.Parts))"
    $metrics["under $BudgetMB MB with Settings open and unused"] = $behind.Total -lt $BudgetMB

    $closed = Wait-Log "control centre closed after sitting unused" 60
    $metrics["Settings closes itself after sitting unused"] = $closed
    if ($closed) {
      Start-Sleep -Seconds 10
      $after = Get-Total $proc.Id
      $metrics["after it closed (MB)"] = "$($after.Total), $($after.Renderers) renderers ($($after.Parts))"
    }

    # Round 4F item 8: opened, used, closed by the user; nothing of it may stay.
    if ($other) { Stop-Process -Id $other.Id -Force -ErrorAction SilentlyContinue; $other = $null }
    Start-Sleep -Seconds 5
    $before = Get-Total $proc.Id
    $metrics["4F item 8: idle before Settings (MB)"] = "$($before.Total), $($before.Renderers) renderers ($($before.Parts))"
    foreach ($page in "home", "memory", "wardrobe", "dictation") {
      Start-Process -FilePath $Exe -ArgumentList "--settings", $page | Out-Null
      Start-Sleep -Seconds 4
    }
    Add-Type -Namespace Groovy -Name Win -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr FindWindowW(string cls, string title);
[DllImport("user32.dll")] public static extern bool PostMessageW(System.IntPtr h, uint msg, System.IntPtr w, System.IntPtr l);
'@ -ErrorAction SilentlyContinue
    $hwnd = [Groovy.Win]::FindWindowW($null, "Settings — Groovy")
    if ($hwnd -eq [IntPtr]::Zero) {
      $metrics["4F item 8: Settings closed by the user"] = "window not found"
    } else {
      [void][Groovy.Win]::PostMessageW($hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
      Start-Sleep -Seconds 10
      $after2 = Get-Total $proc.Id
      $diff = [math]::Round($after2.Total - $before.Total, 1)
      $metrics["4F item 8: 10 s after the user closed Settings (MB)"] = "$($after2.Total), $($after2.Renderers) renderers ($($after2.Parts)); $diff MB against before"
      $metrics["4F item 8: back within 5 MB, one renderer"] = ($diff -le 5) -and ($after2.Renderers -le 1)
      # The island may have been asleep before (this test lets it sleep): 30 s gives it time to sleep again.
      Start-Sleep -Seconds 20
      $after3 = Get-Total $proc.Id
      $metrics["4F item 8: 30 s after the user closed Settings (MB)"] = "$($after3.Total), $($after3.Renderers) renderers ($($after3.Parts)); $([math]::Round($after3.Total - $before.Total, 1)) MB against before"
    }

    # Settings boards (report only): Settings opened in front on each page
    # that has a board, 10 s each; the highest is the number to compare.
    $highest = 0.0
    foreach ($page in "dictation", "wardrobe", "brains", "speaking", "island", "skills", "accounts") {
      Start-Process -FilePath $Exe -ArgumentList "--settings", $page | Out-Null
      Start-Sleep -Seconds 10
      $on = Get-Total $proc.Id
      $metrics["boards: Settings open on $page, in front, 10 s (MB)"] = "$($on.Total), $($on.Renderers) renderers ($($on.Parts))"
      if ($on.Total -gt $highest) { $highest = $on.Total }
    }
    $metrics["boards: highest with Settings open on a board page (MB, limit $BudgetMB)"] = [math]::Round($highest, 1)
    $hwnd = [Groovy.Win]::FindWindowW($null, "Settings — Groovy")
    if ($hwnd -ne [IntPtr]::Zero) { [void][Groovy.Win]::PostMessageW($hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero); Start-Sleep -Seconds 3 }
    $proc.Refresh()
    if ($proc.HasExited) { throw "Groovy exited during the Settings idle test (code $($proc.ExitCode))" }
  }
} finally {
  Remove-Item Env:GROOVY_SLEEP_TEST, Env:GROOVY_HUB_IDLE_SECS, Env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction SilentlyContinue
  if ($other) { Stop-Process -Id $other.Id -Force -ErrorAction SilentlyContinue }
  Get-Process -Name notepad -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Stop-Groovy
}

$with = if ($ExtraArgs) { " with $ExtraArgs" } else { "" }
Write-Host "`nSettings idle test${with}:"
foreach ($k in $metrics.Keys) { Write-Host "  $k = $($metrics[$k])" }
if (Test-Path $log) {
  Select-String -Path $log -Pattern "island:|control centre|settings closed|desktop Groovy closed" | ForEach-Object { Write-Host "  $($_.Line)" }
}
if ($env:GITHUB_STEP_SUMMARY) {
  "### Idle with Settings open (round 4A item 3)$with" | Out-File -Append $env:GITHUB_STEP_SUMMARY
  foreach ($k in $metrics.Keys) { "- ${k}: **$($metrics[$k])**" | Out-File -Append $env:GITHUB_STEP_SUMMARY }
  if ($failed) { "- ❌ $failed" | Out-File -Append $env:GITHUB_STEP_SUMMARY }
}
if ($failed) { Write-Host "::error::$failed"; exit 1 }
