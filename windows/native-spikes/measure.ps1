# Measures one native-UI spike the way docs/GROOVY_SPEC.md section 8 counts
# Groovy (Task Manager's private working set, summed over the process and its
# children, e.g. WebView2's), then drives it like a user: click the input,
# type (Latin, emoji, Arabic, Hindi through SendInput's Unicode path), send,
# scroll the log down and up. Then the typing tests (docs/plan/RUST_UI_MIGRATION.md):
# arrow keys, selection, paste, Windows IME composition (Microsoft IME
# Japanese and Microsoft Pinyin, installed on the runner here) and the emoji
# panel (Win+.), each checked from the text the spike wrote after its send
# (SPIKE_STATS `typed`). Report only: it never fails a build.
#
#   ./measure.ps1 -Exe spike.exe -Label "win32-d2d" -Out rows.md -Shots shots

param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [Parameter(Mandatory = $true)][string]$Label,
  [string]$Out = "rows.md",
  [string]$Shots = "shots"
)

$ErrorActionPreference = "Continue"
New-Item -ItemType Directory -Force -Path $Shots | Out-Null
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @"
using System; using System.Runtime.InteropServices;
public static class Inj {
  [StructLayout(LayoutKind.Sequential)] public struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Sequential)] public struct KEYBDINPUT { public ushort vk, scan; public uint flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Explicit)] public struct INPUT { [FieldOffset(0)] public uint type; [FieldOffset(8)] public MOUSEINPUT mi; [FieldOffset(8)] public KEYBDINPUT ki; }
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern uint SendInput(uint n, INPUT[] i, int size);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(IntPtr c, string t);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  static void Send(INPUT i) { SendInput(1, new[] { i }, Marshal.SizeOf(typeof(INPUT))); }
  public static void Click() {
    var i = new INPUT { type = 0 }; i.mi.dwFlags = 2; Send(i); i.mi.dwFlags = 4; Send(i);
  }
  public static void Wheel(int d) { var i = new INPUT { type = 0 }; i.mi.dwFlags = 0x800; i.mi.mouseData = (uint)d; Send(i); }
  public static void Char(char c) {
    var i = new INPUT { type = 1 }; i.ki.scan = c; i.ki.flags = 4; Send(i); i.ki.flags = 6; Send(i);
  }
  public static void Key(ushort vk) { var i = new INPUT { type = 1 }; i.ki.vk = vk; Send(i); i.ki.flags = 2; Send(i); }
  [DllImport("user32.dll")] static extern uint MapVirtualKeyW(uint c, uint t);
  // A real key (scan code + extended flag for arrows, Home, End), down or up.
  public static void KeyEx(ushort vk, bool down) {
    bool ext = vk == 0x25 || vk == 0x26 || vk == 0x27 || vk == 0x28 || vk == 0x24 || vk == 0x23 || vk == 0x2E || vk == 0x5B;
    var i = new INPUT { type = 1 }; i.ki.vk = vk; i.ki.scan = (ushort)MapVirtualKeyW(vk, 0);
    i.ki.flags = (uint)((ext ? 1 : 0) | (down ? 0 : 2)); Send(i);
  }
  public static void Tap(ushort vk) { KeyEx(vk, true); KeyEx(vk, false); }
  public static void Combo(ushort mod1, ushort mod2, ushort vk) {
    if (mod1 != 0) KeyEx(mod1, true); if (mod2 != 0) KeyEx(mod2, true); Tap(vk);
    if (mod2 != 0) KeyEx(mod2, false); if (mod1 != 0) KeyEx(mod1, false);
  }
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr LoadKeyboardLayoutW(string id, uint flags);
  [DllImport("input.dll", CharSet = CharSet.Unicode)] public static extern bool InstallLayoutOrTip(string profile, uint flags);
}
"@

