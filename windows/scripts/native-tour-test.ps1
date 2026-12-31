# Rust UI stage 6 prep (docs/plan/RUST_UI_MIGRATION.md section 10): one run with
# Settings -> Island -> "Native island (preview)" on, through everything native
# (the ci build's GROOVY_SETTINGS_DEMO=tour: the home, the chat, an approval
# card, every native Settings page, a tile's menu, the phone's pairing code, the
# quick settings; stage 6: the shortcuts, the tray, reminders, « look at the screen? »,
# mail, a task card, the wake word's call, Shortcuts, Set up speech, local models,
# memory editing; Groovy on the desktop out, poked, dizzy, dressed, grown and home, each
# photographed, the native half of desktop Groovy's side-by-side sheet (buddy-native.png),
# the Coding Studio's native page with a made-up project,
# and the recap's share picture kept beside the shots
# with groovy.exe's MB), while a watcher looks for WebView2 four times a second; the report
# has a row per part saying whether a WebView2 process started during it.
# It records whether any WebView2 process of Groovy's ever started, when, during
# which part of the tour, and Groovy's own reason (its "webview: ... built" and
# "island: waking" log lines).
#
# The same run checks the masked RichEdit: the script clicks Dictation's
# Deepgram key field and types a made-up key; Groovy must say it is kept (read
# back from the system's store), and the key must appear in no log. Groovy
# removes it again afterwards.
#
# Report only: it never fails unless -FailOnWebView is passed (a flag of this
# script's own, which the workflow does not pass), and then only when a WebView2
# process started. Writes stage6-tour.md into -OutDir and prints it.
#   pwsh scripts/native-tour-test.ps1 -Exe release\test\groovy.exe -OutDir native-island-shots [-FailOnWebView]
param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [string]$OutDir = "native-island-shots",
  [switch]$FailOnWebView
)

$ErrorActionPreference = "Stop"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $OutDir | Out-Null
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type @"
using System.Runtime.InteropServices;
public static class TourWin {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, System.UIntPtr extra);
  [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "FindWindowW")] public static extern System.IntPtr FindClass(string cls, System.IntPtr title);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(System.IntPtr h, out RECT r);
}
"@
[TourWin]::SetProcessDPIAware() | Out-Null

$local = Join-Path $env:LOCALAPPDATA "Groovy"
$roaming = Join-Path $env:APPDATA "Groovy"
$log = Join-Path $local "groovy.log"
$settings = Join-Path $roaming "settings.json"
$backup = "$settings.tour-test"
$stageFile = Join-Path $env:TEMP "groovy-tour-stage.txt"
$seenFile = Join-Path $env:TEMP "groovy-tour-webview.txt"

