# The quiet test (FIXES_ROUND4F item 7). Starts Groovy with
# GROOVY_SMOKE_VIEW=quiet: the island folds, settles 8 s, then the page counts
# every timer and frame callback for 30 s (inside the first minute, so the
# island is awake) and writes %LOCALAPPDATA%\Groovy\quiet-test.json. Also reads
# Groovy's CPU (all its processes) over the same 30 s.
# Done when: 0 frames, 0 timers, CPU at most 0.1 %. Reports only for now.
# Then a second 30 s with three look minis alive in the corner (quiet-minis),
# printed only: frames and CPU while they look around.
#
#   pwsh scripts/quiet-test.ps1 -Exe release\test\groovy.exe

param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [int]$TimeoutSeconds = 75,
  # Skip the second, report-only pass with three look minis alive.
  [switch]$SkipMinis
)

$ErrorActionPreference = "Stop"
$Exe = (Resolve-Path $Exe).Path
$report = Join-Path (Join-Path $env:LOCALAPPDATA "Groovy") "quiet-test.json"
Remove-Item $report -ErrorAction SilentlyContinue
Get-Process -Name groovy -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

function Tree([int]$root) {
  $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId
  $ids = @($root)
  do {
    $more = @($all | Where-Object { $ids -contains $_.ParentProcessId -and $ids -notcontains $_.ProcessId } | ForEach-Object { [int]$_.ProcessId })
    $ids += $more
  } while ($more.Count -gt 0)
  return $ids
}
function CpuSeconds([int]$root) {
  $total = 0.0
  foreach ($id in (Tree $root)) {
    $p = Get-Process -Id $id -ErrorAction SilentlyContinue
    if ($p) { $total += $p.TotalProcessorTime.TotalSeconds }
  }
  return $total
}
$cores = [Environment]::ProcessorCount

$env:GROOVY_SMOKE_VIEW = "quiet"
$proc = Start-Process -FilePath $Exe -PassThru
Remove-Item Env:GROOVY_SMOKE_VIEW
# The page loads in about 2 s, folds at 4 s, starts counting 8 s later.
Start-Sleep -Seconds 15
$cpu0 = CpuSeconds $proc.Id
$t0 = Get-Date
$deadline = (Get-Date).AddSeconds($TimeoutSeconds)
while (-not (Test-Path $report) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
$wall = ((Get-Date) - $t0).TotalSeconds
$cpu = [math]::Round(100.0 * ((CpuSeconds $proc.Id) - $cpu0) / ($wall * $cores), 3)
Get-Process -Name groovy -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
if (-not (Test-Path $report)) { throw "No quiet report after $TimeoutSeconds s" }

$all = Get-Content $report -Raw | ConvertFrom-Json
$q = $all.quiet
$i = $all.island
# Round 4F item 9: what the settled island holds.
$files = (@($i.files | Select-Object -First 8) | ForEach-Object { "$($_.file) $($_.kb) KB" }) -join ", "
$held = "island page: JS heap $($i.jsHeapMb) MB used of $($i.jsHeapTotalMb), $($i.domNodes) DOM nodes; largest files: $files"
Write-Host "  $held"
$line = "folded and idle, 30 s: frames $($q.frames), timeouts $($q.timeouts), intervals $($q.intervals); CPU $cpu% (island $($q.mode)/$($q.view))"
Write-Host "  $line"
foreach ($s in @($q.sources | Select-Object -First 10)) { Write-Host ("    {0}: {1} calls" -f $s.at, $s.calls) }
$quiet = ($q.frames + $q.timeouts + $q.intervals) -eq 0

# The little Groovys alive (docs/ui/island/MINIS_ALIVE.md): the same 30 s with
# Night, Ember and Frost in the corner looking around (GROOVY_SMOKE_VIEW=
# quiet-minis, this page only). Report only: printed, never a failure.
$minisLine = $null
if (-not $SkipMinis) {
  try {
    $mreport = Join-Path (Join-Path $env:LOCALAPPDATA "Groovy") "quiet-minis-test.json"
    Remove-Item $mreport -ErrorAction SilentlyContinue
    $env:GROOVY_SMOKE_VIEW = "quiet-minis"
    $mproc = Start-Process -FilePath $Exe -PassThru
    Remove-Item Env:GROOVY_SMOKE_VIEW
    Start-Sleep -Seconds 15
    $mcpu0 = CpuSeconds $mproc.Id
    $mt0 = Get-Date
    $mdeadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while (-not (Test-Path $mreport) -and (Get-Date) -lt $mdeadline) { Start-Sleep -Milliseconds 500 }
    $mwall = ((Get-Date) - $mt0).TotalSeconds
    $mcpu = [math]::Round(100.0 * ((CpuSeconds $mproc.Id) - $mcpu0) / ($mwall * $cores), 3)
    Get-Process -Name groovy -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    if (Test-Path $mreport) {
      $mq = (Get-Content $mreport -Raw | ConvertFrom-Json).quiet
      $minisLine = "three look minis alive, 30 s: frames $($mq.frames), timeouts $($mq.timeouts), intervals $($mq.intervals); CPU $mcpu% ($($mq.minis) minis shown, resting $($mq.rest), still: $($mq.still), life $($mq.life | ConvertTo-Json -Compress); island $($mq.mode)/$($mq.view))"
      foreach ($s in @($mq.sources | Select-Object -First 6)) { Write-Host ("    minis {0}: {1} calls" -f $s.at, $s.calls) }
    } else {
      $minisLine = "three look minis alive: no report after $TimeoutSeconds s"
    }
  } catch {
    $minisLine = "three look minis alive: $($_.Exception.Message)"
  }
  Write-Host "  $minisLine"
  $glog = Join-Path (Join-Path $env:LOCALAPPDATA "Groovy") "groovy.log"
  if (Test-Path $glog) { Select-String -Path $glog -Pattern "island: minis" | Select-Object -Last 8 | ForEach-Object { Write-Host "    $($_.Line)" } }
}

if ($env:GITHUB_STEP_SUMMARY) {
  "### Quiet island (4F item 7): $(if ($quiet) { '✅ nothing runs' } else { '⚠️ callbacks ran' })" | Out-File -Append $env:GITHUB_STEP_SUMMARY
  $line | Out-File -Append $env:GITHUB_STEP_SUMMARY
  $held | Out-File -Append $env:GITHUB_STEP_SUMMARY
  if ($minisLine) { "Little Groovys alive (report only): $minisLine" | Out-File -Append $env:GITHUB_STEP_SUMMARY }
}
if (-not $quiet) { throw "The folded, idle island ran callbacks: $line" }