function Get-Tree([int]$root) {
  $all = Get-CimInstance Win32_Process -ErrorAction SilentlyContinue
  $ids = @($root); $frontier = @($root)
  while ($frontier.Count -gt 0) {
    $next = @($all | Where-Object { $frontier -contains $_.ParentProcessId -and $ids -notcontains $_.ProcessId } | ForEach-Object { [int]$_.ProcessId })
    $ids += $next; $frontier = $next
  }
  return $ids
}
function Get-Private([int]$root) {
  $ids = Get-Tree $root
  $perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -ErrorAction SilentlyContinue | Where-Object { $ids -contains [int]$_.IDProcess }
  return [math]::Round((($perf | Measure-Object -Property WorkingSetPrivate -Sum).Sum) / 1MB, 1), $ids.Count
}
function Get-Cpu([int]$root) {
  $s = 0.0
  foreach ($id in (Get-Tree $root)) { $p = Get-Process -Id $id -ErrorAction SilentlyContinue; if ($p) { $s += $p.TotalProcessorTime.TotalSeconds } }
  return $s
}
function Shot([string]$name) {
  $r = New-Object Inj+RECT
  [Inj]::GetWindowRect($script:hwnd, [ref]$r) | Out-Null
  $x = $r.L - 40; $y = $r.T - 40; $w = ($r.R - $r.L) + 80; $h = ($r.B - $r.T) + 80
  $bmp = New-Object System.Drawing.Bitmap $w, $h
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($x, $y, 0, 0, $bmp.Size)
  $bmp.Save((Join-Path $Shots "$Label-$name.png"), [System.Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $bmp.Dispose()
}

$size = [math]::Round((Get-Item $Exe).Length / 1MB, 2)
$stats = Join-Path (Resolve-Path $Shots) "$Label-stats.txt"
$env:SPIKE_STATS = $stats
$errFile = Join-Path (Resolve-Path $Shots) "$Label-stderr.txt"
$proc = Start-Process -FilePath $Exe -PassThru -RedirectStandardError $errFile
Start-Sleep -Seconds 30
$proc.Refresh()
if ($proc.HasExited) {
  Write-Host "$Label exited within 30 s (code $($proc.ExitCode))"
  Get-Content $errFile -ErrorAction SilentlyContinue | Select-Object -First 20 | ForEach-Object { Write-Host "  stderr: $_" }
  "| $Label | $size | exited at start (code $($proc.ExitCode)) | | | | | | | |" | Out-File -Append -Encoding utf8 $Out
  return
}
$idle, $nproc = Get-Private $proc.Id
$c0 = Get-Cpu $proc.Id; $t0 = Get-Date
Start-Sleep -Seconds 20
$idleCpu = [math]::Round(100.0 * ((Get-Cpu $proc.Id) - $c0) / (((Get-Date) - $t0).TotalSeconds * [Environment]::ProcessorCount), 2)

$script:hwnd = [Inj]::FindWindowW([IntPtr]::Zero, "Groovy spike")
$r = New-Object Inj+RECT
[Inj]::GetWindowRect($script:hwnd, [ref]$r) | Out-Null
$wpx = $r.R - $r.L; $hpx = $r.B - $r.T
Write-Host "$Label window $($r.L),$($r.T) $($wpx)x$($hpx) hwnd $($script:hwnd)"
Shot "idle"

# Click the input pill (36 of 600 DIPs above the bottom, 40 % across), type, send, type more.
$c1 = Get-Cpu $proc.Id
[Inj]::SetForegroundWindow($script:hwnd) | Out-Null
[Inj]::SetCursorPos($r.L + [int]($wpx * 0.4), $r.B - [int]($hpx * 36 / 600)) | Out-Null
[Inj]::Click(); Start-Sleep -Milliseconds 300
$text = "Hi Groovy " + [char]::ConvertFromUtf32(0x1F600) + " " + [string]::new([char[]](0x0645,0x0631,0x062D,0x0628,0x0627)) + " " + [string]::new([char[]](0x0928,0x092E,0x0938,0x094D,0x0924,0x0947))
foreach ($ch in $text.ToCharArray()) { [Inj]::Char($ch); Start-Sleep -Milliseconds 30 }
[Inj]::Key(0x0D); Start-Sleep -Milliseconds 200
foreach ($ch in "typing again".ToCharArray()) { [Inj]::Char($ch); Start-Sleep -Milliseconds 30 }
Start-Sleep -Milliseconds 300
$typing, $null = Get-Private $proc.Id
Shot "typed"
[Inj]::Key(0x0D); Start-Sleep -Milliseconds 300

# ── Typing tests: each one types, sends, and reads back what the spike sent. ──
function Read-Typed { if (Test-Path $stats) { foreach ($l in Get-Content $stats -Encoding utf8) { if ($l.StartsWith("typed=")) { return $l.Substring(6) } } }; return "" }
function Type-Text([string]$t) { foreach ($ch in $t.ToCharArray()) { [Inj]::Char($ch); Start-Sleep -Milliseconds 30 } }
function Sent([scriptblock]$act) {
  $before = Read-Typed
  [Inj]::SetForegroundWindow($script:hwnd) | Out-Null
  & $act
  [Inj]::Tap(0x0D); Start-Sleep -Milliseconds 500
  $after = Read-Typed
  if ($after.Length -ge $before.Length -and $after.StartsWith($before)) { return $after.Substring($before.Length) } else { return "?" }
}
function Verdict([string]$name, [string]$got, [bool]$ok) { $v = if ($ok) { "ok" } else { "FAIL" }; Write-Host "typing test $name : $v (got '$got')"; return $v }
$hasJa = { param($t) $t -match '[\u3040-\u30ff\u4e00-\u9fff]' }
$hasHan = { param($t) $t -match '[\u4e00-\u9fff]' }

$tests = [ordered]@{}
$got = Sent { Type-Text "ac"; [Inj]::Tap(0x25); Type-Text "b"; [Inj]::Tap(0x23); Type-Text "d" }
$tests["arrows"] = Verdict "arrows (ac, Left, b, End, d)" $got ($got -eq "abcd")
$got = Sent { Type-Text "hello world"; [Inj]::Combo(0x11, 0x10, 0x25); Type-Text "there" }
$tests["selection"] = Verdict "selection (Ctrl+Shift+Left replaces a word)" $got ($got -eq "hello there")
$got = Sent { Type-Text "xy"; [Inj]::Tap(0x24); [Inj]::Combo(0x10, 0, 0x23); [Inj]::Tap(0x2E); Type-Text "z" }
$tests["select+delete"] = Verdict "select all of the line (Home, Shift+End, Delete)" $got ($got -eq "z")
$clip = "pasted " + [string]::new([char[]](0x65E5,0x672C,0x8A9E)) + " " + [char]::ConvertFromUtf32(0x1F389)
Set-Clipboard -Value $clip
$got = Sent { [Inj]::Combo(0x11, 0, 0x56) }
$tests["paste"] = Verdict "paste (Ctrl+V)" $got ($got -eq $clip)

# IME: install Microsoft IME (Japanese) and Microsoft Pinyin for this user, switch the spike's window to each.
$jaTip = "0411:{03B5835F-F03C-411B-9CE2-AA23E1171E36}{A76C93D9-5523-4E90-AAFA-4DB112F9AC76}"
$zhTip = "0804:{81D4E9C9-1D3B-41BC-9E6C-4B40BF79E35E}{FA550B04-5AD7-411F-A5AC-CA038EC515D7}"
function Use-Layout([string]$klid) {
  $hkl = [Inj]::LoadKeyboardLayoutW($klid, 1)
  [Inj]::SetForegroundWindow($script:hwnd) | Out-Null
  [Inj]::PostMessageW($script:hwnd, 0x0050, [IntPtr]0, $hkl) | Out-Null  # WM_INPUTLANGCHANGEREQUEST
  Start-Sleep -Milliseconds 800
}
function Type-Keys([string]$t) { foreach ($ch in $t.ToUpper().ToCharArray()) { [Inj]::Tap([uint16][char]$ch); Start-Sleep -Milliseconds 40 } }
foreach ($ime in @(@{ name = "IME ja"; tip = $jaTip; klid = "00000411"; keys = "nihongo"; ok = $hasJa; toggle = 0x19 },
                   @{ name = "IME zh"; tip = $zhTip; klid = "00000804"; keys = "nihao"; ok = $hasHan; toggle = 0x10 })) {
  $installed = $false
  try { $installed = [Inj]::InstallLayoutOrTip($ime.tip, 0) } catch { Write-Host "InstallLayoutOrTip: $_" }
  Write-Host "$($ime.name): profile installed = $installed"
  Use-Layout $ime.klid
  # Compose, convert (Space), commit (Enter); Sent's own Enter sends.
  $got = Sent { Type-Keys $ime.keys; Start-Sleep -Milliseconds 400; [Inj]::Tap(0x20); Start-Sleep -Milliseconds 600; Shot ("ime-" + $ime.klid); [Inj]::Tap(0x0D); Start-Sleep -Milliseconds 300 }
  if (-not (& $ime.ok $got)) {
    # The IME may have started in direct (Latin) input: toggle it on and try once more.
    Write-Host "$($ime.name): first try gave '$got', toggling the IME on"
    $got = Sent { [Inj]::Tap($ime.toggle); Start-Sleep -Milliseconds 400; Type-Keys $ime.keys; Start-Sleep -Milliseconds 400; [Inj]::Tap(0x20); Start-Sleep -Milliseconds 600; Shot ("ime2-" + $ime.klid); [Inj]::Tap(0x0D); Start-Sleep -Milliseconds 300 }
  }
  $tests[$ime.name] = Verdict "$($ime.name) composition ($($ime.keys))" $got ([bool](& $ime.ok $got))
}
Use-Layout "00000409"

# Emoji panel (Win+.): Enter picks the highlighted emoji; then focus back and send.
$got = Sent { [Inj]::Combo(0x5B, 0, 0xBE); Start-Sleep -Milliseconds 2500; Shot "emoji-panel"; [Inj]::Tap(0x0D); Start-Sleep -Milliseconds 800; [Inj]::SetForegroundWindow($script:hwnd) | Out-Null; Start-Sleep -Milliseconds 300 }
$tests["emoji panel"] = Verdict "emoji panel (Win+.)" $got ($got -match '[\uD800-\uDBFF]|[\u2600-\u27BF]')
$typingRow = "| $Label | " + (($tests.Values) -join " | ") + " |"
$typingRow | Out-File -Append -Encoding utf8 (Join-Path (Split-Path $Out) "typing.md")

# Scroll: 30 notches up, 30 down, over the middle of the log.
[Inj]::SetCursorPos($r.L + [int]($wpx / 2), $r.T + [int]($hpx / 2)) | Out-Null
for ($i = 0; $i -lt 30; $i++) { [Inj]::Wheel(120); Start-Sleep -Milliseconds 30 }
Start-Sleep -Milliseconds 300
Shot "scrolled"
for ($i = 0; $i -lt 30; $i++) { [Inj]::Wheel(-120); Start-Sleep -Milliseconds 30 }
Start-Sleep -Milliseconds 500
$scroll, $null = Get-Private $proc.Id
$activeCpuMs = [math]::Round(1000 * ((Get-Cpu $proc.Id) - $c1), 0)
$peakWs = [math]::Round((Get-Process -Id $proc.Id).PeakWorkingSet64 / 1MB, 1)

# Rest again, then Escape: the spike writes its stats and exits.
Start-Sleep -Seconds 10
$after, $null = Get-Private $proc.Id
[Inj]::SetForegroundWindow($script:hwnd) | Out-Null
[Inj]::Key(0x1B)
Start-Sleep -Seconds 4
foreach ($id in (Get-Tree $proc.Id | Sort-Object -Descending)) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }

$s = @{}
if (Test-Path $stats) { Get-Content $stats -Encoding utf8 | ForEach-Object { $k, $v = $_ -split "=", 2; $s[$k] = $v } }
$gotText = if ($s["typed"]) { $s["typed"].StartsWith($text + "typing again") } else { "no stats" }
$frames = if ($s["frames"]) { "$($s['frames']) / $($s['frame_ms_p50']) / $($s['frame_ms_p95']) / $($s['frame_ms_max'])" } else { "n/a" }
$row = "| $Label | $size | $idle ($nproc proc) | $idleCpu | $typing | $scroll | $after | $peakWs | $activeCpuMs | $frames | $gotText |"
Write-Host $row
Write-Host "typed back: $($s['typed'])"
$row | Out-File -Append -Encoding utf8 $Out
