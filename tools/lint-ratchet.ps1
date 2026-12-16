# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 The Orlum contributors
#
# Lint ratchet: counts the strict lints the codebase does not meet yet (per crate) and fails
# when any count rises above tools/lint-baseline.json. Counts may only go down; when they do,
# the baseline must be lowered in the same change (`-Update`), so a fix can never be undone
# silently later. See docs/linting.md.
#
#   pwsh tools/lint-ratchet.ps1            # check (CI)
#   pwsh tools/lint-ratchet.ps1 -Update    # write the lower counts after fixing violations
#   pwsh tools/lint-ratchet.ps1 -Show clippy::unwrap_used   # list the current sites of one lint

[CmdletBinding()]
param(
    [switch]$Update,
    # Accept higher counts when updating (only for a deliberate, reviewed exception).
    [switch]$AllowIncrease,
    [string]$Show
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$baselinePath = Join-Path $PSScriptRoot 'lint-baseline.json'
Set-Location $root

$baseline = Get-Content $baselinePath -Raw | ConvertFrom-Json -AsHashtable
$lints = @($baseline.lints.Keys | Sort-Object)
$clippyLints = @($lints | Where-Object { $_ -notlike 'ast-grep/*' })
$astGrepRules = @($lints | Where-Object { $_ -like 'ast-grep/*' } | ForEach-Object { $_.Substring(9) })

function Get-CrateName([string]$file) {
    $norm = $file -replace '\\', '/'
    if ($norm -match '(^|/)crates/([^/]+)/') { return $Matches[2] }
    return '(workspace)'
}

$counts = @{}
$sites = [System.Collections.Generic.List[string]]::new()
function Add-Hit([string]$lint, [string]$file, [int]$line, [int]$col) {
    $crate = Get-CrateName $file
    if (-not $counts.ContainsKey($lint)) { $counts[$lint] = @{} }
    $counts[$lint][$crate] = 1 + [int]($counts[$lint][$crate] ?? 0)
    $sites.Add("$lint`t$($file -replace '\\', '/'):${line}:$col")
}

# --- clippy / rustc lints -------------------------------------------------------------------
# The ratcheted lints are `allow` in Cargo.toml (so `-D warnings` stays green) and switched to
# `warn` here; flags after `--` come after Cargo's [lints] flags, so they win.
$flags = foreach ($l in $clippyLints) { '-W'; $l }
Write-Host "lint-ratchet: clippy with $($clippyLints.Count) ratcheted lints..."
$seen = [System.Collections.Generic.HashSet[string]]::new()
$wanted = [System.Collections.Generic.HashSet[string]]::new([string[]]$clippyLints)
& cargo clippy --workspace --all-targets --locked --message-format=json -- @flags 2>$null |
    ForEach-Object {
        if (-not $_.StartsWith('{"reason":"compiler-message"')) { return }
        $m = ($_ | ConvertFrom-Json).message
        $code = $m.code.code
        if (-not $code -or -not $wanted.Contains($code)) { return }
        $span = $m.spans | Where-Object is_primary | Select-Object -First 1
        if (-not $span) { return }
        # The lib and test targets compile the same file: count each site once.
        $key = "$code|$($span.file_name)|$($span.line_start)|$($span.column_start)"
        if ($seen.Add($key)) { Add-Hit $code $span.file_name $span.line_start $span.column_start }
    }
if ($LASTEXITCODE -ne 0) { Write-Error "cargo clippy failed (exit $LASTEXITCODE); run it directly to see why." }

# --- ast-grep warnings ----------------------------------------------------------------------
if ($astGrepRules.Count -gt 0) {
    if (-not (Get-Command ast-grep -ErrorAction SilentlyContinue)) {
        Write-Error 'ast-grep is not installed (npm i -g @ast-grep/cli, or cargo install ast-grep).'
    }
    Write-Host "lint-ratchet: ast-grep with $($astGrepRules.Count) ratcheted rules..."
    $json = & ast-grep scan --json=compact 2>$null
    foreach ($hit in ($json | ConvertFrom-Json)) {
        if ($astGrepRules -contains $hit.ruleId) {
            Add-Hit "ast-grep/$($hit.ruleId)" $hit.file ($hit.range.start.line + 1) ($hit.range.start.column + 1)
        }
    }
}

if ($Show) {
    $sites | Where-Object { $_.StartsWith("$Show`t") } | ForEach-Object { $_.Split("`t")[1] } | Sort-Object
    exit 0
}

# --- compare --------------------------------------------------------------------------------
$raised = @(); $lowered = @()
foreach ($lint in $lints) {
    $base = $baseline.lints[$lint]
    $now = $counts[$lint] ?? @{}
    $crates = @($base.Keys) + @($now.Keys) | Sort-Object -Unique
    foreach ($crate in $crates) {
        $b = [int]($base[$crate] ?? 0); $n = [int]($now[$crate] ?? 0)
        if ($n -gt $b) { $raised += "  $lint in ${crate}: $b -> $n" }
        elseif ($n -lt $b) { $lowered += "  $lint in ${crate}: $b -> $n" }
    }
}

$total = ($counts.Values | ForEach-Object { $_.Values } | Measure-Object -Sum).Sum
$baseTotal = ($baseline.lints.Values | ForEach-Object { $_.Values } | Measure-Object -Sum).Sum
Write-Host "lint-ratchet: $total ratcheted violations (baseline $baseTotal)."

if ($Update) {
    if ($raised.Count -gt 0 -and -not $AllowIncrease) {
        Write-Host 'Counts went UP; refusing to raise the baseline:' -ForegroundColor Red
        $raised | Write-Host
        Write-Host 'Fix the new violations (list them with -Show <lint>), or pass -AllowIncrease for a reviewed exception.'
        exit 1
    }
    $out = [ordered]@{ '$comment' = $baseline['$comment']; lints = [ordered]@{} }
    foreach ($lint in $lints) {
        $per = [ordered]@{}
        $now = $counts[$lint] ?? @{}
        foreach ($crate in ($now.Keys | Sort-Object)) { $per[$crate] = $now[$crate] }
        $out.lints[$lint] = $per
    }
    ($out | ConvertTo-Json -Depth 5) + "`n" | Set-Content -NoNewline -Encoding utf8NoBOM $baselinePath
    Write-Host "lint-ratchet: baseline written ($total)."
    exit 0
}

if ($raised.Count -gt 0) {
    Write-Host 'New lint violations (the ratchet only goes down):' -ForegroundColor Red
    $raised | Write-Host
    Write-Host 'List the sites with: pwsh tools/lint-ratchet.ps1 -Show <lint>'
    exit 1
}
if ($lowered.Count -gt 0) {
    Write-Host 'Violations were fixed - lower the baseline so they stay fixed:' -ForegroundColor Yellow
    $lowered | Write-Host
    Write-Host 'Run: pwsh tools/lint-ratchet.ps1 -Update   (and commit tools/lint-baseline.json)'
    exit 1
}
Write-Host 'lint-ratchet: ok.'
