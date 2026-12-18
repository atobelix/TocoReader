# TocoReader One-Click Windows Release Packager (Portable ZIP + Inno Setup Installer + SHA256SUMS)
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$Dist = Join-Path $Root "dist"

# Read version directly from Cargo.toml so packaging never drifts from crate metadata
$CargoToml = Get-Content (Join-Path $Root "Cargo.toml") -Raw
if ($CargoToml -match '(?m)^version\s*=\s*"([^"]+)"') {
    $Version = $Matches[1]
} else {
    $Version = "0.1.0"
}

Push-Location $Root
try {
    Write-Host "[1/5] Running full test suite..." -ForegroundColor Cyan
    cargo test
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed" }

    Write-Host "[2/5] Building optimized release binary (TocoReader v$Version)..." -ForegroundColor Cyan
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }

    New-Item -ItemType Directory -Force -Path $Dist | Out-Null

    Write-Host "[3/5] Packaging Windows x64 Portable ZIP..." -ForegroundColor Cyan
    $Stage = Join-Path $Dist "TocoReader-v$Version-windows-x64-portable"
    if (Test-Path $Stage) { Remove-Item -Recurse -Force $Stage }
    New-Item -ItemType Directory -Force -Path $Stage | Out-Null
    Copy-Item (Join-Path $Root "target\release\TocoReader.exe") $Stage
    Copy-Item (Join-Path $Root "assets\toco.ico") $Stage
    $CardDest = Join-Path $Stage "assets\card-studio"
    New-Item -ItemType Directory -Force -Path $CardDest | Out-Null
    Copy-Item (Join-Path $Root "assets\card-studio\pack.bin") $CardDest
    Copy-Item (Join-Path $Root "assets\card-studio\LICENSE-Huiwen.txt") $CardDest
    Copy-Item (Join-Path $Root "LICENSE") $Stage
    Copy-Item (Join-Path $Root "THIRD_PARTY_NOTICES.md") $Stage
    $ZipPath = Join-Path $Dist "TocoReader-v$Version-windows-x64-portable.zip"
    if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
    Compress-Archive -Path "$Stage\*" -DestinationPath $ZipPath -CompressionLevel Optimal
    for ($i = 0; $i -lt 10 -and (Test-Path $Stage); $i++) {
        try { Remove-Item -Recurse -Force $Stage -ErrorAction Stop } catch { Start-Sleep -Seconds 1 }
    }
    Write-Host "  -> Created $ZipPath" -ForegroundColor Green

    Write-Host "[4/5] Building Inno Setup Windows Installer (if ISCC.exe is installed)..." -ForegroundColor Cyan
    $IsccPath = $null
    $IsccCmd = Get-Command iscc.exe -ErrorAction SilentlyContinue
    if ($IsccCmd) {
        $IsccPath = $IsccCmd.Source
    } else {
        $Candidates = @(
            "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
            "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
            "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
        )
        $IsccPath = $Candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    }
    if ($IsccPath) {
        & $IsccPath "/DMyAppVersion=$Version" (Join-Path $PSScriptRoot "tocoreader.iss")
        if ($LASTEXITCODE -ne 0) { throw "ISCC failed" }
        Write-Host "  -> Created installer in $Dist" -ForegroundColor Green
    } else {
        Write-Host "  -> Inno Setup 6 not installed; skipped .exe installer (packaging\tocoreader.iss is ready)." -ForegroundColor Yellow
    }

    Write-Host "[5/5] Generating SHA256SUMS-windows-x64.txt..." -ForegroundColor Cyan
    $Artifacts = Get-ChildItem $Dist -File | Where-Object { $_.Name -like "TocoReader-v$Version-windows-x64-*" } | Sort-Object Name
    $Sha256 = [System.Security.Cryptography.SHA256]::Create()
    try {
        $Lines = foreach ($f in $Artifacts) {
            $stream = [System.IO.File]::OpenRead($f.FullName)
            try {
                $hashBytes = $Sha256.ComputeHash($stream)
            } finally {
                $stream.Dispose()
            }
            $hash = ([System.BitConverter]::ToString($hashBytes) -replace '-', '').ToLowerInvariant()
            "$hash  $($f.Name)"
        }
    } finally {
        $Sha256.Dispose()
    }
    $SumPath = Join-Path $Dist "SHA256SUMS-windows-x64.txt"
    [System.IO.File]::WriteAllText($SumPath, (($Lines -join "`n") + "`n"), [System.Text.UTF8Encoding]::new($false))
    Write-Host "  -> Created $SumPath" -ForegroundColor Green
} finally {
    Pop-Location
}
