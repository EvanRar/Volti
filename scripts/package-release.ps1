$ErrorActionPreference = "Stop"
$RootDir = Split-Path -Parent $PSScriptRoot

function Find-Iscc {
    $cmd = Get-Command "iscc" -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $candidates = @(
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
    )
    foreach ($c in $candidates) {
        if (Test-Path $c) { return $c }
    }
    throw "Could not locate Inno Setup 6 (ISCC.exe)."
}

$cargoToml = Get-Content (Join-Path $RootDir "Cargo.toml") -Raw
if ($cargoToml -match '(?m)^version\s*=\s*"([^"]+)"') {
    $Version = $Matches[1]
} else {
    throw "Could not parse workspace version from Cargo.toml"
}

Write-Host "[Volti] Building static-CRT release v$Version..." -ForegroundColor Cyan
& (Join-Path $PSScriptRoot "build-release.ps1")
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$DistDir = Join-Path $RootDir "dist"
if (Test-Path $DistDir) {
    Remove-Item (Join-Path $DistDir "*") -Recurse -Force -ErrorAction SilentlyContinue
} else {
    New-Item -ItemType Directory -Path $DistDir | Out-Null
}

$ExeSrc = Join-Path $RootDir "target\release\volti.exe"
$ExeDist = Join-Path $DistDir "volti.exe"
Copy-Item $ExeSrc $ExeDist -Force

# Portable ZIP
$StageDir = Join-Path $DistDir "_portable_stage"
New-Item -ItemType Directory -Path $StageDir | Out-Null
Copy-Item $ExeSrc (Join-Path $StageDir "volti.exe") -Force
Copy-Item (Join-Path $RootDir "LICENSE") (Join-Path $StageDir "LICENSE") -Force
Copy-Item (Join-Path $RootDir "THIRD_PARTY_NOTICES.md") (Join-Path $StageDir "THIRD_PARTY_NOTICES.md") -Force

$PortableZip = Join-Path $DistDir "Volti-v$Version-x64-portable.zip"
Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $PortableZip -CompressionLevel Optimal
Remove-Item $StageDir -Recurse -Force

# Inno Setup Installer
$Iscc = Find-Iscc
$IssPath = Join-Path $RootDir "installer\volti.iss"
Write-Host "[Volti] Compiling Inno Setup installer via $Iscc..." -ForegroundColor Cyan
& $Iscc "/DMyAppVersion=$Version" $IssPath
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$SetupExe = Join-Path $DistDir "Volti-Setup-v$Version-x64.exe"

# SHA256SUMS.txt (strict lowercase 64-hex format compatible with sha256sum & Volti self-updater)
$Targets = @($ExeDist, $PortableZip, $SetupExe)
$SumLines = foreach ($f in $Targets) {
    $h = (Get-FileHash -Path $f -Algorithm SHA256).Hash.ToLowerInvariant()
    "$h  $(Split-Path -Leaf $f)"
}
$SumFile = Join-Path $DistDir "SHA256SUMS.txt"
[System.IO.File]::WriteAllLines($SumFile, $SumLines, [System.Text.UTF8Encoding]::new($false))

Write-Host "`n[Volti] Release artifacts generated in $DistDir :" -ForegroundColor Green
Get-ChildItem $DistDir | Format-Table Name, Length
Get-Content $SumFile
