param([Parameter(Mandatory)][string] $Version)

# This test exercises the real per-user installer on a disposable CI runner.
$ErrorActionPreference = 'Stop'
$id = '6b407429-ea50-501f-afdf-dc32083a30d1'
$registration = "HKCU:\Software\$id"
$uninstall = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$id"
$directory = Join-Path $env:LOCALAPPDATA 'Programs\OscGoesBrrr'
$settings = Join-Path $env:APPDATA 'OscGoesBrrr'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'Setup tests require a fresh GitHub-hosted runner'
}
foreach ($path in @($registration, $uninstall, $directory, $settings)) {
    if (Test-Path -LiteralPath $path) { throw "Pre-existing installation or data at $path" }
}

$profileFile = Join-Path $settings 'config.json'
New-Item -ItemType Directory -Path $settings | Out-Null
Set-Content -LiteralPath $profileFile -Value '{"version":5,"releaseChannel":"beta"}'
$original = (Get-FileHash -LiteralPath $profileFile).Hash
$binary = Join-Path $directory 'OscGoesBrrr.exe'
$expected = (Get-FileHash -LiteralPath 'target/release/ogb-native.exe').Hash
$setup = 'target/release/OscGoesBrrr-setup.exe'
if ((Get-Item -LiteralPath $setup).VersionInfo.FileVersion -cne $Version) {
    throw 'Unexpected Setup version'
}

# Exercise both directions with prior registration fixtures. The two
# prior versions use a stub executable so a skipped replacement is visible.
foreach ($prior in @('', '0.0.0', '65535.0.0')) {
    $arguments = '/S --no-desktop-shortcut'
    if ($prior) {
        Set-ItemProperty -LiteralPath $uninstall -Name DisplayVersion -Value $prior
        Set-Content -LiteralPath $binary -Value 'previous version fixture'
        $arguments += ' --updated'
    }
    $process = Start-Process -FilePath $setup -ArgumentList $arguments -Wait -PassThru -WindowStyle Hidden
    if ($process.ExitCode -ne 0) { throw "Setup failed with $($process.ExitCode)" }
    if ((Get-ItemPropertyValue -LiteralPath $registration -Name InstallLocation) -ne $directory) {
        throw 'Unexpected installation path'
    }
    if ((Get-ItemPropertyValue -LiteralPath $uninstall -Name DisplayVersion) -cne $Version) {
        throw 'Unexpected installed version'
    }
    if ((Get-FileHash -LiteralPath $binary).Hash -ne $expected) { throw 'Incorrect installed executable' }
    if ((Get-FileHash -LiteralPath $profileFile).Hash -ne $original) { throw 'Setup changed settings' }
}
