# SPDX-License-Identifier: GPL-3.0-or-later
# Checks Rust source files for the project SPDX header and OpenRGB port attribution.

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$expectedHeader = '// SPDX-License-Identifier: GPL-3.0-or-later'
$portLinePattern = '^\s*//\s*Ported from OpenRGB:\s+\S+\s+@\s+[0-9a-fA-F]{40}\s+\(upstream GPL-2\.0-or-later\)\s*$'

$files = [System.Collections.Generic.List[System.IO.FileInfo]]::new()

$cratesDir = Join-Path $repoRoot 'crates'
if (Test-Path -LiteralPath $cratesDir) {
    foreach ($f in @(Get-ChildItem -LiteralPath $cratesDir -Filter '*.rs' -Recurse -File)) {
        if ($f.FullName -notmatch '[/\\]target[/\\]') {
            $files.Add($f)
        }
    }
}

$rootBuildRs = Join-Path $repoRoot 'build.rs'
if (Test-Path -LiteralPath $rootBuildRs) {
    $files.Add((Get-Item -LiteralPath $rootBuildRs))
}

$sortedFiles = @($files | Sort-Object -Property FullName -Unique)
$failures = [System.Collections.Generic.List[string]]::new()

foreach ($file in $sortedFiles) {
    $relPath = $file.FullName.Substring($repoRoot.Length).TrimStart('\', '/') -replace '\\', '/'
    $lines = [System.IO.File]::ReadAllLines($file.FullName)

    if ($lines.Length -eq 0 -or $lines[0] -cne $expectedHeader) {
        $failures.Add("${relPath}: first line must be '$expectedHeader'")
    }

    for ($i = 0; $i -lt $lines.Length; $i++) {
        if ($lines[$i] -match 'Ported from OpenRGB:') {
            if ($lines[$i] -cnotmatch $portLinePattern) {
                $lineNum = $i + 1
                $failures.Add("${relPath}:${lineNum}: invalid OpenRGB port line (expected '// Ported from OpenRGB: <path> @ <40-hex-commit> (upstream GPL-2.0-or-later)')")
            }
        }
    }
}

if ($failures.Count -gt 0) {
    foreach ($msg in $failures) {
        [Console]::Error.WriteLine($msg)
    }
    [Console]::Error.WriteLine("SPDX check failed with $($failures.Count) error(s) across $($sortedFiles.Count) file(s).")
    exit 1
}

Write-Output "SPDX check passed ($($sortedFiles.Count) files)."
exit 0
