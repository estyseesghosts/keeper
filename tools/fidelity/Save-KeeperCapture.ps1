#Requires -Version 7.4
# Captures Keeper's main window in icon, list and column view, plus an
# inactive-window shot, using a throwaway profile. Windows only.
#
#   pwsh -NoProfile -File tools/fidelity/Save-KeeperCapture.ps1 `
#       -Executable target/debug/keeper.exe -Fixture <folder> -OutDirectory <folder> `
#       -CaptureScript <silvestris>/tools/capture/capture-window.ps1
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string]$Executable,
    [Parameter(Mandatory)] [string]$Fixture,
    [Parameter(Mandatory)] [string]$OutDirectory,
    [Parameter(Mandatory)] [string]$CaptureScript
)

Set-StrictMode -Version 3.0
$ErrorActionPreference = 'Stop'

$Executable = (Resolve-Path -LiteralPath $Executable).Path
$Fixture = (Resolve-Path -LiteralPath $Fixture).Path
$null = New-Item -ItemType Directory -Path $OutDirectory -Force

foreach ($mode in 'Icons', 'List', 'Columns') {
    $profileDirectory = Join-Path ([IO.Path]::GetTempPath()) "keeper-capture-$PID-$mode"
    $null = New-Item -ItemType Directory -Path $profileDirectory
    @{
        schema_version        = 1
        favorites             = @()
        sidebar               = @{ expanded = $true; width = 150.0 }
        toolbars              = @{}
        default_location      = $Fixture
        default_view_mode     = $mode
        show_hidden           = $false
        last_preferences_pane = $null
    } | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $profileDirectory 'preferences.json')

    $previous = $env:KEEPER_CONFIG_DIR
    $env:KEEPER_CONFIG_DIR = $profileDirectory
    $process = $null
    try {
        $process = Start-Process -FilePath $Executable -PassThru
        Start-Sleep -Seconds 4
        $name = $mode.ToLowerInvariant()
        $title = (Get-Process -Id $process.Id).MainWindowTitle
        "$name native title: $title"
        & $CaptureScript -Title $title -ExactTitle -TargetProcessId $process.Id `
            -Out (Join-Path $OutDirectory "$name-active.png") -Margin 0 -WindowOnly
        if ($mode -eq 'Icons') {
            # Another window takes the foreground. The capture script would
            # reactivate Keeper, so this shot is taken before it can.
            $other = Start-Process -FilePath $Executable -PassThru
            try {
                Start-Sleep -Seconds 4
                Add-Type -AssemblyName System.Drawing
                & (Join-Path $PSScriptRoot 'Save-WindowSurface.ps1') -ProcessId $process.Id `
                    -Out (Join-Path $OutDirectory 'icons-inactive.png')
            } finally {
                Stop-Process -Id $other.Id
            }
        }
    } finally {
        if ($process) { Stop-Process -Id $process.Id }
        $env:KEEPER_CONFIG_DIR = $previous
        Start-Sleep -Seconds 1
        Remove-Item -LiteralPath $profileDirectory -Recurse -Force
    }
}

Get-ChildItem -LiteralPath $OutDirectory -Filter '*.png' |
    Get-FileHash -Algorithm SHA256 |
    ForEach-Object { '{0}  {1}' -f $_.Hash.ToLowerInvariant(), (Split-Path -Leaf $_.Path) }
