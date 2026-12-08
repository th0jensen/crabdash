[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $HOME '.local\bin'),
    [string]$BinaryPath
)

$ErrorActionPreference = 'Stop'
$InstallDir = [IO.Path]::GetFullPath($InstallDir)
$exe = Join-Path $InstallDir 'crabdash-tui.exe'
if (-not $BinaryPath -and $PSScriptRoot) {
    $bundled = Join-Path $PSScriptRoot 'crabdash-tui.exe'
    if (Test-Path -LiteralPath $bundled -PathType Leaf) {
        $BinaryPath = $bundled
    }
}
$rexCli = Get-Command rex.com -CommandType Application -ErrorAction SilentlyContinue
$installedCli = $env:LOCALAPPDATA -and (Test-Path -LiteralPath (Join-Path $env:LOCALAPPDATA 'Superlogical/Rex/rex.com') -PathType Leaf)
if (-not $rexCli -and -not $installedCli) {
    throw 'Rex console CLI (rex.com) was not found. Install or update Rex and try again.'
}

$tempDir = Join-Path ([IO.Path]::GetTempPath()) ('crabdash-' + [Guid]::NewGuid())
try {
    if ($BinaryPath) {
        $source = (Resolve-Path -LiteralPath $BinaryPath).ProviderPath
    } else {
        $architecture = $env:PROCESSOR_ARCHITEW6432
        if (-not $architecture) { $architecture = $env:PROCESSOR_ARCHITECTURE }
        if (-not $architecture) { throw 'Could not determine the Windows processor architecture.' }
        switch ($architecture) {
            'AMD64' { $target = 'x86_64-pc-windows-msvc' }
            'ARM64' { $target = 'aarch64-pc-windows-msvc' }
            default { throw "No supported Windows release for architecture '$architecture' (expected AMD64 or ARM64)." }
        }
        New-Item -ItemType Directory -Path $tempDir | Out-Null
        $archive = Join-Path $tempDir 'crabdash.zip'
        $url = "https://github.com/th0jensen/crabdash/releases/latest/download/crabdash-tui-$target.zip"
        Write-Host "Downloading crabdash-tui ($target)..."
        Invoke-WebRequest -Uri $url -OutFile $archive -UseBasicParsing
        Expand-Archive -LiteralPath $archive -DestinationPath $tempDir
        $source = Join-Path $tempDir 'crabdash-tui.exe'
    }
    if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
        throw "crabdash-tui.exe not found at $source"
    }
    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    if ($source -ne $exe) {
        Copy-Item -LiteralPath $source -Destination $exe -Force
    }

    & $exe rex install
    if ($LASTEXITCODE -ne 0) {
        throw "Crabdash's Rex plugin installation failed (exit $LASTEXITCODE)."
    }

    function Add-BinToPath([string]$existing) {
        $entries = @($existing -split ';' | Where-Object { $_ })
        foreach ($entry in $entries) {
            if ($entry.Trim().Trim('"').TrimEnd([char[]]'\/') -eq $InstallDir.TrimEnd([char[]]'\/')) {
                return $existing
            }
        }
        return (($entries + $InstallDir) -join ';')
    }

    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    $updated = Add-BinToPath $userPath
    if ($updated -ne $userPath) {
        [Environment]::SetEnvironmentVariable('Path', $updated, 'User')
    }
    $env:Path = Add-BinToPath $env:Path
    Write-Host "Installed crabdash-tui in $InstallDir. New terminals will pick up the user PATH."
} finally {
    if (Test-Path -LiteralPath $tempDir) {
        Remove-Item -LiteralPath $tempDir -Recurse -Force
    }
}
