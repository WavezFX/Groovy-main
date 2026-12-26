# Lighter WebView2 flags, each measured (FIXES_ROUND4F item 6).
#
# For each candidate flag, launches the CI exe in the frame test
# (GROOVY_SMOKE_VIEW=frames) with GROOVY_BROWSER_ARGS (read only by the `ci`
# build, lib.rs browser_args) set to Groovy's arguments (read from
# tauri.conf.json, so the same as BROWSER_ARGS) plus the candidate; nothing in
# the shipped exe changes. (WebView2's own WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS
# never reached the browser: every flag "applied False" in run 46708186893.) Prints, per candidate: the idle total 10 s after the
# tour, the split by WebView2 process type, the renderer count, the frame p95
# and longest frame, whether the browser process really got the flag, and the
# total with Settings open on Brains in front (as in the peak test's cloud
# call), and the WebView2 runtime it ran on.
#
# The measuring function is Measure-Tree: a function named Measure is shadowed
# by PowerShell's built-in alias for Measure-Object, which left every column
# of the table empty and every flag "not applied" (runs 46135186159 and
# 46685543163).
# Reports only: a flag is kept by a person reading this table (>= 3 MB saved,
# glass still blurs, calls still work, P10 holds), in both BROWSER_ARGS and
# tauri.conf.json.
#
#   pwsh scripts/flag-matrix.ps1 -Exe release\test\groovy.exe
#
# CI passes -Runs 1 (one run per flag; two took 10 of the build's 90 minutes).

param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [int]$Runs = 2
)

$ErrorActionPreference = "Stop"
$Exe = (Resolve-Path $Exe).Path
$conf = Get-Content (Join-Path $PSScriptRoot "..\src-tauri\tauri.conf.json") -Raw | ConvertFrom-Json
$base = $conf.app.windows[0].additionalBrowserArgs
$report = Join-Path (Join-Path $env:LOCALAPPDATA "Groovy") "frame-test.json"

# The base's --disable-features list is merged with a candidate's, since a
# second --disable-features would replace the first.
function With([string]$flag) {
  $out = $base
  foreach ($t in ($flag -split ' ' | Where-Object { $_ })) {
    if ($t -match '^--disable-features=(.+)$') {
      $out = $out -replace '--disable-features=([^ ]+)', "--disable-features=`$1,$($Matches[1])"
    } else {
      $out = "$out $t"
    }
  }
  return $out
}

$candidates = [ordered]@{
  "baseline"                      = ""
  "V8 lite mode"                  = "--js-flags=--lite-mode"
  "process-per-site"              = "--process-per-site"
  "GPU memory caps"               = "--force-gpu-mem-available-mb=64 --force-gpu-mem-discardable-limit-mb=16"
  "enable-low-end-device-mode"    = "--enable-low-end-device-mode"
  "renderer code cache off"       = "--disable-features=V8CodeCache,ServiceWorker"
  "lite + per-site + GPU caps"    = "--js-flags=--lite-mode --process-per-site --force-gpu-mem-available-mb=64 --force-gpu-mem-discardable-limit-mb=16"
}

# The runtime this runner has (Evergreen, per machine), and the one Groovy's
# browser process really runs, so a change of runtime shows between runs.
$wvKey = "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
$installed = (Get-ItemProperty $wvKey -ErrorAction SilentlyContinue).pv
$running = $null

function Measure-Tree([int]$root) {
  $all = Get-CimInstance Win32_Process -ErrorAction SilentlyContinue
  $tree = @(); $frontier = @($root)
  while ($frontier.Count -gt 0) {
    $next = @($all | Where-Object { $frontier -contains $_.ParentProcessId -and $_.ProcessId -ne $root })
    $tree += $next; $frontier = @($next | ForEach-Object { $_.ProcessId })
  }
  $ids = @($root) + @($tree | ForEach-Object { [int]$_.ProcessId })
  $kinds = [ordered]@{}; $total = 0.0
  foreach ($p in (Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object { $ids -contains [int]$_.IDProcess })) {
    $line = ($tree | Where-Object { $_.ProcessId -eq [int]$p.IDProcess } | Select-Object -First 1).CommandLine
    $kind = if ([int]$p.IDProcess -eq $root) { "groovy" } elseif ($line -match '--type=([a-z-]+)') { $Matches[1] } else { "browser" }
    $mb = $p.WorkingSetPrivate / 1MB
    $kinds[$kind] = [math]::Round(([double]($kinds[$kind] ?? 0)) + $mb, 1); $total += $mb
  }
  $browser = ($tree | Where-Object { $_.Name -like "msedgewebview2*" -and $_.CommandLine -notmatch '--type=' } | Select-Object -First 1).CommandLine
  return @{
    Total = [math]::Round($total, 1)
    Renderers = @($tree | Where-Object { $_.CommandLine -match '--type=renderer' }).Count
    Parts = (($kinds.GetEnumerator() | ForEach-Object { "$($_.Key) $($_.Value)" }) -join ", ")
    Browser = "$browser"
    Exe = ($tree | Where-Object { $_.Name -like "msedgewebview2*" } | Select-Object -First 1).ExecutablePath
  }
}

