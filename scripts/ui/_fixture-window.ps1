<#
.SYNOPSIS
  Show a window with deliberately-chosen extended styles, so the UI harness can
  be validated against a KNOWN-good subject.

.DESCRIPTION
  The harness's whole value rests on one claim: probe.ps1 can tell a topmost,
  non-activating, taskbar-hidden window apart from an ordinary one. Asserting
  that against a third-party app is unreliable — Windows 11 turned out to route
  both Notepad and cmd.exe into other processes, so the launched PID owned no
  window at all.

  This fixture removes the ambiguity: we create the window, we set the exact
  ex-styles Quarry will need, and the self-test asserts the probe reads back
  precisely those flags. If this passes, a later failure against the real app is
  the app's fault, not the harness's.

.PARAMETER TopMost      Set WS_EX_TOPMOST     (F23 pinned HUD floats above all)
.PARAMETER ToolWindow   Set WS_EX_TOOLWINDOW  (F24 hidden from Alt-Tab)
.PARAMETER NoActivate   Set WS_EX_NOACTIVATE  (F23 can never take focus)
.PARAMETER Seconds      Auto-close after this long, so a crashed run cannot
                        strand a window on the user's desktop. Default 30.
#>
param(
  [switch]$TopMost,
  [switch]$ToolWindow,
  [switch]$NoActivate,
  # Show a textbox pre-filled with this text, fully selected, so the capture
  # pipeline has a real selection to copy. Quarry captures the SELECTION rather
  # than clipboard history, so testing it needs a window that actually owns one
  # — and it must be a window WE created, never one of the user's.
  [string]$SelectedText,
  [int]$Seconds = 30
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing

Add-Type @'
using System;
using System.Windows.Forms;
public class FixtureForm : Form {
  public bool WantNoActivate;
  public bool WantToolWindow;
  protected override CreateParams CreateParams {
    get {
      var cp = base.CreateParams;
      if (WantNoActivate) cp.ExStyle |= 0x08000000; // WS_EX_NOACTIVATE
      if (WantToolWindow) cp.ExStyle |= 0x00000080; // WS_EX_TOOLWINDOW
      return cp;
    }
  }
  // Required for WS_EX_NOACTIVATE. Without it WinForms tries to activate the
  // form on show; that request is refused, and the form never becomes visible
  // at all — the window silently does not appear. This is the same trap the
  // real app will hit in pinned-HUD mode.
  protected override bool ShowWithoutActivation {
    get { return WantNoActivate; }
  }
}
'@ -ReferencedAssemblies System.Windows.Forms, System.Drawing

$f = New-Object FixtureForm
$f.WantNoActivate = [bool]$NoActivate
$f.WantToolWindow = [bool]$ToolWindow
$f.Text = 'QuarryUiFixture'
$f.Width = 420
$f.Height = 260
$f.StartPosition = 'CenterScreen'
$f.TopMost = [bool]$TopMost
$f.ShowInTaskbar = -not $ToolWindow
$f.BackColor = [System.Drawing.Color]::FromArgb(24, 24, 27)

$label = New-Object System.Windows.Forms.Label
$label.AutoSize = $false
$label.Dock = 'Fill'
$label.ForeColor = [System.Drawing.Color]::FromArgb(228, 228, 231)
$label.Font = New-Object System.Drawing.Font('Consolas', 11)
$label.TextAlign = 'MiddleCenter'
$label.Text = "Quarry UI harness fixture`n`ntopmost=$([bool]$TopMost)`ntoolwindow=$([bool]$ToolWindow)`nnoactivate=$([bool]$NoActivate)"
$f.Controls.Add($label)

if ($SelectedText) {
  $label.Dock = 'Top'
  $label.Height = 90
  $box = New-Object System.Windows.Forms.TextBox
  $box.Multiline = $true
  $box.Dock = 'Fill'
  $box.Text = $SelectedText
  $box.Font = New-Object System.Drawing.Font('Consolas', 11)
  $box.BackColor = [System.Drawing.Color]::FromArgb(39, 39, 42)
  $box.ForeColor = [System.Drawing.Color]::FromArgb(228, 228, 231)
  $f.Controls.Add($box)
  $box.BringToFront()
  # Select everything once the window is up, so a synthesized Ctrl+C copies it.
  $f.Add_Shown({ $box.Focus(); $box.SelectAll() })
}

# Self-destruct, so an aborted scenario never leaves this on screen.
$timer = New-Object System.Windows.Forms.Timer
$timer.Interval = $Seconds * 1000
$timer.Add_Tick({ $f.Close() })
$timer.Start()

# Show() + Application.Run(context), NOT ShowDialog(): a modal ShowDialog
# activates the form, which a WS_EX_NOACTIVATE window cannot satisfy, and the
# window then never appears.
$f.Show()
$ctx = New-Object System.Windows.Forms.ApplicationContext
$f.Add_FormClosed({ $ctx.ExitThread() })
[System.Windows.Forms.Application]::Run($ctx)
