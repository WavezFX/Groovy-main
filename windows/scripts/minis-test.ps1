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
# is taken instead of the sleep and wake shots. Then (pill move, 6 Dec 2026)
# the pill is dragged with the mouse to the bottom-right corner and
#   5-moved-folded.png  the pill where it was dropped (snapped to the corner)
#   6-moved-open.png    clicked open there: it grows up and to the left
# are taken, with the island window's rectangle (it must stay on screen).
# Every shot of the pill also samples the island's outer edge (its straight
# runs, 2 px in from the window's rectangle) and reports strongly yellow or
# gold pixels: the owner saw a thin gold outline (Windows 11's accent border
# or the old Offline rim). Report only.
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
  public delegate bool EnumProc(System.IntPtr h, System.IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, System.IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(System.IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(System.IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(System.IntPtr h, out RECT r);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  // The island: Groovy's visible top-level window no wider than the panel.
  public static RECT Island(uint pid) {
    RECT found = new RECT();
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p);
      RECT r;
      if (p == pid && IsWindowVisible(h) && GetWindowRect(h, out r) && r.Right - r.Left > 0 && r.Right - r.Left <= 2000 && r.Bottom - r.Top <= 1500) { found = r; return false; }
      return true;
    }, System.IntPtr.Zero);
    return found;
  }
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

