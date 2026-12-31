# Rust UI stage 1 (docs/plan/RUST_UI_MIGRATION.md): the native folded pill,
# Settings -> Island -> "Native island (preview)" on, with its little Groovys
# (the three look minis, alive). Report only (the workflow step has
# continue-on-error); the user's settings.json is put back.
#
#   1-pill.png, 1-pill-b.png, 1-pill-c.png  the native pill and its minis, a second apart
#   2-home.png    clicked: the native home (stage 2), no WebView2
#   2-home-hover.png  the cursor on the Mail tile (its light, its tooltip)
#   2-card.png    the Mail tile grown into its native card
#   3-web-mail.png    the card's Open: the web island built and opened on its full card
#   4-back.png    folded: 1.5 s later the web island is destroyed, the pill back
#   8-approval.png, 8-approval-ar.png, 8-question.png, 8-notice.png, 8-drop.png, 8-drop-choose.png
#                 stage 4's sheets under the pill (the ci build's GROOVY_SHEET_DEMO), Arabic mirrored;
#                 8-web-approval.png the web island's card, for its MB
#   9-settings-<page>.png  stage 5's native Settings, each page (-ar: Arabic; stage 6: the home's full cards spotify, music, mailcard, discord, creative, overview, recap), 9-settings-quick.png the
#                 island's quick settings, 9-web-settings.png the web Settings (for its MB)
#
# Prints one table: total private working set (all of Groovy's processes, as
# docs/GROOVY_SPEC.md section 8 counts) at 30 s and at 120 s (no growth at
# rest), CPU % of the machine over 30 s, processes, then open and after the
# handoff back; and the "native island:" log lines.
#
#   pwsh scripts/native-island-test.ps1 -Exe release\test\groovy.exe -OutDir native-island-shots

param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [string]$OutDir = "native-island-shots",
  [int]$SleepWithin = 90
)

$ErrorActionPreference = "Stop"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $OutDir | Out-Null
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type @"
using System.Runtime.InteropServices;
public static class NativeWin {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, System.UIntPtr extra);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr FindWindowW(string cls, string title);
  [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "FindWindowW")] public static extern System.IntPtr FindClass(string cls, System.IntPtr title);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(System.IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(System.IntPtr h, out RECT r);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
}
"@
[NativeWin]::SetProcessDPIAware() | Out-Null

