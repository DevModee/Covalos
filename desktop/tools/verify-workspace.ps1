# Run in a dedicated PowerShell process. Never start the application or a provider.
[CmdletBinding()]
param(
    [switch]$Offline,
    [switch]$Extended
)
$ErrorActionPreference = 'Stop'
(Get-Process -Id $PID).PriorityClass = 'Idle'
$env:CARGO_BUILD_JOBS = '1'
$env:BIOME_MAX_THREADS = '1'
$env:RAYON_NUM_THREADS = '1'
$env:GOMAXPROCS = '1'
$env:UV_THREADPOOL_SIZE = '1'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
$env:Path = "$([Environment]::GetFolderPath('ProgramFilesX86'))\Microsoft Visual Studio\Installer;$env:Path"
Set-Location -LiteralPath (Join-Path $PSScriptRoot '..')
$env:CARGO_TARGET_DIR = Join-Path (Get-Location) 'src-tauri\target'
if (!(Test-Path -LiteralPath 'node_modules\.bin\vite.cmd')) {
    throw 'Instala las dependencias de Desktop con npm ci antes de verificar.'
}
function Confirm-WorkspaceExit([string]$step) {
    if ($LASTEXITCODE -ne 0) { throw "Fallo en $step ($LASTEXITCODE)" }
}
npm.cmd run lint
Confirm-WorkspaceExit 'Biome, TypeScript e IPC'
node --test --test-concurrency=1 tests/workspace/workspace.test.mjs
Confirm-WorkspaceExit 'pruebas de TypeScript'
npx.cmd vite build
Confirm-WorkspaceExit 'Vite'
# Cargo emits the absolute test executable path. Never guess it from a hash.
$options = @('test','--lib','--bin','covalos-desktop','--locked','--features','qa','--message-format=json')
if ($Offline) { $options += '--offline' }
$options += @('--','--test-threads=1')
if ($Extended) {
    # The baseline changes test creates a Git commit, even in its fixture.
    $options += @('--skip','changes::tests::reports_edits_new_and_deleted_files_with_their_size')
} else {
    $options += @('workspace::','workspace_bridge::','agent::workspace_turn::')
}
$env:COVALOS_QA_HOST = $null
$ErrorActionPreference = 'Continue'
powershell -NoProfile -ExecutionPolicy Bypass -File tools/cargo.ps1 @options | ForEach-Object {
    if ($_.StartsWith('{"reason"')) {
        $record = $_ | ConvertFrom-Json
        if ($record.reason -eq 'compiler-message') {
            Write-Host $record.message.rendered
        } elseif ($record.reason -eq 'compiler-artifact' -and $record.profile.test -and
                $record.target.kind -contains 'bin' -and $record.target.name -eq 'covalos-desktop' -and
                $record.executable) {
            $env:COVALOS_QA_HOST = $record.executable
        }
    } else { Write-Host $_ }
}
$ErrorActionPreference = 'Stop'
Confirm-WorkspaceExit 'Rust'
if (!$env:COVALOS_QA_HOST -or !(Test-Path -LiteralPath $env:COVALOS_QA_HOST -PathType Leaf)) {
    throw 'Cargo no informo el ejecutable de pruebas de Desktop.'
}
node tests/ui.mjs workspace
Confirm-WorkspaceExit 'UI y Rust por stdin'