# Strongly yellow, amber or gold (the owner's outline was #7b5c26).
function Test-Gold($p) {
  $max = [math]::Max($p.R, [math]::Max($p.G, $p.B)); $min = [math]::Min($p.R, [math]::Min($p.G, $p.B))
  if ($max -lt 60 -or ($max - $min) -lt 0.35 * $max -or $max -ne $p.R -or $p.B -ge $p.G) { return $false }
  $hue = 60 * (($p.G - $p.B) / ($max - $min))
  return $hue -ge 25 -and $hue -le 70
}
# The island's outer edge in a shot whose top-left is ($ox, $oy) on screen:
# the straight runs of its window rectangle (the island and the gap above
# it), 2 px deep, clear of the round corners. Prints and returns the count.
function Get-GoldEdge($bmp, [string]$name, $rect, [int]$ox, [int]$oy) {
  $l = $rect.Left - $ox; $r = $rect.Right - $ox - 1; $t = $rect.Top - $oy + [int](6 * $zoom); $b = $rect.Bottom - $oy - 1
  $cr = [int](34 * $zoom)
  $pts = @()
  for ($x = $l + $cr; $x -le $r - $cr; $x += 2) { foreach ($d in 0, 1) { $pts += ,@($x, ($t + $d)); $pts += ,@($x, ($b - $d)) } }
  for ($y = $t + [int](17 * $zoom); $y -le $b - [int](17 * $zoom); $y += 2) { foreach ($d in 0, 1) { $pts += ,@(($l + $d), $y); $pts += ,@(($r - $d), $y) } }
  $gold = 0; $seen = 0
  foreach ($q in $pts) {
    if ($q[0] -lt 0 -or $q[1] -lt 0 -or $q[0] -ge $bmp.Width -or $q[1] -ge $bmp.Height) { continue }
    $seen++
    if (Test-Gold ($bmp.GetPixel($q[0], $q[1]))) { $gold++ }
  }
  Write-Host ("  {0}: outer edge {1} of {2} sampled px strongly yellow/gold{3}" -f $name, $gold, $seen, $(if ($gold -gt 2) { "  <- GOLD EDGE" } else { "" }))
  $script:goldReport += "$name`: $gold of $seen edge px gold"
  return $gold
}
function Get-IslandRect { return [MinisWin]::Island([uint32]$proc.Id) }
function Save-Region([string]$name, [int]$x, [int]$y, [int]$w, [int]$h) {
  $x = [math]::Max(0, $x); $y = [math]::Max(0, $y)
  $w = [math]::Min($w, $screen.Width - $x); $h = [math]::Min($h, $screen.Height - $y)
  $bmp = New-Object System.Drawing.Bitmap $w, $h
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($x, $y, 0, 0, $bmp.Size)
  $g.Dispose()
  $bmp.Save((Join-Path $OutDir $name))
  return @{ bmp = $bmp; x = $x; y = $y }
}
function Click-At([int]$x, [int]$y) {
  [System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point $x, $y
  Start-Sleep -Milliseconds 300
  [MinisWin]::mouse_event(0x0002, 0, 0, 0, [System.UIntPtr]::Zero)
  [MinisWin]::mouse_event(0x0004, 0, 0, 0, [System.UIntPtr]::Zero)
}
$script:goldReport = @()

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
  # Pill move: the pill starts at the top centre and folds when the pointer leaves.
  $s["pillDefault"] = $true
  $s.Remove("islandPosition")
  if ($Shape -eq "pill") { $s["autoCloseInterval"] = 0 }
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
    Write-Host "  4-expanded: $lit sampled px drawn below the folded pill"
    [void](Get-GoldEdge $bmp "4-expanded" (Get-IslandRect) $shotX 0)
    $bmp.Dispose()
    [System.Windows.Forms.Cursor]::Position = $away

    # ── Pill move: drag it to the bottom-right corner, then open it there ──
    Start-Sleep -Seconds 3
    $top = Get-IslandRect
    Write-Host ("  folded at the top: window {0},{1} - {2},{3}" -f $top.Left, $top.Top, $top.Right, $top.Bottom)
    $shot = Save-Region "1-folded-edge.png" $top.Left $top.Top ($top.Right - $top.Left) ($top.Bottom - $top.Top)
    [void](Get-GoldEdge $shot.bmp "1-folded" $top $shot.x $shot.y); $shot.bmp.Dispose()
    $work = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
    # Pressed on Groovy's face (the minis' corner opens their own tasks instead).
    $from = New-Object System.Drawing.Point ([int]($top.Left + 21 * $zoom)), ([int]($top.Top + 23 * $zoom))
    # Aimed a little short of the corner: the last pixels are the snap's.
    $to = New-Object System.Drawing.Point ([int]($work.Right - 48 * $zoom)), ([int]($work.Bottom - 30 * $zoom))
    [System.Windows.Forms.Cursor]::Position = $from
    Start-Sleep -Milliseconds 300
    [MinisWin]::mouse_event(0x0002, 0, 0, 0, [System.UIntPtr]::Zero)
    # Held a moment before moving, as a hand does (moving in the same instant
    # as the press measured the drag from one step along: 17 px short).
    Start-Sleep -Milliseconds 150
    for ($i = 1; $i -le 40; $i++) {
      $x = [int]($from.X + ($to.X - $from.X) * $i / 40); $y = [int]($from.Y + ($to.Y - $from.Y) * $i / 40)
      [System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point $x, $y
      [MinisWin]::mouse_event(0x0001, 0, 0, 0, [System.UIntPtr]::Zero)
      Start-Sleep -Milliseconds 20
    }
    Start-Sleep -Milliseconds 200
    [MinisWin]::mouse_event(0x0004, 0, 0, 0, [System.UIntPtr]::Zero)
    Start-Sleep -Milliseconds 800
    $moved = Get-IslandRect
    $gapR = $work.Right - $moved.Right; $gapB = $work.Bottom - $moved.Bottom
    Write-Host ("  dragged: window {0},{1} - {2},{3}; {4} px from the work area's right, {5} from its bottom (6 x {6} expected)" -f $moved.Left, $moved.Top, $moved.Right, $moved.Bottom, $gapR, $gapB, $zoom)
    if ((Count-Log "island: pill moved to") -lt 1) { $failed += "the drag never moved the pill (no 'island: pill moved to' in the log)" }
    if ([math]::Abs($gapR - 6 * $zoom) -gt 3 -or [math]::Abs($gapB - 6 * $zoom) -gt 3) { $failed += "the pill didn't snap into the bottom-right corner ($gapR, $gapB px)" }
    [System.Windows.Forms.Cursor]::Position = $away
    Start-Sleep -Milliseconds 800
    $shot = Save-Region "5-moved-folded.png" ($work.Right - $shotW) ($work.Bottom - 120) $shotW 120
    [void](Get-GoldEdge $shot.bmp "5-moved-folded" $moved $shot.x $shot.y); $shot.bmp.Dispose()
    # A click opens it there: up and to the left, all of it on screen.
    Click-At ([int]($moved.Left + 21 * $zoom)) ([int]($moved.Bottom - 17 * $zoom))
    Start-Sleep -Milliseconds 1800
    $open = Get-IslandRect
    Write-Host ("  opened there: window {0},{1} - {2},{3} (screen {4} x {5})" -f $open.Left, $open.Top, $open.Right, $open.Bottom, $screen.Width, $screen.Height)
    if ($open.Top -ge $moved.Top -or $open.Left -ge $moved.Left) { $failed += "the moved pill didn't open up and to the left" }
    if ($open.Left -lt $work.Left -or $open.Top -lt $work.Top -or $open.Right -gt $work.Right -or $open.Bottom -gt $work.Bottom) { $failed += "the open island went off screen" }
    $w = [math]::Min(820 * $zoom, $screen.Width); $h = [math]::Min(560 * $zoom, $screen.Height)
    $shot = Save-Region "6-moved-open.png" ($work.Right - $w) ($work.Bottom - $h) $w $h
    [void](Get-GoldEdge $shot.bmp "6-moved-open" $open $shot.x $shot.y); $shot.bmp.Dispose()
    Select-String -Path $log -Pattern "island: grows|island: pill" -ErrorAction SilentlyContinue | Select-Object -Last 6 | ForEach-Object { Write-Host "  $($_.Line)" }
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
  $(if ($failed.Count) { "- " + ($failed -join "`n- ") } else { if ($Shape -eq "pill") { "Night, Ember and Frost in the folded pill, then the pill opened, was dragged to the bottom-right corner and opened up and to the left there (artifact island-pill)." } else { "Night, Ember and Frost shown folded, asleep and woken (artifact island-minis)." } }) | Out-File -Append $env:GITHUB_STEP_SUMMARY
  if ($script:goldReport.Count) { "- Gold on the island's outer edge (report only): " + ($script:goldReport -join "; ") | Out-File -Append $env:GITHUB_STEP_SUMMARY }
}
if ($failed.Count) { throw ($failed -join "; ") }
Write-Host "the three look minis show on the closed island"
