# The little Groovys on the closed island (the owner, Dec 2026: "can't even see
# them on screen"). Starts Groovy with Settings -> Island -> Little Groovys ->
# Looks on (and opening on click, so the cursor can wake the island without
# opening it), and photographs the top of the screen three times:
#   1-folded.png  the island folded, awake: Night, Ember and Frost in its corner
#                 (and -b, -c a second apart each: they look around by themselves);
#   2-asleep.png  the picture standing in for the sleeping island;
#   3-woken.png   the island woken by the cursor (the minis drawn again).
# Counts the coloured pixels where the minis sit in each. Report only (the
# workflow step has continue-on-error); the user's settings.json is put back.
# -Shape pill (Settings -> Island -> Shape, the island pill): the same corner
# in the small floating pill, then a click opens it and
#   4-expanded.png  the pill grown into the open island
# is taken instead of the sleep and wake shots.
#
#   pwsh scripts/minis-test.ps1 -Exe release\test\groovy.exe -OutDir minis-shots
#   pwsh scripts/minis-test.ps1 -Exe release\test\groovy.exe -OutDir pill-shots -Shape pill

param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [string]$OutDir = "minis-shots",
  [int]$SleepWithin = 70,
  [ValidateSet("classic", "pill")][string]$Shape = "classic"
)

$ErrorActionPreference = "Stop"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $OutDir | Out-Null
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type @"
using System.Runtime.InteropServices;
public static class MinisWin {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, System.UIntPtr extra);
}
"@
[MinisWin]::SetProcessDPIAware() | Out-Null

$local = Join-Path $env:LOCALAPPDATA "Groovy"
$roaming = Join-Path $env:APPDATA "Groovy"
$log = Join-Path $local "groovy.log"
$settings = Join-Path $roaming "settings.json"
$backup = "$settings.minis-test"

function Stop-Groovy {
  Get-Process -Name groovy -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 1
}
function Count-Log([string]$text) {
  if (-not (Test-Path $log)) { return 0 }
  return @(Select-String -Path $log -SimpleMatch $text -ErrorAction SilentlyContinue).Count
}
function Wait-Log([string]$text, [int]$count, [int]$seconds) {
  $deadline = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $deadline) {
    if ((Count-Log $text) -ge $count) { return $true }
    Start-Sleep -Milliseconds 500
  }
  return $false
}

# The top middle of the main screen, where the island sits.
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$dpi = (Get-ItemProperty "HKCU:\Control Panel\Desktop\WindowMetrics" -Name AppliedDPI -ErrorAction SilentlyContinue).AppliedDPI
$zoom = if ($dpi) { $dpi / 96.0 } else { 1.0 }
$shotW = [math]::Min(700, $screen.Width)
$shotX = [int](($screen.Width - $shotW) / 2)
# The corner (island.ts applyGeometry): the closed island is 288 px wide; its
# minis sit from 25.5 + 45 px to 25.5 px left of its right edge, 32 px tall.
# The pill (core/pill.ts): 108 px wide, 34 tall, 6 px under the edge, its
# minis 15 px in from its right end.
$cx = $shotW / 2
$half, $inset, $bottom = if ($Shape -eq "pill") { 54, 15, 42 } else { 144, 25.5, 34 }
$minisLeft = [int]($cx + ($half - $inset - 45 - 6) * $zoom)
$minisRight = [int]($cx + ($half - $inset + 6) * $zoom)
$minisBottom = [int]($bottom * $zoom)

function Get-Shot([string]$name) {
  $bmp = New-Object System.Drawing.Bitmap $shotW, 120
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($shotX, 0, 0, 0, $bmp.Size)
  $g.Dispose()
  $bmp.Save((Join-Path $OutDir $name))
  # Coloured pixels where the minis sit: green (Night), orange (Ember), blue (Frost).
  $c = @{ green = 0; orange = 0; blue = 0 }
  for ($y = 0; $y -lt $minisBottom; $y++) {
    for ($x = $minisLeft; $x -lt $minisRight; $x++) {
      $p = $bmp.GetPixel($x, $y)
      if ($p.G -gt 150 -and $p.R -lt 140 -and $p.B -lt 170) { $c.green++ }
      elseif ($p.R -gt 180 -and $p.G -gt 60 -and $p.G -lt 170 -and $p.B -lt 110) { $c.orange++ }
      elseif ($p.B -gt 170 -and $p.R -lt 120) { $c.blue++ }
    }
  }
  $bmp.Dispose()
  $all = $c.green -gt 4 -and $c.orange -gt 4 -and $c.blue -gt 4
  Write-Host ("  {0}: green {1}, orange {2}, blue {3} px in the corner -> {4}" -f $name, $c.green, $c.orange, $c.blue, ($(if ($all) { "three minis" } else { "NOT all three" })))
  return $all
}

