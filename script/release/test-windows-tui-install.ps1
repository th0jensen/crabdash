# Exercise the native installer against the executable built by CI, without
# installing or launching a real Rex server. Isolate config and restore PATH.
param([Parameter(Mandatory)][string]$BinaryPath)
$ErrorActionPreference = 'Stop'
$binary = (Resolve-Path -LiteralPath $BinaryPath).ProviderPath
$installer = Join-Path $PSScriptRoot '../../rex/install.ps1'
$root = Join-Path ([IO.Path]::GetTempPath()) ('crabdash test ' + [Guid]::NewGuid())
$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
$processPath = $env:Path
$appData = $env:APPDATA
$localAppData = $env:LOCALAPPDATA
$rexConfig = $env:REX_CONFIG
$processArchitecture = $env:PROCESSOR_ARCHITECTURE
$nativeArchitecture = $env:PROCESSOR_ARCHITEW6432
$requestedUris = New-Object 'System.Collections.Generic.List[string]'
$fixtureArchive = Join-Path $root 'release.zip'

# The normal no-argument installer must exercise release selection, download
# and extraction, even when CI has not published this build yet.
function Invoke-WebRequest {
    param([string]$Uri, [string]$OutFile, [switch]$UseBasicParsing)
    $requestedUris.Add($Uri)
    Copy-Item -LiteralPath $fixtureArchive -Destination $OutFile
}
try {
    New-Item -ItemType Directory -Path $root | Out-Null
    $env:APPDATA = Join-Path $root 'Roaming'
    $env:LOCALAPPDATA = Join-Path $root 'Local'
    $env:REX_CONFIG = $null
    $env:Path = "$root;$processPath"
    [Environment]::SetEnvironmentVariable('Path', $null, 'User')

    # Stub only the Rex CLI boundary; the real TUI writes the plugin and
    # invokes config check/reload through its normal process transport.
    $source = Join-Path $root 'rex.rs'
    @'
fn main() {
    if std::env::current_exe().unwrap().extension().unwrap() != "com" {
        eprintln!("Desktop launcher must never be called");
        std::process::exit(99);
    }
    let args: Vec<_> = std::env::args().skip(1).collect();
    let expected = std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap())
        .join("rex").join("init.lua");
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["--autostart=false", "--timeout", "5s", "config", "check", config]
            if std::path::Path::new(config) == expected && expected.is_file() => {}
        ["--autostart=false", "--timeout", "5s", "config", "reload"] => {}
        _ => { eprintln!("Unexpected Rex invocation: {args:?}"); std::process::exit(1); }
    }
}
'@ | Set-Content -LiteralPath $source -Encoding ASCII
    rustc $source -o (Join-Path $root 'rex.exe')
    if ($LASTEXITCODE -ne 0) { throw 'Could not compile Rex fixture' }
    $rexDir = Join-Path $env:LOCALAPPDATA 'Superlogical/Rex'
    New-Item -ItemType Directory -Path $rexDir -Force | Out-Null
    Copy-Item -LiteralPath (Join-Path $root 'rex.exe') -Destination (Join-Path $rexDir 'rex.com')

    $config = Join-Path $env:APPDATA 'rex/init.lua'
    New-Item -ItemType Directory -Path (Split-Path $config) -Force | Out-Null
    $userConfig = "-- existing user configuration`n"
    [IO.File]::WriteAllText($config, $userConfig)
    $bin = Join-Path $root 'install bin'
    Compress-Archive -LiteralPath $binary -DestinationPath $fixtureArchive
    $env:PROCESSOR_ARCHITEW6432 = $null
    $env:PROCESSOR_ARCHITECTURE = 'AMD64'
    & $installer -InstallDir $bin
    if ($requestedUris.Count -ne 1 -or -not $requestedUris[0].EndsWith('/crabdash-tui-x86_64-pc-windows-msvc.zip')) {
        throw "Default x64 download selected the wrong asset: $requestedUris"
    }
    $installed = Join-Path $bin 'crabdash-tui.exe'
    $first = [IO.File]::ReadAllText($config)
    if (-not $first.StartsWith($userConfig)) { throw 'User config was changed' }
    $luaPath = $installed.Replace('\', '\\')
    if (-not $first.Contains('bin = { "' + $luaPath + '" }')) {
        throw "Managed config does not contain the normal absolute executable path: $first"
    }
    if (-not (Test-Path (Join-Path $env:APPDATA 'rex/plugins/crabdash/init.lua'))) {
        throw 'Plugin not installed'
    }
    & $installed --version
    if ($LASTEXITCODE -ne 0) { throw 'Installed binary did not run' }

    # Also cover PATH discovery independently of the per-user install.
    Move-Item -LiteralPath (Join-Path $rexDir 'rex.com') -Destination (Join-Path $root 'rex.com')
    $env:PROCESSOR_ARCHITEW6432 = 'ARM64'
    $env:PROCESSOR_ARCHITECTURE = 'x86'
    & $installer -InstallDir $bin
    if ($requestedUris.Count -ne 2 -or -not $requestedUris[1].EndsWith('/crabdash-tui-aarch64-pc-windows-msvc.zip')) {
        throw "Default ARM64 download selected the wrong asset: $requestedUris"
    }
    if ([IO.File]::ReadAllText($config) -ne $first) { throw 'Install was not idempotent' }
    $entries = @([Environment]::GetEnvironmentVariable('Path', 'User') -split ';' | Where-Object { $_ -eq $bin })
    if ($entries.Count -ne 1) { throw 'User PATH was not updated idempotently' }
    if (($env:Path -split ';') -notcontains $bin) { throw 'Process PATH missing install directory' }

    # Both an extracted ZIP and an explicitly supplied binary work without
    # architecture information or a network request.
    $env:PROCESSOR_ARCHITEW6432 = $null
    $env:PROCESSOR_ARCHITECTURE = $null
    $package = Join-Path $root 'package'
    New-Item -ItemType Directory -Path $package | Out-Null
    Copy-Item -LiteralPath $installer -Destination (Join-Path $package 'install.ps1')
    Copy-Item -LiteralPath $binary -Destination (Join-Path $package 'crabdash-tui.exe')
    & (Join-Path $package 'install.ps1') -InstallDir $bin
    & $installer -BinaryPath $binary -InstallDir $bin
    if ($requestedUris.Count -ne 2 -or [IO.File]::ReadAllText($config) -ne $first) {
        throw 'Local binary installation downloaded a release or changed the config'
    }

    $missingArchError = $null
    try {
        & $installer -InstallDir (Join-Path $root 'missing architecture')
    } catch {
        $missingArchError = $_.Exception.Message
    }
    if ($missingArchError -ne 'Could not determine the Windows processor architecture.') {
        throw "Expected a clear architecture error, got: $missingArchError"
    }

    & $installed rex uninstall
    if ($LASTEXITCODE -ne 0 -or [IO.File]::ReadAllText($config) -ne $userConfig) {
        throw 'Uninstall failed to preserve user config'
    }
} finally {
    [Environment]::SetEnvironmentVariable('Path', $userPath, 'User')
    $env:Path = $processPath
    $env:APPDATA = $appData
    $env:LOCALAPPDATA = $localAppData
    $env:REX_CONFIG = $rexConfig
    $env:PROCESSOR_ARCHITECTURE = $processArchitecture
    $env:PROCESSOR_ARCHITEW6432 = $nativeArchitecture
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}
