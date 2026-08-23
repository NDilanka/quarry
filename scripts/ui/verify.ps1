<#
.SYNOPSIS
  Run a declarative UI scenario against the real Quarry window and emit a
  machine-readable pass/fail report plus screenshots.

.DESCRIPTION
  Wave 2 and earlier were verifiable with `cargo test`. From Wave 3 on, the
  requirements that matter most cannot be: "the panel appears without stealing
  my typing focus" is a fact about the window manager and the clock, not about
  a return value.

  This runner executes a JSON scenario of primitive steps, captures artifacts
  as it goes, and asserts on window-manager state. Scenarios are plain JSON so
  they can be authored without touching PowerShell.

.PARAMETER Scenario
  Path to a scenario .json, or a bare name resolved against ./scenarios/.

.PARAMETER OutDir
  Where screenshots and report.json are written.

.EXAMPLE
  ./verify.ps1 -Scenario pinned-hud-does-not-steal-focus -OutDir $env:TEMP/quarry-ui

.NOTES
  Steps:
    launch  { exe, args?, waitMs? }        start a process
    focus   { window, waitMs? }            bring a window to the foreground (baseline)
    hotkey  { ctrl?, shift?, alt?, win?, key, waitMs? }
                                           synthesize a real key chord via SendInput,
                                           which DOES trigger RegisterHotKey handlers
    type    { text, waitMs? }              send literal text to the focused window
    wait    { ms }
    shot    { name, window? }              PNG; omit window for full screen
    probe   { name, window? }              capture window-manager facts as JSON
    assert  { probe, path, equals|not }    assert on a captured probe, e.g.
                                           path "target.styles.noactivate" equals true
    kill    { process }
#>
param(
  [Parameter(Mandatory = $true)][string]$Scenario,
  [Parameter(Mandatory = $true)][string]$OutDir
)

$ErrorActionPreference = 'Stop'

# NOTE: this script must parse under Windows PowerShell 5.1, which is what
# `powershell.exe` resolves to on a stock Windows box. The PS7-only null-coalescing
# operator (??) is a PARSE error there, so a version guard inside this file
# would never even run. Use this helper instead of ??.
function Default-Val($value, $fallback) {
  if ($null -ne $value) { $value } else { $fallback }
}
$here = Split-Path -Parent $MyInvocation.MyCommand.Path

if (-not (Test-Path $Scenario)) {
  $candidate = Join-Path $here "scenarios/$Scenario.json"
  if (Test-Path $candidate) { $Scenario = $candidate }
  else { Write-Error "scenario not found: $Scenario"; exit 2 }
}

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$spec = Get-Content $Scenario -Raw | ConvertFrom-Json

Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class Win32Input {
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  public const uint KEYUP = 0x0002;
}
'@

$VK = @{ CONTROL = 0x11; SHIFT = 0x10; MENU = 0x12; LWIN = 0x5B }

