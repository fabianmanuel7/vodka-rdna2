<#
.SYNOPSIS
Starts the game with vodka-rdna on an AMD Radeon card.
.DESCRIPTION
Run it from the folder vodka.exe is in (the extracted release). On the first start it
downloads VODKA's replacement shaders (from VODKA's own v0.5.5 release), Microsoft's Direct3D 12
runtime and AMD FidelityFX with get-runtimes.ps1, which checks each file against a pinned SHA-256.
Then it starts the game.
.PARAMETER Game
Your copy of the game: its folder, or game_scarlett_master.exe in it. Asked for once and
remembered in play-rx6600.txt beside vodka.exe.
.PARAMETER Console
series-x (default) or series-s. Series S needs less card memory.
.PARAMETER Resolution
The output size, such as 1920x1080 or 2560x1440. Default: the game's own (4K on Series X).
.PARAMETER FrameRate
The frame rate cap. Default 60 (the game's own is 30).
.NOTES
Saves, settings and caches are the launcher's (vodka-launcher.exe): %APPDATA%\app.fabianmanuel7.vodka-rx6600\data
and \cache, or the folders its launcher-config.json names. Inherited data/cache paths are ignored.
.EXAMPLE
.\play.ps1 -Game 'D:\Games\MyGame'
#>
[CmdletBinding()]
param(
    [string]$Game,
    [ValidateSet('series-x', 'series-s')] [string]$Console = 'series-x',
    [string]$Resolution,
    [ValidateRange(20, 240)] [int]$FrameRate = 60
)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$exe = Join-Path $here 'vodka.exe'
if (-not (Test-Path -LiteralPath $exe)) { throw "vodka.exe is not beside this script ($here)." }

$note = Join-Path $here 'play-rx6600.txt'
if (-not $Game -and (Test-Path -LiteralPath $note)) { $Game = (Get-Content -LiteralPath $note -TotalCount 1).Trim() }
if (-not $Game) { $Game = (Read-Host 'The folder of your copy of the game').Trim('"', ' ') }
if (Test-Path -LiteralPath $Game -PathType Container) { $Game = Join-Path $Game 'game_scarlett_master.exe' }
if (-not (Test-Path -LiteralPath $Game -PathType Leaf)) { throw "No game at '$Game'. Give the folder that holds game_scarlett_master.exe." }
Set-Content -LiteralPath $note -Value $Game -Encoding utf8

$need = @()
$pack = Join-Path $here 'scripts\shader-pack.sha256'
if (Test-Path -LiteralPath $pack) {
    foreach ($line in Get-Content -LiteralPath $pack) {
        $name = ($line.Trim() -split '\s+', 2)[1]
        if ($name -and -not (Test-Path -LiteralPath (Join-Path $here "shader-replace\$name"))) { $need += 'Shaders'; break }
    }
}
if (-not (Test-Path -LiteralPath (Join-Path $here 'D3D12\D3D12Core.dll'))) { $need += 'D3D12' }
if (-not (Test-Path -LiteralPath (Join-Path $here 'fsr\amd_fidelityfx_loader_dx12.dll'))) { $need += 'FSR' }
if ($need) {
    Write-Host "Downloading $($need -join ', ') from their publishers..."
    & (Join-Path $here 'scripts\get-runtimes.ps1') -Destination $here -Components $need
}

# Share only the experimental launcher's profile. Never inherit portable or game-adjacent data.
$base = Join-Path $env:APPDATA 'app.fabianmanuel7.vodka-rx6600'
$cfg = Join-Path $base 'launcher-config.json'
$paths = $null
if (Test-Path -LiteralPath $cfg -PathType Leaf) {
    $paths = (Get-Content -LiteralPath $cfg -Raw -Encoding UTF8 | ConvertFrom-Json).paths
}
$dataDir = if ($paths -and $paths.dataDir) { $paths.dataDir } else { Join-Path $base 'data' }
$cacheDir = if ($paths -and $paths.cacheDir) { $paths.cacheDir } else { Join-Path $base 'cache' }
$bindings = if ($paths -and $paths.bindings) { $paths.bindings } else { Join-Path $dataDir 'bindings.ini' }

# Set for this run only: a window that runs the script again starts clean.
$names = 'LARP_FSR_PATH', 'LARP_RESOLUTION', 'LARP_FRAME_RATE', 'LARP_DATA_DIR', 'LARP_CACHE_DIR', 'LARP_MNK_BINDINGS'
$saved = @{}
foreach ($k in $names) { $saved[$k] = [Environment]::GetEnvironmentVariable($k, 'Process') }
try {
    if (-not $env:LARP_FSR_PATH) { $env:LARP_FSR_PATH = Join-Path $here 'fsr' }
    if ($Resolution) { $env:LARP_RESOLUTION = $Resolution }
    if ($PSBoundParameters.ContainsKey('FrameRate') -or -not $env:LARP_FRAME_RATE) { $env:LARP_FRAME_RATE = "$FrameRate" }
    $env:LARP_DATA_DIR = $dataDir
    $env:LARP_CACHE_DIR = $cacheDir
    $env:LARP_MNK_BINDINGS = $bindings
    New-Item -ItemType Directory -Force -Path $env:LARP_DATA_DIR, $env:LARP_CACHE_DIR | Out-Null
    Write-Host "Saves and settings: $env:LARP_DATA_DIR"
    Write-Host 'Starting. The first start compiles shaders and pipelines: 10 to 25 minutes at the start screen.'
    Write-Host 'If the game closes during that first start, run this again: what was compiled is kept.'
    & $exe run $Game --execute --console $Console
    $code = $LASTEXITCODE
} finally {
    foreach ($k in $names) { [Environment]::SetEnvironmentVariable($k, $saved[$k], 'Process') }
}
exit $code
