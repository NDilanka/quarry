<#
.SYNOPSIS
  Report window-manager facts about a window as JSON, so UI behaviour can be
  asserted mechanically instead of eyeballed.

.DESCRIPTION
  The other half of Quarry's UI verification harness. Quarry's hardest
  requirements are properties of the WINDOW MANAGER, not of pixels:

    F23  always-on-top that never steals focus  -> WS_EX_NOACTIVATE + WS_EX_TOPMOST
    F24  hidden from Alt-Tab                    -> WS_EX_TOOLWINDOW
    R2   does Tauri's skip_taskbar actually work -> WS_EX_TOOLWINDOW again

  None of those are visible in a screenshot, and all of them are things the
  research flagged as broken-by-default in Tauri. This script reads them
  directly off the HWND so a test can assert on them.

.PARAMETER Window
  Window-title substring or PID. Omit to report only the foreground window.

.OUTPUTS
  JSON: { foreground: {...}, target: {...} | null }
  `target.styles` contains the extended-style booleans that matter.
#>
param(
  [string]$Window,
  # Disambiguate when the process owns several top-level windows.
  [string]$RequireTitle,
  # Consider hidden windows. Required for a pre-warmed panel, which is hidden
  # by design until the hotkey shows it.
  [switch]$AllowHidden
)

$ErrorActionPreference = 'Stop'

Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public class Win32Probe {
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  // CharSet.Unicode is REQUIRED. The default is Ansi, which makes the marshaller
  // hand a narrow buffer to a wide function: the UTF-16 text is read as ANSI and
  // truncates at the first embedded null, so every title silently becomes its
  // first character ("Quarry" -> "Q"). Assertions on titles then compare garbage.
  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  public static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern IntPtr GetWindowLongPtrW(IntPtr h, int idx);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [StructLayout(LayoutKind.Sequential)]
  public struct RECT { public int Left, Top, Right, Bottom; }

  public const int GWL_EXSTYLE = -20;
  public const int GWL_STYLE   = -16;

  public static string TitleOf(IntPtr h) {
    var sb = new StringBuilder(512);
    GetWindowTextW(h, sb, sb.Capacity);
    return sb.ToString();
  }
}
'@

# Extended window styles we care about, from winuser.h.
$WS_EX_TOPMOST    = 0x00000008
$WS_EX_TOOLWINDOW = 0x00000080
$WS_EX_NOACTIVATE = 0x08000000
$WS_EX_APPWINDOW  = 0x00040000
$WS_EX_LAYERED    = 0x00080000

function Get-WindowFacts([IntPtr]$h) {
  if ($h -eq [IntPtr]::Zero) { return $null }
  # NB: not $pid — that is a read-only PowerShell automatic variable.
  $procId = 0
  [void][Win32Probe]::GetWindowThreadProcessId($h, [ref]$procId)
  $proc = Get-Process -Id $procId -ErrorAction SilentlyContinue

  $ex = [int64][Win32Probe]::GetWindowLongPtrW($h, [Win32Probe]::GWL_EXSTYLE)
  $r = New-Object Win32Probe+RECT
  [void][Win32Probe]::GetWindowRect($h, [ref]$r)

  [pscustomobject]@{
    hwnd    = [int64]$h
    title   = [Win32Probe]::TitleOf($h)
    pid     = $procId
    process = if ($proc) { $proc.ProcessName } else { $null }
    visible = [Win32Probe]::IsWindowVisible($h)
    rect    = @{ x = $r.Left; y = $r.Top; w = $r.Right - $r.Left; h = $r.Bottom - $r.Top }
    exstyle_hex = ('0x{0:X8}' -f $ex)
    styles  = @{
      # F23: floats above everything
      topmost    = [bool]($ex -band $WS_EX_TOPMOST)
      # F23: can never take focus. THE property for pinned-HUD mode.
      noactivate = [bool]($ex -band $WS_EX_NOACTIVATE)
      # F24 / R2: hidden from Alt-Tab and the taskbar
      toolwindow = [bool]($ex -band $WS_EX_TOOLWINDOW)
      # Forces a taskbar button; the opposite of what F24 wants
      appwindow  = [bool]($ex -band $WS_EX_APPWINDOW)
      # Needed for per-window opacity (the pinned-HUD opacity slider)
      layered    = [bool]($ex -band $WS_EX_LAYERED)
    }
  }
}

$fg = Get-WindowFacts ([Win32Probe]::GetForegroundWindow())

$target = $null
if ($Window) {
  # Uses EnumWindows, NOT Process.MainWindowHandle — the latter returns 0 for
  # WS_EX_TOOLWINDOW windows, which is exactly Quarry's tray-only / pinned-HUD
  # mode. See _winfind.ps1 for the full explanation.
  . (Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) '_winfind.ps1')
  $h = Find-TargetWindow -Spec $Window -RequireTitle $RequireTitle -AllowHidden:$AllowHidden
  if ($h -ne [IntPtr]::Zero) { $target = Get-WindowFacts $h }
}

[pscustomobject]@{
  foreground = $fg
  target     = $target
  # True when the target is visible but is NOT the focused window — the exact
  # condition pinned-HUD mode must satisfy after the user clicks on it.
  target_visible_but_unfocused =
    ($null -ne $target) -and $target.visible -and ($target.hwnd -ne $fg.hwnd)
} | ConvertTo-Json -Depth 6