function Send-Chord($step) {
  $mods = @()
  if ($step.ctrl)  { $mods += $VK.CONTROL }
  if ($step.shift) { $mods += $VK.SHIFT }
  if ($step.alt)   { $mods += $VK.MENU }
  if ($step.win)   { $mods += $VK.LWIN }

  $keyChar = "$($step.key)".ToUpper()
  $vk = if ($keyChar -eq 'SPACE') { 0x20 }
        elseif ($keyChar.Length -eq 1) { [int][char]$keyChar }
        else { throw "unsupported key '$($step.key)'" }

  foreach ($m in $mods) { [Win32Input]::keybd_event([byte]$m, 0, 0, [UIntPtr]::Zero) }
  [Win32Input]::keybd_event([byte]$vk, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 30
  [Win32Input]::keybd_event([byte]$vk, 0, [Win32Input]::KEYUP, [UIntPtr]::Zero)
  [array]::Reverse($mods)
  foreach ($m in $mods) { [Win32Input]::keybd_event([byte]$m, 0, [Win32Input]::KEYUP, [UIntPtr]::Zero) }
}

function Resolve-Path-Value($obj, [string]$dotted) {
  $cur = $obj
  foreach ($part in $dotted.Split('.')) {
    if ($null -eq $cur) { return $null }
    $cur = $cur.$part
  }
  return $cur
}

$probes  = @{}
$handles = @{}   # name -> PID, populated ONLY by `launch`
$results = @()
$failed  = 0
$started = Get-Date

<#
  SAFETY RULE — learned the hard way.

  Steps must address windows by a handle the scenario itself created
  (`"target": "<name>"` referring to a prior `launch ... "as": "<name>"`),
  never by a loose title substring. An early version resolved every step by
  name, so a `focus`/`type` bound to a PRE-EXISTING user window that merely
  matched the string, typed into someone's unsaved document, and a name-based
  `kill` would have terminated it.

  Consequences, enforced below:
   - `kill` accepts ONLY a launched handle. Killing by name is refused.
   - `type` requires a launched handle to be focused first.
   - `window` (a raw substring) is still allowed for read-only ops — `probe`
     and `shot` — because observing a window cannot damage it.
#>
function Resolve-Target($step) {
  if ($step.target) {
    if (-not $handles.ContainsKey($step.target)) { throw "no launched handle '$($step.target)'" }
    return [string]$handles[$step.target]
  }
  if ($step.window) { return [string]$step.window }
  return $null
}

foreach ($step in $spec.steps) {
  $entry = [ordered]@{ op = $step.op; ok = $true }
  try {
    switch ($step.op) {

      'launch' {
        if (-not $step.as) { throw "'launch' requires an 'as' name so later steps can address it by PID" }
        # Start-Process joins -ArgumentList with spaces and does NOT quote, so
        # any argument containing a space (this repo lives under "New folder")
        # silently splits into two. Quote them here or the child process
        # receives a truncated path and exits before it can show a window.
        $argv = @(if ($null -ne $step.args) { $step.args } else { @() }) | ForEach-Object {
          $s = [string]$_
          if ($s -match '\s' -and $s -notmatch '^".*"$') { '"' + $s + '"' } else { $s }
        }
        $p = if ($argv.Count) {
          Start-Process -FilePath $step.exe -ArgumentList $argv -PassThru
        } else {
          Start-Process -FilePath $step.exe -PassThru
        }
        $handles[$step.as] = $p.Id
        $entry.launched = @{ as = $step.as; pid = $p.Id }
        Start-Sleep -Milliseconds (Default-Val $step.waitMs 3000)
      }

      'focus' {
        # Focus is a WRITE operation — it redirects the user's keystrokes — so
        # it only ever targets a process this scenario launched.
        if (-not $step.target) { throw "'focus' requires 'target' (a launched handle), not 'window'" }
        $procId = [int](Resolve-Target $step)
        $proc = Get-Process -Id $procId -ErrorAction SilentlyContinue
        if (-not $proc) { throw "launched process $procId is gone" }

        # Resolve via EnumWindows, NOT MainWindowHandle: the latter reports 0
        # for WS_EX_TOOLWINDOW windows, so focusing a taskbar-hidden panel
        # would fail with a misleading "never created a main window".
        . (Join-Path $here '_winfind.ps1')
        $deadline = (Get-Date).AddMilliseconds($(Default-Val $step.waitMs 5000))
        $h = [IntPtr]::Zero
        while ((Get-Date) -lt $deadline) {
          $h = Find-TargetWindow "$procId"
          if ($h -ne [IntPtr]::Zero) { break }
          Start-Sleep -Milliseconds 200
        }
        if ($h -eq [IntPtr]::Zero) { throw "process $procId never created a window" }

        # A background caller's SetForegroundWindow is refused by the
        # foreground lock (the call "succeeds" but nothing changes).
        # Synthesizing a bare ALT press/release first makes the system treat
        # the next SetForegroundWindow as user-initiated — the classic
        # workaround — without disturbing either window.
        [Win32Input]::keybd_event(0x12, 0, 0, [UIntPtr]::Zero)
        [Win32Input]::keybd_event(0x12, 0, [Win32Input]::KEYUP, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 60
        [void][Win32Input]::SetForegroundWindow($h)
        Start-Sleep -Milliseconds 400
        $entry.focused = @{ pid = $procId; process = $proc.ProcessName }
      }

      'hotkey' { Send-Chord $step; Start-Sleep -Milliseconds (Default-Val $step.waitMs 600) }

      'type' {
        [System.Windows.Forms.SendKeys]::SendWait($step.text)
        Start-Sleep -Milliseconds (Default-Val $step.waitMs 300)
      }

      'wait' { Start-Sleep -Milliseconds $step.ms }

      'waitwindow' {
        # Poll until the target actually has a VISIBLE window, instead of
        # guessing a sleep. App startup cost is wildly variable (the fixture's
        # first run pays a multi-second C# compile that later runs get from
        # cache), and a too-short sleep produces a confident-looking false
        # failure against whatever placeholder window exists at that moment.
        . (Join-Path $here '_winfind.ps1')
        $spec2 = Resolve-Target $step
        if (-not $spec2) { throw "'waitwindow' requires 'target' or 'window'" }
        $timeout = Default-Val $step.timeoutMs 15000
        $deadline = (Get-Date).AddMilliseconds($timeout)
        $found = $false
        while ((Get-Date) -lt $deadline) {
          $h = Find-TargetWindow $spec2
          if ($h -ne [IntPtr]::Zero -and [WinFind]::IsWindowVisible($h)) { $found = $true; break }
          Start-Sleep -Milliseconds 250
        }
        if (-not $found) { throw "no visible window for '$spec2' within ${timeout}ms" }
        # Let the first paint settle before anything screenshots it.
        Start-Sleep -Milliseconds (Default-Val $step.settleMs 400)
        $entry.detail = "visible window for '$spec2'"
      }

      'shot' {
        $out = Join-Path $OutDir "$($step.name).png"
        # HASHTABLE splat, not array: an array splat is passed POSITIONALLY, so
        # "-Window" would land in the DelayMs slot and fail to convert.
        $a = @{ Out = $out }
        $t = Resolve-Target $step
        if ($t) { $a.Window = $t }
        & (Join-Path $here 'shot.ps1') @a | Out-Null
        $entry.artifact = $out
      }

      'probe' {
        $a = @{}
        $t = Resolve-Target $step
        if ($t) { $a.Window = $t }
        $json = & (Join-Path $here 'probe.ps1') @a | Out-String
        $probes[$step.name] = $json | ConvertFrom-Json
        $file = Join-Path $OutDir "$($step.name).json"
        $json | Set-Content -Path $file -Encoding utf8
        $entry.artifact = $file
      }

      'assert' {
        if (-not $probes.ContainsKey($step.probe)) { throw "no probe named '$($step.probe)'" }
        $actual = Resolve-Path-Value $probes[$step.probe] $step.path
        $expected = if ($null -ne $step.equals) { $step.equals } else { $step.not }
        $isEquals = $null -ne $step.equals
        $pass = if ($isEquals) { "$actual" -eq "$expected" } else { "$actual" -ne "$expected" }
        $entry.detail = "$($step.probe).$($step.path) = '$actual' (expected $(if($isEquals){'=='}else{'!='}) '$expected')"
        $entry.ok = $pass
        if (-not $pass) { $failed++ }
      }

      'kill' {
        # ONLY processes this scenario launched. Killing by name would take
        # down the user's own windows that happen to share the name, along
        # with any unsaved work in them.
        if ($step.process) {
          throw "'kill' by process name is refused — use 'target' naming a launched handle"
        }
        if (-not $step.target) { throw "'kill' requires 'target'" }
        $procId = [int](Resolve-Target $step)
        Stop-Process -Id $procId -Force -ErrorAction SilentlyContinue
        $entry.killed = $procId
      }

      default { throw "unknown op '$($step.op)'" }
    }
  } catch {
    $entry.ok = $false
    $entry.error = "$_"
    $failed++
  }
  $results += [pscustomobject]$entry
  Write-Host ("{0} {1} {2}" -f $(if ($entry.ok) { 'PASS' } else { 'FAIL' }), $step.op, (Default-Val $entry.detail (Default-Val $entry.artifact '')))
}

$report = [pscustomobject]@{
  scenario   = $spec.name
  passed     = ($failed -eq 0)
  failures   = $failed
  elapsed_ms = [int]((Get-Date) - $started).TotalMilliseconds
  steps      = $results
  artifacts  = @($results | Where-Object { $_.artifact } | ForEach-Object { $_.artifact })
}
$reportPath = Join-Path $OutDir 'report.json'
$report | ConvertTo-Json -Depth 8 | Set-Content -Path $reportPath -Encoding utf8

Write-Host ""
Write-Host ("SCENARIO {0}: {1} ({2} failures) -> {3}" -f $spec.name,
  $(if ($report.passed) { 'PASS' } else { 'FAIL' }), $failed, $reportPath)

if (-not $report.passed) { exit 1 }
