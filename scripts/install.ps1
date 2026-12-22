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
    $SumsPath = Join-Path $TmpDir "SHA256SUMS.txt"
    Write-Host "Downloading $ArchiveName from $BaseUrl..."
    Invoke-WebRequest -Uri "$BaseUrl/$ArchiveName" -OutFile $ZipPath -UseBasicParsing
    Invoke-WebRequest -Uri "$BaseUrl/SHA256SUMS.txt" -OutFile $SumsPath -UseBasicParsing

    # Verify before extracting anything.
    $Expected = $null
    foreach ($Line in Get-Content $SumsPath) {
        $Parts = $Line.Trim() -split '\s+', 2
        if ($Parts.Count -eq 2 -and $Parts[1].TrimStart('*') -eq $ArchiveName) {
            $Expected = $Parts[0].ToLowerInvariant()
            break
        }
    }
    if (-not $Expected) {
        throw "SHA256SUMS.txt has no entry for $ArchiveName"
    }
    $Actual = (Get-FileHash -Algorithm SHA256 -Path $ZipPath).Hash.ToLowerInvariant()
    if ($Actual -ne $Expected) {
        throw "Checksum mismatch for $ArchiveName (expected $Expected, got $Actual)"
    }
    Write-Host "Verified SHA-256 of $ArchiveName"

    $ExtractDir = Join-Path $TmpDir "extract"
    Expand-Archive -Path $ZipPath -DestinationPath $ExtractDir -Force
    if (-not (Test-Path (Join-Path $ExtractDir "boiler.exe"))) {
        throw "Expected boiler.exe in $ArchiveName"
    }

    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    # A running boiler.exe (`boiler update`) or a loaded DLL cannot be overwritten, but can be renamed aside.
    foreach ($Name in "boiler.exe", "boil.exe", "bl.exe", "boiler_prelude.dll") {
        $Existing = Join-Path $InstallDir $Name
        Remove-Item -Force "$Existing.old" -ErrorAction SilentlyContinue
        if (Test-Path $Existing) {
            Move-Item -Force $Existing "$Existing.old"
        }
    }
    # Replace deps\ wholesale so rlibs from an older version cannot linger.
    $DepsDir = Join-Path $InstallDir "deps"
    if (Test-Path $DepsDir) {
        Remove-Item -Recurse -Force $DepsDir
    }
    Copy-Item -Recurse -Force -Path (Join-Path $ExtractDir "*") -Destination $InstallDir

    $BoilerExe = Join-Path $InstallDir "boiler.exe"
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

    # `boiler run` compiles with the exact rustc the prelude DLL was built with, linked by MSVC.
    $ManifestPath = Join-Path $InstallDir "manifest.json"
    if (Test-Path $ManifestPath) {
        $RustcVer = ((Get-Content -Raw $ManifestPath | ConvertFrom-Json).rustc_version -split ' ')[1]
        $HasRustc = (Get-Command rustup -ErrorAction SilentlyContinue) -and
            @(rustup toolchain list | Where-Object { $_ -like "$RustcVer-*" }).Count -gt 0
        if (-not $HasRustc) {
            Write-Host "Note: 'boiler run' needs rustup (https://rustup.rs) and Rust $RustcVer, the version this release was built with:"
            Write-Host "  rustup toolchain install $RustcVer --profile minimal"
        }
    }
    $VsWhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
    $HasMsvc = (Test-Path $VsWhere) -and
        [bool](& $VsWhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath)
    if (-not $HasMsvc) {
        Write-Host "Note: 'boiler run' needs the MSVC Build Tools (workload 'Desktop development with C++'): https://visualstudio.microsoft.com/visual-cpp-build-tools/"
    }

    # After an update, bring the skill text of the connected agents to this version. Adds nothing new.
    $Refreshed = try { & (Join-Path $InstallDir "boiler.exe") init --refresh 2>$null } catch { $null }
    if ($Refreshed) {
        $Refreshed | ForEach-Object { Write-Host $_ }
    } else {
        Write-Host "Next: run 'boiler doctor' and 'boiler init --agents' to connect your AI coding agents."
    }
} finally {
    if (Test-Path $TmpDir) {
        Remove-Item -Recurse -Force $TmpDir
    }
}