$local = Join-Path $env:LOCALAPPDATA "Groovy"
$roaming = Join-Path $env:APPDATA "Groovy"
$log = Join-Path $local "groovy.log"
$settings = Join-Path $roaming "settings.json"
$backup = "$settings.native-test"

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
function Get-Pill {
  $h = [NativeWin]::FindWindowW("GroovyNativeIsland", "Groovy")
  $r = New-Object NativeWin+RECT
  $visible = ($h -ne [System.IntPtr]::Zero) -and [NativeWin]::IsWindowVisible($h)
  if ($h -ne [System.IntPtr]::Zero) { [NativeWin]::GetWindowRect($h, [ref]$r) | Out-Null }
  return @{ visible = $visible; rect = $r }
}
function Get-Home {
  $h = [NativeWin]::FindWindowW("GroovyNativeHome", "Groovy")
  $r = New-Object NativeWin+RECT
  $visible = ($h -ne [System.IntPtr]::Zero) -and [NativeWin]::IsWindowVisible($h)
  if ($h -ne [System.IntPtr]::Zero) { [NativeWin]::GetWindowRect($h, [ref]$r) | Out-Null }
  return @{ visible = $visible; rect = $r }
}
function Shot([string]$name, $r) {
  $x = [math]::Max(0, $r.Left - 40); $y = [math]::Max(0, $r.Top); $w = [math]::Max(200, ($r.Right - $r.Left) + 80); $h = [math]::Max(80, ($r.Bottom - $r.Top) + 40)
  $bmp = New-Object System.Drawing.Bitmap $w, $h
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($x, $y, 0, 0, $bmp.Size)
  $g.Dispose()
  $bmp.Save((Join-Path $OutDir $name))
  # The minis' colours in the shot: green (Night), orange (Ember), blue (Frost).
  $c = @{ green = 0; orange = 0; blue = 0 }
  for ($py = 0; $py -lt $h; $py++) {
    for ($px = 0; $px -lt $w; $px++) {
      $p = $bmp.GetPixel($px, $py)
      if ($p.G -gt 150 -and $p.R -lt 140 -and $p.B -lt 170) { $c.green++ }
      elseif ($p.R -gt 180 -and $p.G -gt 60 -and $p.G -lt 170 -and $p.B -lt 110) { $c.orange++ }
      elseif ($p.B -gt 170 -and $p.R -lt 120) { $c.blue++ }
    }
  }
  # The window's corners (inside its rectangle, outside its rounded region) against the desktop
  # beside it: the same colour means see-through corners, a dark one the old square behind them.
  $corner = ""
  $cx = @(($r.Left - $x + 1), ($r.Right - $x - 2)); $cy = @(($r.Top - $y + 1), ($r.Bottom - $y - 2)); $bx = $r.Left - $x - 6
  if ($bx -ge 0 -and $cx[1] -lt $w -and $cy[1] -lt $h -and $cy[0] -ge 0) {
    $fmt = { param($p) "{0},{1},{2}" -f $p.R, $p.G, $p.B }
    $desk = $bmp.GetPixel($bx, $cy[0]); $odd = 0; $parts = @()
    foreach ($py in $cy) { foreach ($px in $cx) { $p = $bmp.GetPixel($px, $py); $parts += (& $fmt $p); if ([math]::Abs($p.R - $desk.R) + [math]::Abs($p.G - $desk.G) + [math]::Abs($p.B - $desk.B) -gt 30) { $odd++ } } }
    $corner = "; corners {0} vs desktop {1}: {2}" -f ($parts -join " "), (& $fmt $desk), $(if ($odd -eq 0) { "see-through" } else { "$odd not see-through" })
  }
  $bmp.Dispose()
  Write-Host ("  {0}: green {1}, orange {2}, blue {3} px{4}" -f $name, $c.green, $c.orange, $c.blue, $corner)
}
function Click-At([int]$x, [int]$y) {
  [System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point $x, $y
  Start-Sleep -Milliseconds 300
  [NativeWin]::mouse_event(0x0002, 0, 0, 0, [System.UIntPtr]::Zero)
  [NativeWin]::mouse_event(0x0004, 0, 0, 0, [System.UIntPtr]::Zero)
}

Stop-Groovy
$had = Test-Path $settings
if ($had) { Copy-Item $settings $backup -Force }
$rows = @()
try {
  New-Item -ItemType Directory -Force $roaming | Out-Null
  $s = if ($had) { Get-Content $settings -Raw | ConvertFrom-Json -AsHashtable } else { @{} }
  $s["nativeIsland"] = $true
  $s["islandMinis"] = @{ tasks = $true; looks = $true; alive = $true }
  $s["hatchDone"] = $true
  $s["openOnHover"] = $false
  $s["islandShape"] = "pill"
  # Stage 2: a full first page of tiles and a second page, on the soft backdrop.
  $s["islandBackdrop"] = "soft"
  $s["islandTiles"] = @{ preset = "custom"; tiles = @(
    @{ kind = "music" }, @{ kind = "reminders" }, @{ kind = "mail" }, @{ kind = "system" },
    @{ kind = "discord" }, @{ kind = "instagram" }, @{ kind = "creative" }, @{ kind = "clipboard" },
    @{ kind = "site"; target = "https://github.com"; label = "GitHub" }, @{ kind = "agents" }) }
  $s["pillDefault"] = $true
  $s["autoCloseInterval"] = 0
  $s.Remove("islandPosition")
  $s | ConvertTo-Json -Depth 40 | Set-Content -Path $settings -Encoding utf8
  Remove-Item $log -Force -ErrorAction SilentlyContinue

  $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  [System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point ($screen.Width - 40), ($screen.Height - 80)
  $env:GROOVY_SLEEP_TEST = "1"
  $proc = Start-Process -FilePath $Exe -PassThru
  Remove-Item Env:GROOVY_SLEEP_TEST
  if (-not (Wait-Log "native island: on" 1 40)) { Write-Host "the native island never started (see the log below)" }

  Start-Sleep -Seconds 28
  $pill = Get-Pill
  Write-Host ("native pill window: visible {0}, {1},{2} to {3},{4}" -f $pill.visible, $pill.rect.Left, $pill.rect.Top, $pill.rect.Right, $pill.rect.Bottom)
  $mb30, $n30 = Get-Mb $proc.Id
  Shot "1-pill.png" $pill.rect
  Start-Sleep -Seconds 1; Shot "1-pill-b.png" $pill.rect
  Start-Sleep -Seconds 1; Shot "1-pill-c.png" $pill.rect
  $c0 = Get-CpuSeconds $proc.Id; $t0 = Get-Date
  Start-Sleep -Seconds 30
  $cpu = [math]::Round(100.0 * ((Get-CpuSeconds $proc.Id) - $c0) / (((Get-Date) - $t0).TotalSeconds * [Environment]::ProcessorCount), 3)
  Start-Sleep -Seconds 58
  $mb120, $n120 = Get-Mb $proc.Id
  $rows += "| native pill, 3 look minis alive | $mb30 ($n30 proc) | $mb120 ($n120 proc) | $cpu |"

  # Stage 2: a click on Groovy's face opens the native home (no WebView2).
  $r = $pill.rect
  $k = ($r.Bottom - $r.Top) / 46.0
  $faceX = [int]($r.Left + ($r.Right - $r.Left) / 2 - 56 * $k + 21 * $k)
  $faceY = [int]($r.Top + 23 * $k)
  Click-At $faceX $faceY
  $homeOpen = Wait-Log "native home: open" 1 15
  Start-Sleep -Seconds 3
  $mbHome, $nHome = Get-Mb $proc.Id
  # At rest (the cursor still on it, nothing changing) the home draws nothing: its CPU over 10 s.
  $c0 = Get-CpuSeconds $proc.Id; $t0 = Get-Date
  Start-Sleep -Seconds 10
  $cpuHome = [math]::Round(100.0 * ((Get-CpuSeconds $proc.Id) - $c0) / (((Get-Date) - $t0).TotalSeconds * [Environment]::ProcessorCount), 3)
  $hw = Get-Home
  Write-Host ("native home: {0}, visible {1}, {2},{3} to {4},{5}" -f $homeOpen, $hw.visible, $hw.rect.Left, $hw.rect.Top, $hw.rect.Right, $hw.rect.Bottom)
  Shot "2-home.png" $hw.rect
  # The cursor rests on a tile: its tooltip if the text is cut, the hover light.
  $hk = ($hw.rect.Right - $hw.rect.Left) / 636.0
  [System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point ([int]($hw.rect.Left + 486 * $hk)), ([int]($hw.rect.Top + 90 * $hk))
  Start-Sleep -Seconds 2
  Shot "2-home-hover.png" $hw.rect
  # Away from it: it folds back to the pill at once (700 ms), nothing kept.
  [System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point ($screen.Width - 40), ($screen.Height - 80)
  $folded = Wait-Log "native home: folded" 1 10
  Start-Sleep -Seconds 10
  $mbAfterHome, $nAfterHome = Get-Mb $proc.Id
  Write-Host "native home folded: $folded; native pill visible: $((Get-Pill).visible)"
  $rows += "| native home open (no WebView2) | $mbHome ($nHome proc) | | $cpuHome |"
  $rows += "| pill again, 10 s after the home folded | $mbAfterHome ($nAfterHome proc) | | |"

  # The grown cards aren't native yet: the Mail tile opens the web island on its card.
  Click-At $faceX $faceY
  Wait-Log "native home: open" 2 15 | Out-Null
  Start-Sleep -Seconds 1
  $hw = Get-Home
  $hk = ($hw.rect.Right - $hw.rect.Left) / 636.0
  Click-At ([int]($hw.rect.Left + 492 * $hk)) ([int]($hw.rect.Top + 88 * $hk))
  # The Mail tile grows into its native card; its Open button takes the web island's full card.
  Start-Sleep -Seconds 1
  $mbCard, $nCard = Get-Mb $proc.Id
  Shot "2-card.png" $hw.rect
  $rows += "| native home with the Mail card grown | $mbCard ($nCard proc) | | |"
  # A screen reader finds the card's buttons (AccessKit's UI Automation tree).
  try {
    $hh = [NativeWin]::FindWindowW("GroovyNativeHome", "Groovy")
    $el = [System.Windows.Automation.AutomationElement]::FromHandle($hh)
    $cond = New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::ControlTypeProperty), ([System.Windows.Automation.ControlType]::Button)
    $names = @($el.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond) | ForEach-Object { $_.Current.Name })
    Write-Host ("UI Automation buttons on the home with the Mail card: {0}" -f ($names -join " | "))
  } catch { Write-Host "UI Automation: $($_.Exception.Message)" }
  Click-At ([int]($hw.rect.Left + 296 * $hk)) ([int]($hw.rect.Top + 193 * $hk))
  $opened = Wait-Log "native island: web island open" 1 30
  Start-Sleep -Seconds 4
  $mbOpen, $nOpen = Get-Mb $proc.Id
  Write-Host "web island opened from the home: $opened; native pill visible: $((Get-Pill).visible)"
  $island = @{ Left = $screen.Width / 2 - 360; Top = 0; Right = $screen.Width / 2 + 360; Bottom = 420 }
  Shot "3-web-mail.png" $island
  # Away from it: it folds, and 1.5 s later its WebView2 is destroyed and the pill is back.
  [System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point ($screen.Width - 40), ($screen.Height - 80)
  Click-At ($screen.Width - 60) ($screen.Height - 120)
  $t0 = Get-Date
  $back = Wait-Log "native island: web island closed" 1 $SleepWithin
  $took = [math]::Round(((Get-Date) - $t0).TotalSeconds, 1)
  Start-Sleep -Seconds 10
  $mbBack, $nBack = Get-Mb $proc.Id
  Write-Host "back to the pill: $back after $took s; native pill visible: $((Get-Pill).visible)"
  Shot "4-back.png" (Get-Pill).rect
  $rows += "| web island opened from the home (Mail card) | $mbOpen ($nOpen proc) | | |"
  $rows += "| pill again, 10 s after the web island folded ($took s to hand back) | $mbBack ($nBack proc) | | |"

  # Stage 3: the home's Ask opens the native chat (DirectWrite text, RichEdit field).
  function Open-Chat {
    $p = Get-Pill
    $k2 = ($p.rect.Bottom - $p.rect.Top) / 46.0
    Click-At ([int]($p.rect.Left + ($p.rect.Right - $p.rect.Left) / 2 - 56 * $k2 + 21 * $k2)) ([int]($p.rect.Top + 23 * $k2))
    Start-Sleep -Seconds 2
    $h2 = Get-Home
    $k3 = ($h2.rect.Right - $h2.rect.Left) / 636.0
    Click-At ([int]($h2.rect.Left + 285.6 * $k3)) ([int]($h2.rect.Top + 23 * $k3))
  }
  function Get-Chat {
    $h = [NativeWin]::FindWindowW("GroovyNativeChat", "Groovy")
    $r = New-Object NativeWin+RECT
    if ($h -ne [System.IntPtr]::Zero) { [NativeWin]::GetWindowRect($h, [ref]$r) | Out-Null }
    return @{ handle = $h; rect = $r }
  }
  function Uia-Names($h) {
    try {
      $el = [System.Windows.Automation.AutomationElement]::FromHandle($h)
      $all = $el.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
      return (@($all | ForEach-Object { $_.Current.ControlType.ProgrammaticName.Replace("ControlType.", "") + ":" + $_.Current.Name }) -join " | ")
    } catch { return "UI Automation: $($_.Exception.Message)" }
  }
  Open-Chat
  $chatOpen = Wait-Log "native chat: open" 1 15
  Start-Sleep -Seconds 3
  $c = Get-Chat
  $mbChat, $nChat = Get-Mb $proc.Id
  Shot "5-chat-empty.png" $c.rect
  $c0 = Get-CpuSeconds $proc.Id; $t0 = Get-Date
  Start-Sleep -Seconds 10
  $cpuChat = [math]::Round(100.0 * ((Get-CpuSeconds $proc.Id) - $c0) / (((Get-Date) - $t0).TotalSeconds * [Environment]::ProcessorCount), 3)
  Write-Host "native chat: $chatOpen; UI Automation: $(Uia-Names $c.handle)"
  # The model picker floats under the model button; Esc closes it.
  $ck = ($c.rect.Right - $c.rect.Left) / 440.0
  Click-At ([int]($c.rect.Left + 60 * $ck)) ([int]($c.rect.Top + 29 * $ck))
  Start-Sleep -Seconds 4
  Shot "5-chat-picker.png" $c.rect
  [System.Windows.Forms.SendKeys]::SendWait("{ESC}")
  Start-Sleep -Seconds 1
  # Typed into the RichEdit field, Enter sends: the same Rust chat as the web chat answers (no AI on the runner: its error capsule).
  $ck = ($c.rect.Right - $c.rect.Left) / 440.0
  Click-At ([int]($c.rect.Left + 200 * $ck)) ([int]($c.rect.Top + 508 * $ck))
  Start-Sleep -Milliseconds 500
  [System.Windows.Forms.SendKeys]::SendWait("Hello Groovy, what time is it?{ENTER}")
  Start-Sleep -Seconds 8
  $mbReply, $nReply = Get-Mb $proc.Id
  Shot "5-chat-reply.png" $c.rect
  $rows += "| native chat open, empty (DirectWrite + RichEdit, no WebView2) | $mbChat ($nChat proc) | | $cpuChat |"
  $rows += "| native chat after one turn | $mbReply ($nReply proc) | | |"
  [System.Windows.Forms.SendKeys]::SendWait("{ESC}")
  $closed = Wait-Log "native chat: closed" 1 10
  Start-Sleep -Seconds 10
  $mbAfterChat, $nAfterChat = Get-Mb $proc.Id
  $rows += "| pill again, 10 s after the chat closed ($closed) | $mbAfterChat ($nAfterChat proc) | | |"
  if (Test-Path $log) { Select-String -Path $log -Pattern "native chat|native glass|native island: (web|opened)|island: falling" | Select-Object -First 20 | ForEach-Object { "log: " + $_.Line } | Write-Host }
  Stop-Groovy

  # Every chat state at once (the ci build's GROOVY_CHAT_DEMO=demo): Markdown, a code block, a
  # tool's question, an error, an answer streaming; then the model picker.
  # Stage 4: "call" shows a call as the web fixes have it (docs/ui/capsules/call/); "live" opens the
  # chat and presses its phone (a real native call: the runner may have no microphone, so the
  # call bar may say so) and then its microphone (a dictation); "webcall" starts the web
  # island's call for the memory comparison (report only).
  foreach ($mode in @("demo", "web", "call", "live", "webcall")) {
    Remove-Item $log -Force -ErrorAction SilentlyContinue
    $env:GROOVY_SLEEP_TEST = "1"
    if ($mode -ne "live") { $env:GROOVY_CHAT_DEMO = $mode }
    $proc = Start-Process -FilePath $Exe -PassThru
    Remove-Item Env:GROOVY_SLEEP_TEST; Remove-Item Env:GROOVY_CHAT_DEMO -ErrorAction SilentlyContinue
    Wait-Log "native island: on" 1 40 | Out-Null
    Start-Sleep -Seconds 8
    Open-Chat
    if ($mode -eq "demo") {
      Wait-Log "native chat: open" 1 15 | Out-Null
      Start-Sleep -Seconds 3
      $c = Get-Chat
      $mbDemo, $nDemo = Get-Mb $proc.Id
      Shot "6-chat-states.png" $c.rect
      # Up to the start: the Markdown answer and its code block.
      $ck = ($c.rect.Right - $c.rect.Left) / 440.0
      [System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point ([int]($c.rect.Left + 220 * $ck)), ([int]($c.rect.Top + 250 * $ck))
      Start-Sleep -Milliseconds 300
      for ($i = 0; $i -lt 12; $i++) { [NativeWin]::mouse_event(0x0800, 0, 0, 120, [System.UIntPtr]::Zero); Start-Sleep -Milliseconds 80 }
      Start-Sleep -Seconds 1
      Shot "6-chat-states-top.png" $c.rect
      Write-Host "native chat (every state): UI Automation: $(Uia-Names $c.handle)"
      $rows += "| native chat open with every state (Markdown, code, approval, error, streaming) | $mbDemo ($nDemo proc) | | |"
    } elseif ($mode -eq "call") {
      Wait-Log "native chat: open" 1 15 | Out-Null
      Start-Sleep -Seconds 3
      $c = Get-Chat
      Shot "7-call.png" $c.rect
      Write-Host "native call (shown): UI Automation: $(Uia-Names $c.handle)"
    } elseif ($mode -eq "live") {
      Wait-Log "native chat: open" 1 15 | Out-Null
      Start-Sleep -Seconds 3
      $c = Get-Chat
      $ck = ($c.rect.Right - $c.rect.Left) / 440.0
      # The bar's phone (layout.rs call_button: 357..385 x 494..522).
      Click-At ([int]($c.rect.Left + 371 * $ck)) ([int]($c.rect.Top + 508 * $ck))
      $callOn = Wait-Log "native call started" 1 10
      Start-Sleep -Seconds 6
      $mbCall, $nCall = Get-Mb $proc.Id
      Shot "7-call-live.png" $c.rect
      Write-Host "native call (live): UI Automation: $(Uia-Names $c.handle)"
      $rows += "| native call, live ($callOn; report only) | $mbCall ($nCall proc) | | |"
      # End it from the call bar's red button (call_bar: its far end, 396..424 x 440..468).
      Click-At ([int]($c.rect.Left + 410 * $ck)) ([int]($c.rect.Top + 454 * $ck))
      $callOff = Wait-Log "native call ended" 1 10
      Start-Sleep -Seconds 2
      # The bar's microphone: a dictation (dictate_button: 325..353).
      Click-At ([int]($c.rect.Left + 339 * $ck)) ([int]($c.rect.Top + 508 * $ck))
      $dictOn = Wait-Log "native dictation started" 1 10
      Start-Sleep -Seconds 2
      Shot "7-dictate.png" $c.rect
      Write-Host "native call ended: $callOff; dictation: $dictOn"
      if (Test-Path $log) { Select-String -Path $log -Pattern "native (call|dictation)|microphone|call ended" | Select-Object -First 20 | ForEach-Object { "log: " + $_.Line } | Write-Host }
    } elseif ($mode -eq "webcall") {
      $webCall = Wait-Log "native island: web island open" 1 30
      Start-Sleep -Seconds 8
      $mbWebCall, $nWebCall = Get-Mb $proc.Id
      Shot "7-web-call.png" @{ Left = $screen.Width / 2 - 360; Top = 0; Right = $screen.Width / 2 + 360; Bottom = 560 }
      $rows += "| web call, for comparison ($webCall; report only) | $mbWebCall ($nWebCall proc) | | |"
    } else {
      $webChat = Wait-Log "native island: web island open" 1 30
      Start-Sleep -Seconds 5
      $mbWeb, $nWeb = Get-Mb $proc.Id
      Shot "6-web-chat.png" @{ Left = $screen.Width / 2 - 360; Top = 0; Right = $screen.Width / 2 + 360; Bottom = 560 }
      $rows += "| web chat open, for comparison ($webChat) | $mbWeb ($nWeb proc) | | |"
    }
    Stop-Groovy
  }

  # Stage 4, the rest: the sheets under the pill. The ci build's GROOVY_SHEET_DEMO sends, 8 s after
  # start, what the real event would: an agent's permission request or question (a hook event as
  # pipe.rs emits it), a notice with its button, files dragged over the pill and one dropped.
  # "web-approval": the same request with the native island off, the web island's card (its MB).
  function Get-Sheet {
    $h = [NativeWin]::FindWindowW("GroovyNativeSheet", "Groovy")
    $r = New-Object NativeWin+RECT
    if ($h -ne [System.IntPtr]::Zero) { [NativeWin]::GetWindowRect($h, [ref]$r) | Out-Null }
    return @{ handle = $h; rect = $r }
  }
  function Uia-Invoke($h, [string]$name) {
    try {
      $el = [System.Windows.Automation.AutomationElement]::FromHandle($h)
      $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, $name)
      $b = $el.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $cond)
      if ($b) { $b.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke(); return $true }
    } catch { Write-Host "UI Automation: $($_.Exception.Message)" }
    return $false
  }
  $lang = $s["language"]
  $sheetRows = @()
  foreach ($mode in @("approval", "approval-ar", "question", "notice", "drop", "web-approval")) {
    Remove-Item $log -Force -ErrorAction SilentlyContinue
    if ($mode -eq "approval-ar") { $s["language"] = "ar" } elseif ($null -ne $lang) { $s["language"] = $lang } else { $s.Remove("language") }
    $s["nativeIsland"] = ($mode -ne "web-approval")
    $s | ConvertTo-Json -Depth 40 | Set-Content -Path $settings -Encoding utf8
    $env:GROOVY_SLEEP_TEST = "1"
    $env:GROOVY_SHEET_DEMO = ($mode -replace "-ar$", "" -replace "^web-", "")
    $proc = Start-Process -FilePath $Exe -PassThru
    Remove-Item Env:GROOVY_SLEEP_TEST; Remove-Item Env:GROOVY_SHEET_DEMO -ErrorAction SilentlyContinue
    if ($mode -eq "web-approval") {
      Start-Sleep -Seconds 16
      $mbWebCard, $nWebCard = Get-Mb $proc.Id
      Shot "8-web-approval.png" @{ Left = $screen.Width / 2 - 360; Top = 0; Right = $screen.Width / 2 + 360; Bottom = 360 }
      $rows += "| web island's approval card, for comparison (report only) | $mbWebCard ($nWebCard proc) | | |"
      $sheetRows += "| web island's approval card (native island off) | $mbWebCard | $nWebCard |"
      Stop-Groovy
      continue
    }
    Wait-Log "native island: on" 1 40 | Out-Null
    $what = @{ "approval" = "approval shown"; "approval-ar" = "approval shown"; "question" = "question shown"; "notice" = "notice shown"; "drop" = "drop panel shown" }[$mode]
    $shown = Wait-Log "native sheet: $what" 1 30
    Start-Sleep -Seconds 2
    $sh = Get-Sheet; $p = Get-Pill
    $box = @{ Left = [math]::Min($sh.rect.Left, $p.rect.Left); Top = [math]::Min($sh.rect.Top, $p.rect.Top); Right = [math]::Max($sh.rect.Right, $p.rect.Right); Bottom = [math]::Max($sh.rect.Bottom, $p.rect.Bottom) }
    $mbSheet, $nSheet = Get-Mb $proc.Id
    Shot "8-$mode.png" $box
    Write-Host "native sheet ($mode, $shown): UI Automation: $(Uia-Names $sh.handle)"
    $rows += "| native $mode sheet ($shown; report only) | $mbSheet ($nSheet proc) | | |"
    $sheetRows += "| native $mode sheet (shown: $shown) | $mbSheet | $nSheet |"
    if ($mode -eq "approval") {
      # Allow, as a screen reader would press it: the decision goes to pipe.rs (no relay waits on CI: logged).
      $pressed = Uia-Invoke $sh.handle "Allow"
      $decided = Wait-Log "decision id=ci-1 allow" 1 10
      $gone = Wait-Log "native sheet: approval closed" 1 10
      Write-Host "Allow pressed: $pressed; decided: $decided; card gone: $gone; web island built: $(Count-Log 'native island: web island built')"
    } elseif ($mode -eq "question") {
      # The first question's "Preview", then the second's two options and Done.
      Uia-Invoke $sh.handle "Preview" | Out-Null
      Start-Sleep -Seconds 1
      Shot "8-question-2.png" $box
      $answered = (Uia-Invoke (Get-Sheet).handle "Discord") -and (Uia-Invoke (Get-Sheet).handle "Done")
      $decided = Wait-Log "answered a question" 1 10
      Write-Host "question answered: $answered, $decided"
    } elseif ($mode -eq "drop") {
      $chose = Wait-Log "native sheet: dropped file shown" 1 30
      Start-Sleep -Seconds 1
      $sh = Get-Sheet
      Shot "8-drop-choose.png" @{ Left = [math]::Min($sh.rect.Left, $p.rect.Left); Top = [math]::Min($sh.rect.Top, $p.rect.Top); Right = [math]::Max($sh.rect.Right, $p.rect.Right); Bottom = [math]::Max($sh.rect.Bottom, $p.rect.Bottom) }
      Write-Host "dropped file: $chose; UI Automation: $(Uia-Names $sh.handle)"
    }
    if (Test-Path $log) { Select-String -Path $log -Pattern "native sheet|decision id|decline id|files can|dropped" | Select-Object -First 20 | ForEach-Object { "log: " + $_.Line } | Write-Host }
    Stop-Groovy
  }
  # For the workflow's report-only memory step.
  (@("| Stage 4 sheets | MB | processes |", "|---|---|---|") + $sheetRows) | Set-Content -Path (Join-Path $OutDir "stage4-memory.md") -Encoding utf8

  # Rust UI stage 5: the native Settings (the ci build's GROOVY_SETTINGS_DEMO=native shows each
  # page in turn, sets the Backdrop to Solid and back as a click does, then the quick settings),
  # Arabic mirrored, and the web Settings on the same page (native island off) for its MB.
  function Get-Settings {
    # By its class alone: the title follows the page ("Groovy · Layout & tiles"), and PowerShell passes $null as "".
    $h = [NativeWin]::FindClass("GroovyNativeSettings", [System.IntPtr]::Zero)
    $r = New-Object NativeWin+RECT
    if ($h -ne [System.IntPtr]::Zero) { [NativeWin]::GetWindowRect($h, [ref]$r) | Out-Null }
    return @{ handle = $h; rect = $r }
  }
  $setRows = @()
  foreach ($mode in @("settings", "settings-ar", "settings-web")) {
    Remove-Item $log -Force -ErrorAction SilentlyContinue
    if ($mode -eq "settings-ar") { $s["language"] = "ar" } elseif ($null -ne $lang) { $s["language"] = $lang } else { $s.Remove("language") }
    $s["nativeIsland"] = ($mode -ne "settings-web")
    $s["islandBackdrop"] = "soft"
    $s | ConvertTo-Json -Depth 40 | Set-Content -Path $settings -Encoding utf8
    $env:GROOVY_SLEEP_TEST = "1"
    $env:GROOVY_SETTINGS_DEMO = $(if ($mode -eq "settings-web") { "web" } else { "native" })
    $proc = Start-Process -FilePath $Exe -PassThru
    Remove-Item Env:GROOVY_SLEEP_TEST; Remove-Item Env:GROOVY_SETTINGS_DEMO -ErrorAction SilentlyContinue
    if ($mode -eq "settings-web") {
      $seen = Wait-Log "native settings demo: web" 1 40
      Start-Sleep -Seconds 12
      $mbWeb, $nWeb = Get-Mb $proc.Id
      Shot "9-web-settings.png" @{ Left = 40; Top = 0; Right = $screen.Width - 40; Bottom = $screen.Height - 40 }
      $setRows += "| web Settings on Layout & tiles (native island off; opened: $seen) | $mbWeb | $nWeb |"
      Stop-Groovy
      continue
    }
    $suffix = $(if ($mode -eq "settings-ar") { "-ar" } else { "" })
    $pages = $(if ($mode -eq "settings-ar") { @("island", "general", "brains", "studio-editor") } else { @("island", "general", "sounds", "about", "speaking", "listening", "brains", "permissions", "skills", "memory", "system", "wardrobe", "accounts", "reminders", "browser", "dictation", "snippets", "styles", "notes", "insights", "spotify", "music", "mailcard", "discord", "creative", "overview", "recap", "studio", "studio-editor", "backdrop-solid", "quick") })
    foreach ($pg in $pages) {
      # The Studio's editor comes after every page (4 s each): the Arabic run, which skips them, waits for it longer.
      $seen = Wait-Log "native settings demo: $pg" 1 $(if ($pg -eq "studio-editor") { 180 } else { 40 })
      Start-Sleep -Milliseconds 700
      $w = Get-Settings
      if ($pg -eq "island") {
        $mbSet, $nSet = Get-Mb $proc.Id
        $setRows += "| native Settings, $pg$suffix | $mbSet | $nSet |"
        Write-Host "native settings ($mode): UI Automation: $(Uia-Names $w.handle)"
      }
      if ($pg -eq "quick") { $q = $w.rect; $p = Get-Pill; $w.rect = @{ Left = [math]::Min($q.Left, $p.rect.Left); Top = [math]::Min($q.Top, $p.rect.Top); Right = [math]::Max($q.Right, $p.rect.Right); Bottom = [math]::Max($q.Bottom, $p.rect.Bottom) } }
      Shot "9-settings-$pg$suffix.png" $w.rect
      if ($pg -eq "backdrop-solid") {
        $saved = (Get-Content $settings -Raw | ConvertFrom-Json).islandBackdrop
        Write-Host "Backdrop set to Solid natively: settings.json says '$saved'"
      }
    }
    if ($mode -eq "settings") {
      $done = Wait-Log "native settings demo: done" 1 30
      Start-Sleep -Seconds 10
      $mbIdle, $nIdle = Get-Mb $proc.Id
      $c0 = Get-CpuSeconds $proc.Id; Start-Sleep -Seconds 10; $cpu = [math]::Round(((Get-CpuSeconds $proc.Id) - $c0) / 10 / [Environment]::ProcessorCount * 100, 3)
      $setRows += "| native Settings open 10 s at rest ($done), CPU $cpu % | $mbIdle | $nIdle |"
      $after = (Get-Content $settings -Raw | ConvertFrom-Json).islandBackdrop
      Write-Host "Backdrop after the demo set it back: '$after'"
    }
    if (Test-Path $log) { Select-String -Path $log -Pattern "native settings|native glass" | Select-Object -First 30 | ForEach-Object { "log: " + $_.Line } | Write-Host }
    Stop-Groovy
  }
  (@("| Stage 5 Settings | MB | processes |", "|---|---|---|") + $setRows) | Set-Content -Path (Join-Path $OutDir "stage5-memory.md") -Encoding utf8
}
finally {
  Stop-Groovy
  if ($had) { Move-Item $backup $settings -Force } else { Remove-Item $settings -Force -ErrorAction SilentlyContinue }
}
"| Native island (stage 1) | MB at 30 s | MB at 120 s | CPU % (30 s) |"
"|---|---|---|---|"
$rows | ForEach-Object { $_ }
if (Test-Path $log) { Select-String -Path $log -Pattern "native (island|home|chat)|island: (waking|awake|asleep|not sleeping|falling)" | Select-Object -First 40 | ForEach-Object { "log: " + $_.Line } }
