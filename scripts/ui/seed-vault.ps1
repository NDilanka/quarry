<#
.SYNOPSIS
  Write a set of realistic notes straight into a vault folder, so the UI can be
  verified against real content rather than an empty state.

.DESCRIPTION
  Quarry treats the markdown files as the source of truth and rebuilds its index
  from them, so seeding by writing files is not a shortcut around the app — it
  is the same path a synced folder takes when another device's notes arrive.
  That makes this both a fixture and a genuine test of reconcile.

.PARAMETER Vault  Vault directory. Created if absent.
.PARAMETER Count  Extra filler notes on top of the handcrafted ones. Default 0.
#>
param(
  [Parameter(Mandatory = $true)][string]$Vault,
  [int]$Count = 0
)

$ErrorActionPreference = 'Stop'
$notes = Join-Path $Vault 'notes'
New-Item -ItemType Directory -Force -Path $notes | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $Vault 'attachments') | Out-Null

# ULID-shaped ids: 26 chars of Crockford base32. Not real ULIDs — the app only
# requires the id be stable and unique, and reconcile reads whatever is on disk.
$alphabet = '0123456789ABCDEFGHJKMNPQRSTVWXYZ'.ToCharArray()
function New-Id {
  -join (1..26 | ForEach-Object { $alphabet[(Get-Random -Maximum $alphabet.Length)] })
}

$seed = @(
  @{ s='inbox';   t=@('prompt','rust');  p=$true;  d=$false; b="Write a Rust function that parses YAML frontmatter and returns the body separately. Must round-trip byte-identically. #prompt #rust" }
  @{ s='inbox';   t=@('claude');         p=$false; d=$false; b="Ask about the tradeoff between FTS5 and a vector index for a 10k note vault. #claude" }
  @{ s='inbox';   t=@('followup');       p=$false; d=$true;  b="Follow up on the reconcile benchmark once the batching change lands. #followup" }
  @{ s='prompts'; t=@('prompt');         p=$true;  d=$false; b="You are a careful reviewer. Read the diff and list only defects that would change behaviour, with a concrete failing input for each. #prompt" }
  @{ s='prompts'; t=@('prompt','ui');    p=$false; d=$false; b="Rewrite this component so every colour comes from a CSS variable and no dark: variant remains. #prompt #ui" }
  @{ s='reading'; t=@('link');           p=$false; d=$false; b="SQLite WAL and cloud sync folders: why the -wal file must never be separated from the db. https://www.sqlite.org/wal.html #link" }
  @{ s='reading'; t=@('link','rust');    p=$false; d=$false; b="windows-rs 0.61 moved BOOL into windows::core. Worth remembering next time a HWND will not unify. #link #rust" }
)

$i = 0
foreach ($n in $seed) {
  $i++
  $stamp = (Get-Date).ToUniversalTime().AddMinutes(-$i * 7)
  $iso = $stamp.ToString('yyyy-MM-ddTHH:mm:ssZ')
  $fileStamp = $stamp.ToString('yyyy-MM-ddTHHmmssZ')
  $slug = ($n.b -replace '[^A-Za-z0-9]+', '-').ToLower().Trim('-')
  if ($slug.Length -gt 40) { $slug = $slug.Substring(0, 40).Trim('-') }
  $hex = '{0:x4}' -f (Get-Random -Maximum 65536)
  $tags = if ($n.t.Count) { '[' + ($n.t -join ', ') + ']' } else { '[]' }

  $content = @"
---
id: $(New-Id)
created: $iso
updated: $iso
section: $($n.s)
tags: $tags
pinned: $($n.p.ToString().ToLower())
done: $($n.d.ToString().ToLower())
order: $((($i) * 1024).ToString('0.0'))
kind: note
attachments: []
---
$($n.b)
"@
  $path = Join-Path $notes "$fileStamp-$hex-$slug.md"
  [System.IO.File]::WriteAllText($path, ($content -replace "`r`n", "`n"), (New-Object System.Text.UTF8Encoding $false))
}

for ($j = 1; $j -le $Count; $j++) {
  $stamp = (Get-Date).ToUniversalTime().AddMinutes(-1000 - $j)
  $iso = $stamp.ToString('yyyy-MM-ddTHH:mm:ssZ')
  $fileStamp = $stamp.ToString('yyyy-MM-ddTHHmmssZ')
  $hex = '{0:x4}' -f (Get-Random -Maximum 65536)
  $content = @"
---
id: $(New-Id)
created: $iso
updated: $iso
section: inbox
tags: [bulk]
pinned: false
done: false
order: $((($j + 100) * 1024).ToString('0.0'))
kind: note
attachments: []
---
Filler note $j for list performance checks. #bulk
"@
  $path = Join-Path $notes "$fileStamp-$hex-filler-$j.md"
  [System.IO.File]::WriteAllText($path, ($content -replace "`r`n", "`n"), (New-Object System.Text.UTF8Encoding $false))
}

[pscustomobject]@{
  vault    = $Vault
  seeded   = $seed.Count
  filler   = $Count
  total_md = (Get-ChildItem $notes -Filter *.md).Count
} | ConvertTo-Json -Compress
