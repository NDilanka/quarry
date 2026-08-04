<#
.SYNOPSIS
  Capture a PNG of the whole screen or a single window.

.DESCRIPTION
  Half of Quarry's UI verification harness. Screenshots answer "does it LOOK
  right"; probe.ps1 answers "does it BEHAVE right". Both are needed — the
  properties that matter most here (always-on-top, non-activating, hidden from
  Alt-Tab) are invisible in a screenshot of the app by itself, which is why a
  full-screen capture that includes the app BEHIND the focused window is often
  the more informative image.

.PARAMETER Out
  Output PNG path. Parent directories are created.

.PARAMETER Window
  Capture only this window. Accepts a window-title substring or a PID.
  Omit to capture the entire virtual screen (all monitors).

.PARAMETER DelayMs
  Wait before capturing, to let animations settle. Default 250.

.EXAMPLE
  ./shot.ps1 -Out shots/panel.png -Window Quarry
  ./shot.ps1 -Out shots/desktop.png
#>
param(
  [Parameter(Mandatory = $true)][string]$Out,
  [string]$Window,
  # Same disambiguation probe.ps1 has. Without these, capturing "Quarry" by PID
  # returns its 16x16 tray icon rather than the panel, because the panel is
  # hidden by design and the ranking prefers visible windows.
  [string]$RequireTitle,
  [switch]$AllowHidden,
  [int]$DelayMs = 250
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms

Add-Type @'
using System;
using System.Runtime.InteropServices;
public class Win32Shot {
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [StructLayout(LayoutKind.Sequential)]
  public struct RECT { public int Left, Top, Right, Bottom; }
}
'@

# Without this, captures on a scaled display come back cropped or blurred.
[void][Win32Shot]::SetProcessDPIAware()
Start-Sleep -Milliseconds $DelayMs

if ($Window) {
  # EnumWindows, not MainWindowHandle — see _winfind.ps1.
  . (Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) '_winfind.ps1')
  $h = Find-TargetWindow -Spec $Window -RequireTitle $RequireTitle -AllowHidden:$AllowHidden
  if ($h -eq [IntPtr]::Zero) { Write-Error "no window matching '$Window'"; exit 2 }

  $r = New-Object Win32Shot+RECT
  if (-not [Win32Shot]::GetWindowRect($h, [ref]$r)) {
    Write-Error "GetWindowRect failed"; exit 3
  }
  $x = $r.Left; $y = $r.Top
  $w = $r.Right - $r.Left; $h = $r.Bottom - $r.Top
} else {
  $vs = [System.Windows.Forms.SystemInformation]::VirtualScreen
  $x = $vs.X; $y = $vs.Y; $w = $vs.Width; $h = $vs.Height
}

if ($w -le 0 -or $h -le 0) { Write-Error "degenerate capture size ${w}x${h}"; exit 4 }

$dir = Split-Path -Parent $Out
if ($dir -and -not (Test-Path $dir)) { New-Item -ItemType Directory -Force -Path $dir | Out-Null }

$bmp = New-Object System.Drawing.Bitmap $w, $h
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($x, $y, 0, 0, $bmp.Size)
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose()

[pscustomobject]@{ path = $Out; width = $w; height = $h; x = $x; y = $y } |
  ConvertTo-Json -Compress
