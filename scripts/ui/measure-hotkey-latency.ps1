<#
.SYNOPSIS
  Measure hotkey -> panel-ready latency for the running Quarry app.

.DESCRIPTION
  Plan risk R1: if the panel cannot go from hotkey to accepting keystrokes in
  under ~100 ms, the product's core promise fails, because that latency IS the
  product. Published Tauri benchmarks measure PROCESS COLD START, which is the
  wrong metric for an app whose window is deliberately pre-warmed and hidden.

  This measures the real path:
      t0  synthesize the global hotkey chord
      ... poll in a tight loop (no sleep, ~sub-millisecond granularity)
      t1  the panel window is BOTH visible AND the foreground window

  "Visible and foreground" is the honest proxy for "the user can type": the
  editor autofocuses on window focus, so keystrokes land once the window owns
  the foreground. It is a slight OVER-estimate of readiness, not an under-one,
  which is the right direction for a gate.

  Between iterations the panel is hidden again with ShowWindow(SW_HIDE) so each
  run measures a fresh show rather than a no-op on an already-visible window.

.PARAMETER Iterations
  How many samples. Default 10. The first is reported separately because it
  pays one-time webview warm-up that later shows do not.
#>
param(
  [int]$Iterations = 10
)

$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
. (Join-Path $here '_winfind.ps1')

Add-Type @'
using System;
using System.Runtime.InteropServices;
public class Lat {
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  public const uint KEYUP = 0x0002;
  public const int SW_HIDE = 0;
}
'@

$app = Get-Process -Name 'quarry-desktop' -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $app) { Write-Error 'quarry-desktop is not running'; exit 2 }

$panel = Find-TargetWindow -Spec "$($app.Id)" -RequireTitle 'Quarry' -AllowHidden
if ($panel -eq [IntPtr]::Zero) { Write-Error 'panel window not found'; exit 3 }
Write-Host "panel hwnd=$panel pid=$($app.Id)"

# toggle_panel = Ctrl+Shift+Space (config.rs default).
#
# Measure THIS, not the capture hotkey. Capture must synthesize Ctrl+C to the
# app holding the user's selection BEFORE focus moves, so COPY_SETTLE_MS plus a
# clipboard round-trip sit inescapably in its path — measuring it would be
# measuring the clipboard, not the window.
function Send-TogglePanelHotkey {
  [Lat]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero)          # Ctrl
  [Lat]::keybd_event(0x10, 0, 0, [UIntPtr]::Zero)          # Shift
  [Lat]::keybd_event(0x20, 0, 0, [UIntPtr]::Zero)          # Space
  [Lat]::keybd_event(0x20, 0, [Lat]::KEYUP, [UIntPtr]::Zero)
  [Lat]::keybd_event(0x10, 0, [Lat]::KEYUP, [UIntPtr]::Zero)
  [Lat]::keybd_event(0x11, 0, [Lat]::KEYUP, [UIntPtr]::Zero)
}

$samples = @()
for ($i = 1; $i -le $Iterations; $i++) {
  # Hide through the APP's own toggle, never ShowWindow(SW_HIDE) from outside:
  # hiding it behind Tauri's back desynchronizes its cached visibility, its
  # next show() silently no-ops, and every later sample times out. That is a
  # measurement artefact that looks exactly like an app hang.
  if ([Lat]::IsWindowVisible($panel)) {
    Send-TogglePanelHotkey
    $t = [System.Diagnostics.Stopwatch]::StartNew()
    while ([Lat]::IsWindowVisible($panel) -and $t.ElapsedMilliseconds -lt 2000) { }
  }
  Start-Sleep -Milliseconds 350

  $sw = [System.Diagnostics.Stopwatch]::StartNew()
  Send-TogglePanelHotkey

  $ready = $false
  while ($sw.ElapsedMilliseconds -lt 3000) {
    if ([Lat]::IsWindowVisible($panel) -and ([Lat]::GetForegroundWindow() -eq $panel)) {
      $ready = $true; break
    }
  }
  $sw.Stop()

  if ($ready) {
    $samples += [double]$sw.Elapsed.TotalMilliseconds
    Write-Host ("  sample {0,2}: {1,7:N1} ms" -f $i, $sw.Elapsed.TotalMilliseconds)
  } else {
    Write-Host ("  sample {0,2}: TIMEOUT (>3000 ms)" -f $i)
  }
}

if ($samples.Count -eq 0) { Write-Error 'no successful samples'; exit 4 }

$sorted = $samples | Sort-Object
$median = if ($sorted.Count % 2) { $sorted[[int]($sorted.Count / 2)] }
          else { ($sorted[$sorted.Count / 2 - 1] + $sorted[$sorted.Count / 2]) / 2 }

# The first sample pays one-time webview warm-up; report it apart from the rest
# so a single outlier neither hides a regression nor fakes one.
$rest = if ($samples.Count -gt 1) { $samples[1..($samples.Count - 1)] } else { $samples }
$restSorted = $rest | Sort-Object
$restMedian = if ($restSorted.Count % 2) { $restSorted[[int]($restSorted.Count / 2)] }
              else { ($restSorted[$restSorted.Count / 2 - 1] + $restSorted[$restSorted.Count / 2]) / 2 }

[pscustomobject]@{
  samples          = $samples.Count
  first_ms         = [math]::Round($samples[0], 1)
  median_ms        = [math]::Round($median, 1)
  median_warm_ms   = [math]::Round($restMedian, 1)
  min_ms           = [math]::Round(($samples | Measure-Object -Minimum).Minimum, 1)
  max_ms           = [math]::Round(($samples | Measure-Object -Maximum).Maximum, 1)
  gate_ms          = 100
  passes_warm_gate = ($restMedian -lt 100)
} | ConvertTo-Json -Compress
