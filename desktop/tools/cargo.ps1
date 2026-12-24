# Runs Cargo with the MSVC toolchain at low priority, so a build never competes with other work.
# A Windows SDK unpacked in .cache/sdk is used when the machine has none installed.
$ErrorActionPreference = 'Stop'
$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
& "$vs\Common7\Tools\Launch-VsDevShell.ps1" -SkipAutomaticLocation -Arch amd64 -HostArch amd64 | Out-Null
$version = '10.0.26100.0'
$sdk = Join-Path $PSScriptRoot '..\.cache\sdk\microsoft.windows.sdk.cpp'
if (Test-Path "$sdk\c\bin\$version\x64\rc.exe") {
	$env:WindowsSdkDir = "$sdk\c\"
	$env:WindowsSDKVersion = "$version\"
	$env:Path = "$sdk\c\bin\$version\x64;$env:Path"
	$env:LIB += ";${sdk}.x64\c\um\x64;${sdk}.x64\c\ucrt\x64"
	$env:INCLUDE += ";$sdk\c\Include\$version\ucrt;$sdk\c\Include\$version\shared;$sdk\c\Include\$version\um;$sdk\c\Include\$version\winrt"
}
# Keep build paths of this machine out of the released binary.
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$root=covalos$([char]0x1f)--remap-path-prefix=$cargo=cargo"
if (-not $env:CARGO_BUILD_JOBS) { $env:CARGO_BUILD_JOBS = '4' }
(Get-Process -Id $PID).PriorityClass = 'Idle'
$ErrorActionPreference = 'Continue'
Set-Location "$PSScriptRoot\..\src-tauri"
cargo +stable-msvc @args
exit $LASTEXITCODE
