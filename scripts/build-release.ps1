$ErrorActionPreference = "Stop"
$RootDir = Split-Path -Parent $PSScriptRoot

function Find-Vcvars64 {
    $candidates = @(
        "C:\Program Files\Microsoft Visual Studio\18\Insiders\VC\Auxiliary\Build\vcvars64.bat",
        "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat",
        "C:\Program Files\Microsoft Visual Studio\2022\Professional\VC\Auxiliary\Build\vcvars64.bat",
        "C:\Program Files\Microsoft Visual Studio\2022\Enterprise\VC\Auxiliary\Build\vcvars64.bat",
        "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat"
    )
    foreach ($c in $candidates) {
        if (Test-Path $c) { return $c }
    }
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    if (Test-Path $vswhere) {
        $inst = & $vswhere -prerelease -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if ($inst) {
            $vcvars = Join-Path $inst "VC\Auxiliary\Build\vcvars64.bat"
            if (Test-Path $vcvars) { return $vcvars }
        }
    }
    throw "Could not locate vcvars64.bat (Visual Studio C++ Build Tools)."
}

$vcvars = Find-Vcvars64
$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
$tmpCmd = Join-Path ([System.IO.Path]::GetTempPath()) ("volti_build_" + [System.Guid]::NewGuid().ToString("N") + ".cmd")

Push-Location $RootDir
try {
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
    $regSrc = Join-Path $cargoHome "registry\src"
    $flags = "-C link-arg=/NODEFAULTLIB:vcruntime.lib -C link-arg=libvcruntime.lib -C link-arg=/DEBUG:NONE -C link-arg=/OPT:REF -C link-arg=/OPT:ICF=10 -C link-arg=/NOVCFEATURE -C link-arg=/NOCOFFGRPINFO"
    if ($regSrc -notmatch '\s') { $flags += " --remap-path-prefix=$regSrc=c" }
    if ($RootDir -notmatch '\s') { $flags += " --remap-path-prefix=$RootDir=v" }
    $env:RUSTFLAGS = $flags
    $cmdLines = @(
        "@echo off",
        "call `"$vcvars`" >nul 2>&1",
        "if errorlevel 1 exit /b 1",
        "if exist `"$cargoBin`" set `"PATH=$cargoBin;%PATH%`"",
        "cargo build -p volt-app --bin volti --release"
    )
    [System.IO.File]::WriteAllLines($tmpCmd, $cmdLines, [System.Text.UTF8Encoding]::new($false))
    & cmd.exe /c $tmpCmd
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    $exePath = Join-Path $RootDir "target\release\volti.exe"
    if (Test-Path $exePath) {
        $bytes = (Get-Item $exePath).Length
        $kb = [math]::Round($bytes / 1024.0, 2)
        Write-Host ("[Volti] Release EXE: {0} ({1} KB / {2} bytes)" -f $exePath, $kb, $bytes) -ForegroundColor Green
    }
} finally {
    Remove-Item $tmpCmd -Force -ErrorAction SilentlyContinue
    Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
    Pop-Location
}
