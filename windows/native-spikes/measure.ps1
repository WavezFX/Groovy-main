# Measures one native-UI spike the way docs/GROOVY_SPEC.md section 8 counts
# Groovy (Task Manager's private working set, summed over the process and its
# children, e.g. WebView2's), then drives it like a user: click the input,
# type (Latin, emoji, Arabic, Hindi through SendInput's Unicode path), send,
# scroll the log down and up. Report only: it never fails a build.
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
$gotText = if ($s["typed"]) { ($s["typed"] -eq ($text + "typing again")) } else { "no stats" }
$frames = if ($s["frames"]) { "$($s['frames']) / $($s['frame_ms_p50']) / $($s['frame_ms_p95']) / $($s['frame_ms_max'])" } else { "n/a" }
$row = "| $Label | $size | $idle ($nproc proc) | $idleCpu | $typing | $scroll | $after | $peakWs | $activeCpuMs | $frames | $gotText |"
Write-Host $row
Write-Host "typed back: $($s['typed'])"
$row | Out-File -Append -Encoding utf8 $Out
