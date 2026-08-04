<#
  Shared window discovery for the UI harness. Dot-source this.

  WHY THIS EXISTS — a real finding, not defensive coding:

  The obvious approach, `(Get-Process -Id $pid).MainWindowHandle`, CANNOT SEE
  the windows this harness most needs to inspect. .NET only reports a "main
  window" for an ordinary top-level window; a WS_EX_TOOLWINDOW window — one
  deliberately hidden from the taskbar and Alt-Tab — returns 0.

  That is precisely Quarry's F24 tray-only mode and its F23 pinned HUD. So a
  MainWindowHandle-based harness would silently report "no such window" for
  every window whose behaviour we actually care about, and every assertion
  about it would fail as a false negative.

  EnumWindows sees them all.
#>

Add-Type @'
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public class WinFind {
  public delegate bool EnumProc(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr p);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  // CharSet.Unicode required — see the note in probe.ps1. Without it every
  // window title is truncated to its first character.
  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  public static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint cmd);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }

  public class Win {
    public IntPtr H; public uint Pid; public string Title;
    public bool Visible; public int W; public int Ht;
  }

  public static List<Win> All() {
    var list = new List<Win>();
    EnumWindows((h, p) => {
      uint pid; GetWindowThreadProcessId(h, out pid);
      // DO NOT skip owned windows. It is tempting — owned windows are usually
      // tooltips and dropdowns — but "hidden from the taskbar" is IMPLEMENTED
      // as an owned window: WinForms' ShowInTaskbar=false gives the form a
      // hidden owner, and Win32 apps do the same trick. Filtering on GW_OWNER
      // therefore discards precisely the WS_EX_TOOLWINDOW panels this harness
      // exists to inspect, and reports "no such window" for them.
      // Ranking below separates the real UI from the noise instead.
      var sb = new StringBuilder(512);
      GetWindowTextW(h, sb, sb.Capacity);
      R r; GetWindowRect(h, out r);
      list.Add(new Win {
        H = h, Pid = pid, Title = sb.ToString(),
        Visible = IsWindowVisible(h),
        W = r.Rt - r.L, Ht = r.B - r.T
      });
      return true;
    }, IntPtr.Zero);
    return list;
  }
}
'@

<#
  Resolve a target spec to an HWND.
  $Spec may be a PID (all digits) or a substring of a window title / process name.
  Returns [IntPtr]::Zero when nothing matches.

  Ranking: visible windows first, then largest area. A process often owns
  several top-level windows (message-only helpers, splash windows); the biggest
  visible one is essentially always the real UI.
#>
function Find-TargetWindow([string]$Spec, [string]$RequireTitle, [switch]$AllowHidden) {
  if (-not $Spec) { return [IntPtr]::Zero }
  $all = [WinFind]::All()

  $matches = @()
  if ($Spec -match '^\d+$') {
    $wantPid = [uint32]$Spec
    $matches = $all | Where-Object { $_.Pid -eq $wantPid }
  } else {
    $matches = $all | Where-Object { $_.Title -and $_.Title -like "*$Spec*" }
    if (-not $matches) {
      $byProc = Get-Process -ErrorAction SilentlyContinue |
        Where-Object { $_.ProcessName -like "*$Spec*" } |
        Select-Object -ExpandProperty Id
      if ($byProc) { $matches = $all | Where-Object { $byProc -contains [int]$_.Pid } }
    }
  }

  # Disambiguate when a process owns several windows. Quarry is the motivating
  # case: it owns a 16x16 tray window that is VISIBLE and a 396x769 panel that
  # is deliberately HIDDEN at startup, so ranking-by-visible picks the tray and
  # every assertion then describes the wrong window — plausibly, and silently.
  if ($RequireTitle) {
    $matches = $matches | Where-Object { $_.Title -and $_.Title -like "*$RequireTitle*" }
  }
  # A hidden window is the normal state for a pre-warmed panel, so allow the
  # caller to say "size matters, visibility does not".
  if ($AllowHidden) {
    $best = $matches |
      Sort-Object -Property @{ Expression = { $_.W * $_.Ht }; Descending = $true } |
      Select-Object -First 1
    if ($best) { return $best.H }
    return [IntPtr]::Zero
  }

  # Rank: visible first, then titled, then largest. A process routinely owns
  # several top-level windows — hidden message-only helpers, a splash window —
  # and picking the wrong one yields assertions that look meaningful but
  # describe something the user never sees.
  $best = $matches |
    Sort-Object -Property @{ Expression = { $_.Visible }; Descending = $true },
                          @{ Expression = { [bool]$_.Title }; Descending = $true },
                          @{ Expression = { $_.W * $_.Ht }; Descending = $true } |
    Select-Object -First 1

  if ($best) { return $best.H }
  return [IntPtr]::Zero
}
