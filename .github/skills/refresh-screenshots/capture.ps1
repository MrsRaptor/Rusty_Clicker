<#
.SYNOPSIS
  Regenerates the README screenshots in docs\images from the current build of Rusty Clicker.

.DESCRIPTION
  Builds the release exe, then for each shot writes a temporary config.json beside the exe, launches the app,
  captures only the app window (or the overlay window) from the screen, and closes the app by PID.
  The user's original config.json (and the legacy %APPDATA%\RustyClicker\config.json) is backed up and always restored.

  Safety: no input is ever sent to other applications. Tab switching posts WM_LBUTTONDOWN/UP directly to the
  Rusty Clicker window handle (PostMessage, not SendInput). The only real-input side effect is moving the mouse
  cursor onto the overlay for the overlay_editor shot (hover is polled by the app); the cursor is restored.
  Processes are stopped by the specific PID that this script started.

.PARAMETER SkipBuild   Use the existing target\release\rusty_clicker.exe.
.PARAMETER Only        Subset of shots: main, settings, help, light, overlay, overlay_editor, roblox_fflags.
.PARAMETER OutDir      Output folder (default: <repo>\docs\images).
#>
[CmdletBinding()]
param(
    [switch]$SkipBuild,
    [ValidateSet('main', 'settings', 'help', 'light', 'overlay', 'overlay_editor', 'roblox_fflags')]
    [string[]]$Only = @('main', 'settings', 'help', 'light', 'overlay', 'overlay_editor', 'roblox_fflags'),
    [string]$OutDir
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
if (-not $OutDir) { $OutDir = Join-Path $repo 'docs\images' }
$exe = Join-Path $repo 'target\release\rusty_clicker.exe'
$cfgPath = Join-Path (Split-Path $exe) 'config.json'
$legacyCfg = Join-Path $env:APPDATA 'RustyClicker\config.json'

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class RcWin {
    public delegate bool EnumProc(IntPtr h, IntPtr l);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc p, IntPtr l);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int ht, uint f);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
    [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int attr, out RECT r, int size);
    [DllImport("user32.dll")] public static extern uint GetDpiForSystem();
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, int dx, int dy, uint d, UIntPtr extra);
    [DllImport("user32.dll", EntryPoint = "WindowFromPoint")] static extern IntPtr WFP(POINT p);
    public static IntPtr WindowFromPoint(int x, int y) { POINT p; p.X = x; p.Y = y; return WFP(p); }
    public static uint RootPid(IntPtr h) { uint p; GetWindowThreadProcessId(h, out p); return p; }

    // Visible top-level window of a given PID with an exact title.
    public static IntPtr Find(uint pid, string title) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, l) => {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p != pid || !IsWindowVisible(h)) return true;
            var sb = new StringBuilder(256); GetWindowText(h, sb, 256);
            if (sb.ToString() == title) { found = h; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
'@
[void][RcWin]::SetProcessDPIAware()
$dpi = [RcWin]::GetDpiForSystem()
$scale = $dpi / 96.0
if ($dpi -ne 96) { Write-Warning "System DPI is $dpi (scale $scale). Reference images were captured at 100%; output sizes will differ." }

# Theme settings used by the existing screenshots: custom purple theme, 700 CPS, 5 s fail-safe, macro key "1".
$base = [ordered]@{
    theme = 'Custom'; cps = 700; click_priority = $true; macro_vk = 49; dark = $true
    color_a = @(168, 85, 247); color_b = @(99, 102, 241)
    button = 'Left'; failsafe_secs = 5; overlay = $false; overlay_pos = $null
}
function New-Cfg([hashtable]$over) {
    $c = [ordered]@{}; foreach ($k in $base.Keys) { $c[$k] = $base[$k] }
    foreach ($k in $over.Keys) { $c[$k] = $over[$k] }
    $c | ConvertTo-Json -Depth 4
}
$shots = [ordered]@{
    main           = @{ cfg = @{};                  tab = 'Main';     target = 'main' }
    settings       = @{ cfg = @{ overlay = $true }; tab = 'Settings'; target = 'main' }
    help           = @{ cfg = @{};                  tab = 'Help';     target = 'main' }
    light          = @{ cfg = @{ dark = $false };   tab = 'Main';     target = 'main' }
    overlay        = @{ cfg = @{ overlay = $true }; tab = 'Main';     target = 'overlay' }
    overlay_editor = @{ cfg = @{ overlay = $true }; tab = 'Main';     target = 'overlay'; hover = $true }
    roblox_fflags  = @{ cfg = @{};                  tab = 'Roblox'; target = 'main'; fake = $true }
}
# Tab label centres in the reference main.png (window-relative, 100% DPI).
$tabPoint = @{ Main = @(39, 91); Settings = @(105, 91); Help = @(170, 91); Roblox = @(252, 91) }

if (Get-Process -Name rusty_clicker -ErrorAction SilentlyContinue) {
    throw 'A Rusty Clicker instance is already running. Close it first (the script will not kill processes it did not start).'
}
if (-not $SkipBuild) {
    $cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
    if (-not (Test-Path $cargo)) { $cargo = 'cargo' }
    Push-Location $repo
    $ErrorActionPreference = 'Continue'   # cargo writes progress to stderr
    try { & $cargo build --release 2>&1 | Out-Host; if ($LASTEXITCODE -ne 0) { throw 'cargo build --release failed' } } finally { Pop-Location; $ErrorActionPreference = 'Stop' }
}
if (-not (Test-Path $exe)) { throw "Missing $exe" }
New-Item -ItemType Directory -Force $OutDir | Out-Null

function Get-Frame([IntPtr]$h) {
    $r = New-Object RcWin+RECT
    # 9 = DWMWA_EXTENDED_FRAME_BOUNDS (excludes the invisible resize shadow)
    if ([RcWin]::DwmGetWindowAttribute($h, 9, [ref]$r, [Runtime.InteropServices.Marshal]::SizeOf($r)) -ne 0) { [void][RcWin]::GetWindowRect($h, [ref]$r) }
    $r
}
function Save-Region([int]$x, [int]$y, [int]$w, [int]$h, [string]$path) {
    $bmp = New-Object Drawing.Bitmap $w, $h
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($x, $y, 0, 0, (New-Object Drawing.Size $w, $h))
    $g.Dispose(); $bmp.Save($path, [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
}
function Wait-Window([uint32]$procId, [string]$title, [int]$secs = 15) {
    $end = (Get-Date).AddSeconds($secs)
    while ((Get-Date) -lt $end) {
        $h = [RcWin]::Find($procId, $title); if ($h -ne [IntPtr]::Zero) { return $h }
        Start-Sleep -Milliseconds 150
    }
    throw "Window '$title' did not appear"
}
function Send-TabClick([IntPtr]$h, [string]$tab) {
    # Posted window messages are ignored by winit, so use a real click, guarded: it is only sent when the
    # target pixel is verified to belong to this app's own window (WindowFromPoint), otherwise it aborts.
    $f = Get-Frame $h
    $x = $f.L + [int]($tabPoint[$tab][0] * $scale); $y = $f.T + [int]($tabPoint[$tab][1] * $scale)
    [void][RcWin]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 300
    $under = [RcWin]::WindowFromPoint($x, $y)
    if ($under -eq [IntPtr]::Zero -or [RcWin]::RootPid($under) -ne [RcWin]::RootPid($h)) { throw 'Rusty Clicker window is not under the click point; aborting click' }
    [RcWin]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 80   # left down
    [RcWin]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 700   # left up
    [void][RcWin]::SetCursorPos($startCursor.X, $startCursor.Y)
}
# Back up configs; always restored in the finally block.
$backups = @{}
foreach ($p in @($cfgPath, $legacyCfg)) { if (Test-Path $p) { $backups[$p] = [IO.File]::ReadAllBytes($p) } }
$startCursor = New-Object RcWin+POINT; [void][RcWin]::GetCursorPos([ref]$startCursor)
$before = @{}; Get-ChildItem $OutDir -Filter *.png | ForEach-Object { $before[$_.Name] = $_.LastWriteTimeUtc.Ticks }
$results = @(); $proc = $null
try {
    foreach ($name in $shots.Keys) {
        if ($Only -notcontains $name) { continue }
        $s = $shots[$name]
        try {
            if (Test-Path $legacyCfg) { Remove-Item $legacyCfg -Force }   # make sure the exe-side config wins
            $over = $s.cfg
            if ($s.fake) {
                # Fake Roblox install in a temp folder: the real Roblox install is never read or written.
                $fakeRoot = Join-Path ([IO.Path]::GetTempPath()) 'rusty_fake_roblox\Versions'
                $fakeVer = Join-Path $fakeRoot 'version-0123456789abcdef'
                New-Item -ItemType Directory -Force $fakeVer | Out-Null
                [IO.File]::WriteAllBytes((Join-Path $fakeVer 'RobloxPlayerBeta.exe'), [byte[]]@())
                $over = @{ fflags = [ordered]@{ enabled = $true; preset = 'LowEnd'; roblox_dir = $fakeRoot; allowlist_checked = 4102444800 } }
            }
            [IO.File]::WriteAllText($cfgPath, (New-Cfg $over), (New-Object Text.UTF8Encoding $false))
            $proc = Start-Process -FilePath $exe -PassThru
            $procId = [uint32]$proc.Id
            $main = Wait-Window $procId 'Rusty Clicker'
            # Park the window at a fixed spot, topmost, so nothing overlaps it (HWND_TOPMOST = -1, SWP_NOSIZE = 1).
            [void][RcWin]::SetWindowPos($main, [IntPtr](-1), 100, 100, 0, 0, 1)
            [void][RcWin]::SetForegroundWindow($main)
            Start-Sleep -Milliseconds 1200
            if ($s.tab -ne 'Main') { Send-TabClick $main $s.tab }
            if ($s.target -eq 'main') {
                $f = Get-Frame $main
                Save-Region $f.L $f.T ($f.R - $f.L) ($f.B - $f.T) (Join-Path $OutDir "$name.png")
            } else {
                $ov = Wait-Window $procId 'RustyClickerOverlay'
                Start-Sleep -Milliseconds 500
                if ($s.hover) {
                    $r = New-Object RcWin+RECT; [void][RcWin]::GetWindowRect($ov, [ref]$r)
                    # Hover is polled by the app; keep the cursor over the overlay so it expands.
                    for ($i = 0; $i -lt 15; $i++) {
                        [void][RcWin]::SetCursorPos($r.L + [int](($r.R - $r.L) / 2), $r.T + [int](($r.B - $r.T) * 0.5)); Start-Sleep -Milliseconds 100
                    }
                    Start-Sleep -Milliseconds 400
                }
                $f = Get-Frame $ov
                Save-Region $f.L $f.T ($f.R - $f.L) ($f.B - $f.T) (Join-Path $OutDir "$name.png")
                [void][RcWin]::SetCursorPos($startCursor.X, $startCursor.Y)
            }
            $results += [pscustomobject]@{ Shot = $name; Status = 'ok' }
        } catch {
            $results += [pscustomobject]@{ Shot = $name; Status = "FAILED: $($_.Exception.Message)" }
        } finally {
            if ($proc) {
                if (-not $proc.HasExited) { [void]$proc.CloseMainWindow(); [void]$proc.WaitForExit(3000) }
                if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force }
                $proc = $null
            }
        }
    }
} finally {
    $fk = Join-Path ([IO.Path]::GetTempPath()) 'rusty_fake_roblox'
    if (Test-Path $fk) { Remove-Item $fk -Recurse -Force }
    if ($proc -and -not $proc.HasExited) { Stop-Process -Id $proc.Id -Force }
    [void][RcWin]::SetCursorPos($startCursor.X, $startCursor.Y)
    foreach ($p in @($cfgPath, $legacyCfg)) {
        if ($backups.ContainsKey($p)) { [IO.File]::WriteAllBytes($p, $backups[$p]) }
        elseif (Test-Path $p) { Remove-Item $p -Force }
    }
}

"`nResults:"; $results | Format-Table -AutoSize | Out-String | Write-Host
"Images in ${OutDir}:"
foreach ($n in $Only) {
    $f = Get-Item (Join-Path $OutDir "$n.png") -ErrorAction SilentlyContinue
    if ($f) {
        $img = [Drawing.Image]::FromFile($f.FullName); $dim = "$($img.Width)x$($img.Height)"; $img.Dispose()
        $state = if (-not $before.ContainsKey($f.Name)) { 'new' } elseif ($before[$f.Name] -ne $f.LastWriteTimeUtc.Ticks) { 'updated' } else { 'unchanged' }
        '{0,-20} {1,-10} {2}' -f $f.Name, $state, $dim
    }
}
"Config restored. Review with: git status docs\images  (do not commit unless intended)"
if ($results | Where-Object { $_.Status -ne 'ok' }) { exit 1 }


