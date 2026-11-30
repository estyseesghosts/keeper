#Requires -Version 7.4
# Captures Keeper's main window in icon, list and column view, plus an
# inactive-window shot, using a throwaway profile. Windows only.
#
#   pwsh -NoProfile -File tools/fidelity/Save-KeeperCapture.ps1
#       -Executable target/debug/keeper.exe -Fixture <folder>
#       -OutDirectory <folder>
#       -CaptureScript <silvestris>/tools/capture/capture-window.ps1
#
# (One command line, wrapped here for reading.)
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string]$Executable,
    [Parameter(Mandatory)] [string]$Fixture,
    [Parameter(Mandatory)] [string]$OutDirectory,
    [Parameter(Mandatory)] [string]$CaptureScript
)

Set-StrictMode -Version 3.0
$ErrorActionPreference = 'Stop'

if (-not $IsWindows) {
    throw 'This capture script only supports Windows.'
}

function Stop-CaptureProcess {
    param([System.Diagnostics.Process]$Process)

    if ($Process -and -not $Process.HasExited) {
        Stop-Process -InputObject $Process
        $Process.WaitForExit()
    }
}

$Executable = (Resolve-Path -LiteralPath $Executable).Path
$Fixture = (Resolve-Path -LiteralPath $Fixture).Path
$null = New-Item -ItemType Directory -Path $OutDirectory -Force

foreach ($Mode in 'Icons', 'List', 'Columns') {
    $ProfileDirectory = Join-Path ([IO.Path]::GetTempPath()) "keeper-capture-$PID-$Mode"
    $null = New-Item -ItemType Directory -Path $ProfileDirectory
    @{
        schema_version        = 1
        favorites             = @()
        sidebar               = @{ expanded = $true; width = 150.0 }
        toolbars              = @{}
        default_location      = $Fixture
        default_view_mode     = $Mode
        show_hidden           = $false
        last_preferences_pane = $null
    } | ConvertTo-Json |
        Set-Content -LiteralPath (Join-Path $ProfileDirectory 'preferences.json') -Encoding utf8NoBOM

    $Previous = $env:KEEPER_CONFIG_DIR
    $env:KEEPER_CONFIG_DIR = $ProfileDirectory
    $Process = $null
    try {
        $Process = Start-Process -FilePath $Executable -PassThru
        Start-Sleep -Seconds 4
        $Name = $Mode.ToLowerInvariant()
        $Title = (Get-Process -Id $Process.Id).MainWindowTitle
        Write-Verbose "$Name native title: $Title"
        $Capture = @{
            Title           = $Title
            ExactTitle      = $true
            TargetProcessId = $Process.Id
            Out             = Join-Path $OutDirectory "$Name-active.png"
            Margin          = 0
            WindowOnly      = $true
        }
        & $CaptureScript @Capture | Write-Verbose
        if ($Mode -eq 'Icons') {
            # Another window takes the foreground. The capture script would
            # reactivate Keeper, so this shot is taken before it can.
            $Other = Start-Process -FilePath $Executable -PassThru
            try {
                Start-Sleep -Seconds 4
                $Surface = @{
                    ProcessId = $Process.Id
                    Out       = Join-Path $OutDirectory 'icons-inactive.png'
                }
                & (Join-Path $PSScriptRoot 'Save-WindowSurface.ps1') @Surface
            } finally {
                Stop-CaptureProcess -Process $Other
            }
        }
    } finally {
        Stop-CaptureProcess -Process $Process
        $env:KEEPER_CONFIG_DIR = $Previous
        Remove-Item -LiteralPath $ProfileDirectory -Recurse -Force
    }
}

Get-ChildItem -LiteralPath $OutDirectory -Filter '*.png' |
    Get-FileHash -Algorithm SHA256 |
    ForEach-Object { '{0}  {1}' -f $_.Hash.ToLowerInvariant(), (Split-Path -Leaf $_.Path) }
