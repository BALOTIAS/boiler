$ErrorActionPreference = "Stop"

$Repo = if ($env:BOILER_REPO) { $env:BOILER_REPO } else { "BALOTIAS/boiler" }
$Version = if ($env:BOILER_VERSION) { $env:BOILER_VERSION } else { "latest" }
$InstallDir = if ($env:BOILER_INSTALL_DIR) { $env:BOILER_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA "boiler\bin" }

if ($Version -eq "latest") {
    $BaseUrl = "https://github.com/$Repo/releases/latest/download"
} else {
    $BaseUrl = "https://github.com/$Repo/releases/download/$Version"
}

$ArchiveName = "boiler-x86_64-pc-windows-msvc.zip"
$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("boiler_install_" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null

try {
    $ZipPath = Join-Path $TmpDir $ArchiveName
    Write-Host "Downloading $ArchiveName from $BaseUrl..."
    Invoke-WebRequest -Uri "$BaseUrl/$ArchiveName" -OutFile $ZipPath -UseBasicParsing

    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    Expand-Archive -Path $ZipPath -DestinationPath $InstallDir -Force

    $BoilerExe = Join-Path $InstallDir "boiler.exe"
    if (-not (Test-Path $BoilerExe)) {
        throw "Expected boiler.exe in $InstallDir after extraction"
    }
    Copy-Item -Force $BoilerExe (Join-Path $InstallDir "boil.exe")
    Copy-Item -Force $BoilerExe (Join-Path $InstallDir "bl.exe")

    $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $PathEntries = if ($UserPath) { $UserPath.Split(';') | Where-Object { $_ -ne "" } } else { @() }
    if ($PathEntries -notcontains $InstallDir) {
        $NewPath = ($PathEntries + $InstallDir) -join ';'
        [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
        $env:Path = "$InstallDir;$env:Path"
        Write-Host "Added $InstallDir to your User PATH (restart open shells to pick it up)."
    }

    & $BoilerExe --version
    Write-Host "Installed Boiler (boiler, boil, bl) to $InstallDir"
    Write-Host "Next: run 'boiler doctor' and 'boiler init --agents' to connect your AI coding agents."
} finally {
    if (Test-Path $TmpDir) {
        Remove-Item -Recurse -Force $TmpDir
    }
}