Stop-Groovy
$had = Test-Path $settings
if ($had) { Copy-Item $settings $backup -Force }
$failed = @()
try {
  New-Item -ItemType Directory -Force $roaming | Out-Null
  $s = if ($had) { Get-Content $settings -Raw | ConvertFrom-Json -AsHashtable } else { @{} }
  $s["islandMinis"] = @{ tasks = $true; looks = $true }
  $s["hatchDone"] = $true
  $s["openOnHover"] = $false
  $s["islandShape"] = $Shape
  $s | ConvertTo-Json -Depth 40 | Set-Content -Path $settings -Encoding utf8
  Remove-Item $log -Force -ErrorAction SilentlyContinue

  $away = New-Object System.Drawing.Point ($screen.Width - 40), ($screen.Height - 80)
  $onIsland = New-Object System.Drawing.Point ([int]($screen.Width / 2)), 4
  [System.Windows.Forms.Cursor]::Position = $away
  $env:GROOVY_SLEEP_TEST = "1"
  $proc = Start-Process -FilePath $Exe -PassThru
  Remove-Item Env:GROOVY_SLEEP_TEST

  # Built and folded: the page logs the corner each time it changes.
  if (-not (Wait-Log "island: minis 3" 1 40)) { $failed += "the island never logged three minis" }
  Start-Sleep -Seconds 12
  if (-not (Get-Shot "1-folded.png")) { $failed += "folded: the three minis aren't on screen" }
  # Alive (MINIS_ALIVE.md): two more a second apart, to see them look around.
  Start-Sleep -Milliseconds 1000
  [void](Get-Shot "1-folded-b.png")
  Start-Sleep -Milliseconds 1000
  [void](Get-Shot "1-folded-c.png")

  if ($Shape -eq "pill") {
    # A click in the pill's middle opens it: the morph, then the open island.
    [System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point ([int]($screen.Width / 2)), ([int](23 * $zoom))
    Start-Sleep -Milliseconds 300
    [MinisWin]::mouse_event(0x0002, 0, 0, 0, [System.UIntPtr]::Zero)
    [MinisWin]::mouse_event(0x0004, 0, 0, 0, [System.UIntPtr]::Zero)
    Start-Sleep -Milliseconds 1800
    $tall = [int][math]::Min(360 * $zoom, $screen.Height)
    $bmp = New-Object System.Drawing.Bitmap $shotW, $tall
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($shotX, 0, 0, 0, $bmp.Size)
    $g.Dispose()
    $bmp.Save((Join-Path $OutDir "4-expanded.png"))
    # Open: something lit well below where the folded pill ends.
    $lit = 0
    for ($y = [int](60 * $zoom); $y -lt [int](200 * $zoom); $y += 4) {
      for ($x = [int]($cx - 200 * $zoom); $x -lt [int]($cx + 200 * $zoom); $x += 4) {
        $p = $bmp.GetPixel($x, $y)
        if ([math]::Abs($p.R - $p.G) -gt 0 -or $p.R -gt 30) { $lit++ }
      }
    }
    $bmp.Dispose()
    Write-Host "  4-expanded: $lit sampled px drawn below the folded pill"
    [System.Windows.Forms.Cursor]::Position = $away
  } elseif (Wait-Log "island: asleep (" 1 $SleepWithin) {
    Start-Sleep -Seconds 2
    if (-not (Get-Shot "2-asleep.png")) { $failed += "asleep: the stand-in has no minis" }
    $woke = Count-Log "island: awake after"
    [System.Windows.Forms.Cursor]::Position = $onIsland
    if (Wait-Log "island: awake after" ($woke + 1) 10) {
      Start-Sleep -Milliseconds 1500
      if (-not (Get-Shot "3-woken.png")) { $failed += "woken: the minis didn't come back" }
    } else {
      $failed += "the island didn't wake for the cursor"
    }
    [System.Windows.Forms.Cursor]::Position = $away
  } else {
    Write-Host "  (the island didn't fall asleep within $SleepWithin s: no stand-in shot)"
  }
} finally {
  Stop-Groovy
  if ($had) { Move-Item $backup $settings -Force } else { Remove-Item $settings -Force -ErrorAction SilentlyContinue }
}

if (Test-Path $log) {
  Write-Host "groovy.log, the island's lines:"
  Select-String -Path $log -Pattern "island: minis|island: (falling )?asleep|island: awak|island: waking" | Select-Object -Last 12 | ForEach-Object { Write-Host "  $($_.Line)" }
}
if ($env:GITHUB_STEP_SUMMARY) {
  $(if ($Shape -eq "pill") { "### The island pill, folded and open" } else { "### Little Groovys on the closed island" }) | Out-File -Append $env:GITHUB_STEP_SUMMARY
  $(if ($failed.Count) { "- " + ($failed -join "`n- ") } else { if ($Shape -eq "pill") { "Night, Ember and Frost in the folded pill, then the pill opened (artifact island-pill)." } else { "Night, Ember and Frost shown folded, asleep and woken (artifact island-minis)." } }) | Out-File -Append $env:GITHUB_STEP_SUMMARY
}
if ($failed.Count) { throw ($failed -join "; ") }
Write-Host "the three look minis show on the closed island"