$rows = @()
foreach ($name in $candidates.Keys) {
  $flag = $candidates[$name]
  for ($run = 1; $run -le $Runs; $run++) {
    Get-Process -Name groovy -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 2
    Remove-Item $report -ErrorAction SilentlyContinue
    $env:GROOVY_BROWSER_ARGS = With $flag
    $env:GROOVY_SMOKE_VIEW = "frames"
    $proc = Start-Process -FilePath $Exe -PassThru
    Remove-Item Env:GROOVY_SMOKE_VIEW, Env:GROOVY_BROWSER_ARGS
    $deadline = (Get-Date).AddSeconds(60)
    # The island while it moves (the frame tour), the nearest to a call's island.
    $tourPeak = 0.0
    while (-not (Test-Path $report) -and (Get-Date) -lt $deadline) {
      $t = Measure-Tree $proc.Id
      if ($t.Total -gt $tourPeak) { $tourPeak = $t.Total }
      Start-Sleep -Milliseconds 500
    }
    $p95 = "-"; $max = "-"
    if (Test-Path $report) {
      $s = (Get-Content $report -Raw | ConvertFrom-Json).stats
      $p95 = $s.p95; $max = $s.max
    }
    Start-Sleep -Seconds 10
    $m = Measure-Tree $proc.Id
    if (-not $running -and $m.Exe) { $running = (Get-Item $m.Exe).VersionInfo.ProductVersion }
    # Settings on Brains in front, as through the peak test's cloud call.
    Start-Process -FilePath $Exe -ArgumentList "--settings", "brains" | Out-Null
    Start-Sleep -Seconds 15
    $hub = Measure-Tree $proc.Id
    $applied = if (-not $flag) { "-" } else { (($flag -split ' ') | ForEach-Object { ($_ -replace '^--disable-features=', '') -replace '^--', '' } | Where-Object { $m.Browser -notlike "*$_*" }).Count -eq 0 }
    $rows += [pscustomobject]@{ Flag = $name; Run = $run; TotalMB = $m.Total; Renderers = $m.Renderers; P95 = $p95; Longest = $max; Applied = $applied; Split = $m.Parts; HubMB = $hub.Total; TourMB = [math]::Round($tourPeak, 1); HubRenderers = $hub.Renderers; HubSplit = $hub.Parts }
    Get-Process -Name groovy -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  }
}

$baseline = ($rows | Where-Object Flag -eq "baseline" | Measure-Object TotalMB -Average).Average
$hubBase = ($rows | Where-Object Flag -eq "baseline" | Measure-Object HubMB -Average).Average
$tourBase = ($rows | Where-Object Flag -eq "baseline" | Measure-Object TourMB -Average).Average
Write-Host "`nWebView2 runtime: installed $installed, Groovy ran $running"
Write-Host "WebView2 flag matrix (idle 10 s after the frame tour; base: $base)"
foreach ($r in $rows) {
  $saved = [math]::Round($baseline - $r.TotalMB, 1)
  Write-Host ("  {0,-30} run {1}: {2} MB (saves {3}), {4} renderers, p95 {5} ms, longest {6} ms, flag applied {7}; {8}" -f $r.Flag, $r.Run, $r.TotalMB, $saved, $r.Renderers, $r.P95, $r.Longest, $r.Applied, $r.Split)
  Write-Host ("  {0,-30}   during the tour, at most: {1} MB (saves {2})" -f "", $r.TourMB, [math]::Round($tourBase - $r.TourMB, 1))
  Write-Host ("  {0,-30}   + Settings on Brains: {1} MB (saves {2}), {3} renderers; {4}" -f "", $r.HubMB, [math]::Round($hubBase - $r.HubMB, 1), $r.HubRenderers, $r.HubSplit)
}
Write-Host "Averages over $Runs runs (saves vs baseline: at rest / during the tour / with Settings; worst p95):"
foreach ($name in $candidates.Keys) {
  $rs = @($rows | Where-Object Flag -eq $name)
  $a = { param($k) [math]::Round(($rs | Measure-Object $k -Average).Average, 1) }
  $p95 = ($rs | ForEach-Object { [double]($_.P95 -replace '-', '0') } | Measure-Object -Maximum).Maximum
  Write-Host ("  {0,-30} {1} / {2} / {3}; p95 {4} ms; saves per run (tour): {5}" -f $name, [math]::Round($baseline - (& $a TotalMB), 1), [math]::Round($tourBase - (& $a TourMB), 1), [math]::Round($hubBase - (& $a HubMB), 1), $p95, (($rs | ForEach-Object { [math]::Round($tourBase - $_.TourMB, 1) }) -join ", "))
}
if ($env:GITHUB_STEP_SUMMARY) {
  "### WebView2 flags (round 4F item 6), idle after the frame tour" | Out-File -Append $env:GITHUB_STEP_SUMMARY
  "WebView2 runtime: installed $installed, Groovy ran $running" | Out-File -Append $env:GITHUB_STEP_SUMMARY
  "| Flag | MB | Saves | Renderers | MB with Settings | Saves | p95 ms | Longest ms | Applied | Split |" | Out-File -Append $env:GITHUB_STEP_SUMMARY
  "|---|---|---|---|---|---|---|---|---|---|" | Out-File -Append $env:GITHUB_STEP_SUMMARY
  foreach ($r in $rows) {
    "| $($r.Flag) | $($r.TotalMB) | $([math]::Round($baseline - $r.TotalMB, 1)) | $($r.Renderers) | $($r.HubMB) | $([math]::Round($hubBase - $r.HubMB, 1)) | $($r.P95) | $($r.Longest) | $($r.Applied) | $($r.Split) |" | Out-File -Append $env:GITHUB_STEP_SUMMARY
  }
}