function Stop-Groovy { Get-Process -Name groovy -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep -Seconds 1 }
function Count-Log([string]$text) { if (-not (Test-Path $log)) { return 0 }; return @(Select-String -Path $log -SimpleMatch $text -ErrorAction SilentlyContinue).Count }
function Wait-Log([string]$text, [int]$seconds) {
  $deadline = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $deadline) { if ((Count-Log $text) -ge 1) { return $true }; Start-Sleep -Milliseconds 300 }
  return $false
}
function Stage([string]$name) { Set-Content -Path $stageFile -Value $name -Encoding utf8 }
# Stage 6, item 2: Groovy on the desktop's native window (GroovyNativeDesktop), photographed
# with what is behind him, a margin round it so the glow shows.
function Shot-Desktop([string]$file) {
  $h = [TourWin]::FindClass("GroovyNativeDesktop", [System.IntPtr]::Zero)
  if ($h -eq [System.IntPtr]::Zero) { return "no window" }
  $r = New-Object TourWin+RECT
  [TourWin]::GetWindowRect($h, [ref]$r) | Out-Null
  $m = 24
  $w = $r.Right - $r.Left + 2 * $m; $hh = $r.Bottom - $r.Top + 2 * $m
  if ($w -le 2 * $m -or $hh -le 2 * $m) { return "empty window" }
  $bmp = New-Object System.Drawing.Bitmap $w, $hh
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($r.Left - $m, $r.Top - $m, 0, 0, $bmp.Size)
  $bmp.Save((Join-Path $OutDir $file), [System.Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $bmp.Dispose()
  return "$($r.Left),$($r.Top) $($r.Right - $r.Left) px"
}

# Stage 6, item 3: the Studio's native page (GroovyNativeSettings), the editor, the AI's diff.
function Shot-Settings([string]$file) {
  $h = [TourWin]::FindClass("GroovyNativeSettings", [System.IntPtr]::Zero)
  if ($h -eq [System.IntPtr]::Zero) { return "no window" }
  $r = New-Object TourWin+RECT
  [TourWin]::GetWindowRect($h, [ref]$r) | Out-Null
  $w = $r.Right - $r.Left; $hh = $r.Bottom - $r.Top
  if ($w -le 0 -or $hh -le 0) { return "empty window" }
  $bmp = New-Object System.Drawing.Bitmap $w, $hh
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($r.Left, $r.Top, 0, 0, $bmp.Size)
  $bmp.Save((Join-Path $OutDir $file), [System.Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $bmp.Dispose()
  return "$w x $hh px"
}

$result = "not run"
$exitCode = 0
Stop-Groovy
$had = Test-Path $settings
if ($had) { Copy-Item $settings $backup -Force }
$watcher = $null
try {
  New-Item -ItemType Directory -Force $roaming | Out-Null
  $s = @{}
  if ($had) { $s = Get-Content $settings -Raw | ConvertFrom-Json -AsHashtable }
  $s["nativeIsland"] = $true
  $s | ConvertTo-Json -Depth 40 | Set-Content -Path $settings -Encoding utf8
  Remove-Item $log, $seenFile -Force -ErrorAction SilentlyContinue
  Stage "start"

  # The watcher: every WebView2 process whose command line names groovy.exe (WebView2 passes
  # --webview-exe-name to each of its processes) or whose parent is groovy.exe, with the tour's
  # part at the moment it was first seen.
  $watcher = Start-ThreadJob -ArgumentList $stageFile, $seenFile -ScriptBlock {
    param($stageFile, $seenFile)
    $known = @{}
    while ($true) {
      $groovy = @(Get-CimInstance Win32_Process -Filter "Name='groovy.exe'" -ErrorAction SilentlyContinue | ForEach-Object { [int]$_.ProcessId })
      foreach ($p in @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" -ErrorAction SilentlyContinue)) {
        $ours = ($groovy -contains [int]$p.ParentProcessId) -or ("$($p.CommandLine)" -like "*webview-exe-name=groovy.exe*")
        if ($ours -and -not $known.ContainsKey([int]$p.ProcessId)) {
          $known[[int]$p.ProcessId] = $true
          $stage = (Get-Content $stageFile -ErrorAction SilentlyContinue | Select-Object -First 1)
          $type = if ("$($p.CommandLine)" -match "--type=([a-z-]+)") { $Matches[1] } else { "browser" }
          Add-Content -Path $seenFile -Value ("{0:HH:mm:ss.fff} pid {1} ({2}) during '{3}'" -f (Get-Date), $p.ProcessId, $type, $stage)
        }
      }
      Start-Sleep -Milliseconds 250
    }
  }

  $env:GROOVY_SLEEP_TEST = "1"
  $env:GROOVY_SETTINGS_DEMO = "tour"
  # The native half of the side-by-side sheet of desktop Groovy (buddy-native.png).
  $env:GROOVY_BUDDY_SHEET = (Resolve-Path $OutDir).Path
  $proc = Start-Process -FilePath $Exe -PassThru
  Remove-Item Env:GROOVY_SLEEP_TEST; Remove-Item Env:GROOVY_SETTINGS_DEMO -ErrorAction SilentlyContinue; Remove-Item Env:GROOVY_BUDDY_SHEET -ErrorAction SilentlyContinue
  $desktopRows = @()
  $on = Wait-Log "native island: on" 40
  Write-Host "native island on: $on"
  $parts = @("home", "chat", "approval", "shortcut: island", "shortcut: chat", "shortcut: alert", "shortcut: mute", "shortcut: unmute", "tray: open", "open view: chat", "reminder", "look at the screen", "mail", "task card", "wake call", "wake: listen", "wake: ask", "wake: cancelled", "desktop: out", "desktop: poke", "desktop: dizzy", "desktop: dressed", "desktop: grown", "buddy sheet", "desktop: home", "open-wardrobe", "studio", "studio: file", "studio: edit", "studio: find", "studio: ai", "studio: apply", "studio: new project", "clipboard card", "spotify card", "mail card", "discord card", "creative card", "overview card", "service card", "recap", "recap share", "music page", "island", "general", "sounds", "about", "speaking", "listening", "brains", "permissions", "skills", "memory", "system", "wardrobe", "accounts", "reminders", "browser", "dictation", "snippets", "styles", "notes", "insights", "shortcuts", "speechsetup", "fish audio", "local models", "memory edit", "agents by skills", "pairing", "quick", "quick-brains")
  foreach ($part in $parts) {
    Stage "before $part"
    $seen = Wait-Log "native tour: $part" 40
    Stage "after $part"
    if (-not $seen) { Write-Host "tour: '$part' not seen in 40 s" }
    if ($part -eq "buddy sheet") {
      $sheet = Join-Path $OutDir "buddy-native.png"
      $desktopRows += "| buddy sheet (native half) | $(if (Test-Path $sheet) { 'buddy-native.png' } else { 'not written' }) | |"
    }
    if ($part -eq "recap share") {
      # The native share picture, copied next to the other shots.
      $pic = Get-ChildItem -Path ([Environment]::GetFolderPath("MyPictures")), (Join-Path $env:USERPROFILE "Downloads") -Filter "Groovy weekly recap*.png" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
      if ($pic) { Copy-Item $pic.FullName (Join-Path $OutDir "recap-share.png"); $desktopRows += "| recap share picture | $($pic.Name) | $([math]::Round($pic.Length / 1KB)) KB |" }
      else { $desktopRows += "| recap share picture | not found | |" }
    }
    if ($part -like "studio*") {
      Start-Sleep -Milliseconds 600
      $name = "studio-" + (($part -replace "studio: ", "") -replace "[^a-z]+", "-") + ".png"
      $where = Shot-Settings $name
      $line = @(Select-String -Path $log -SimpleMatch "native tour: $part" -ErrorAction SilentlyContinue | Select-Object -Last 1 | ForEach-Object { $_.Line })
      $desktopRows += "| $part | $name ($where) | $line |"
    }
    if ($part -like "desktop: *") {
      $name = "desktop-" + ($part -replace "desktop: ", "") + ".png"
      $where = Shot-Desktop $name
      $mb = [math]::Round((Get-Process -Id $proc.Id -ErrorAction SilentlyContinue).PrivateMemorySize64 / 1MB, 1)
      $desktopRows += "| $part | $where | $mb MB (groovy.exe) |"
    }
  }

  # The masked RichEdit: Dictation's Deepgram key, clicked where the screen reader says it is.
  Stage "secret"
  $secretRow = "not run"
  if (Wait-Log "native tour: secret ready" 30) {
    Start-Sleep -Milliseconds 800
    $h = [TourWin]::FindClass("GroovyNativeSettings", [System.IntPtr]::Zero)
    $field = $null
    if ($h -ne [System.IntPtr]::Zero) {
      $el = [System.Windows.Automation.AutomationElement]::FromHandle($h)
      $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::IsPasswordProperty, $true)
      $field = $el.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $cond)
    }
    if ($null -eq $field) {
      $secretRow = "the masked field was not found by UI Automation"
    } else {
      # Clicked until Groovy says typing began in that field (up to three times).
      $began = $false
      for ($try = 0; $try -lt 3 -and -not $began; $try++) {
        $b = $field.Current.BoundingRectangle
        [System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point ([int]($b.X + $b.Width / 2)), ([int]($b.Y + $b.Height / 2))
        Start-Sleep -Milliseconds 300
        [TourWin]::mouse_event(0x0002, 0, 0, 0, [System.UIntPtr]::Zero)
        [TourWin]::mouse_event(0x0004, 0, 0, 0, [System.UIntPtr]::Zero)
        # Groovy's log hides what follows "secret:" ([hidden]), so only the prefix is looked for.
        $began = Wait-Log "native settings: typing in secret:" 3
      }
      Start-Sleep -Milliseconds 500
      $focusClass = try { [System.Windows.Automation.AutomationElement]::FocusedElement.Current.ClassName } catch { "?" }
      # A made-up key, new each run: it must be kept and logged nowhere.
      $key = "ci-test-" + [guid]::NewGuid().ToString("N").Substring(0, 16)
      [System.Windows.Forms.SendKeys]::SendWait($key)
      Start-Sleep -Milliseconds 300
      [System.Windows.Forms.SendKeys]::SendWait("{ENTER}")
      $stored = Wait-Log "native settings: deepgram-api-key stored (read back: true)" 15
      $kept = Wait-Log "native tour: secret kept: true" 50
      $removed = Wait-Log "native tour: secret removed: true" 10
      Start-Sleep -Seconds 1
      $leaked = @(Get-ChildItem -Path $local, $roaming -Recurse -File -Include *.log, *.txt, *.json -ErrorAction SilentlyContinue | Select-String -SimpleMatch $key -ErrorAction SilentlyContinue).Count
      $secretRow = "the click began typing: $began (keyboard on: $focusClass); typed into the masked RichEdit: stored and read back from the store: $stored; kept: $kept; removed after: $removed; found in Groovy's logs or files: $leaked time(s)"
    }
  } else {
    $secretRow = "the tour never reached the key field"
  }
  Stage "end"
  Wait-Log "native tour: done" 30 | Out-Null
  Start-Sleep -Seconds 2
  Stop-Groovy

  $seenLines = @()
  if (Test-Path $seenFile) { $seenLines = @(Get-Content $seenFile) }
  $why = @()
  if (Test-Path $log) { $why = @(Select-String -Path $log -Pattern "webview: |island: waking|native home: opens the web|opens the web Settings" | ForEach-Object { $_.Line }) }
  $result = if ($seenLines.Count -eq 0) { "no WebView2 process started" } else { "$($seenLines.Count) WebView2 process(es) started" }
  $md = @("| Stage 6 prep: a native tour | |", "|---|---|", "| WebView2 during the tour | $result |", "| masked key | $secretRow |")
  foreach ($l in $seenLines) { $md += "| started | $l |" }
  # Each part of the tour: whether a WebView2 process started while it ran (stage 6, items 1-4).
  $md += ""
  $md += "| part | WebView2 started |"
  $md += "|---|---|"
  foreach ($part in $parts) {
    $n = @($seenLines | Where-Object { $_ -like "*during 'before $part'*" -or $_ -like "*during 'after $part'*" }).Count
    $reached = (Count-Log "native tour: $part") -ge 1
    $md += "| $part | $(if (-not $reached) { 'not reached' } elseif ($n -eq 0) { 'no' } else { "yes ($n)" }) |"
  }
  foreach ($l in $why) { $md += "| Groovy's reason | $l |" }
  # Groovy on the desktop (stage 6, item 2): where his native window was, and Groovy's private memory then.
  $md += ""
  $md += "| Groovy on the desktop | window | memory |"
  $md += "|---|---|---|"
  $md += $desktopRows
  if (Test-Path $log) { $md += @(Select-String -Path $log -Pattern "desktop Groovy:" | Select-Object -First 24 | ForEach-Object { "| log | $($_.Line) | |" }) }
  $md | Set-Content -Path (Join-Path $OutDir "stage6-tour.md") -Encoding utf8
  $md | ForEach-Object { Write-Host $_ }
  if (Test-Path $log) { Select-String -Path $log -Pattern "native tour|native settings: .* stored|native settings: typing in" | Select-Object -First 50 | ForEach-Object { "log: " + $_.Line } | Write-Host }
  if ($FailOnWebView -and $seenLines.Count -gt 0) { $exitCode = 1 }
}
catch {
  Write-Host "the tour stopped: $($_.Exception.Message)"
}
finally {
  if ($null -ne $watcher) { Stop-Job $watcher -ErrorAction SilentlyContinue; Remove-Job $watcher -Force -ErrorAction SilentlyContinue }
  Stop-Groovy
  if ($had) { Move-Item $backup $settings -Force } else { Remove-Item $settings -Force -ErrorAction SilentlyContinue }
  Remove-Item $stageFile, $seenFile -Force -ErrorAction SilentlyContinue
}
exit $exitCode
