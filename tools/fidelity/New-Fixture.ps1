#Requires -Version 7.4
# Creates the disposable folder used for fidelity captures and smoke runs.
# The tree is deterministic: fixed names, sizes and modification times.
#
#   pwsh -NoProfile -File tools/fidelity/New-Fixture.ps1 [-Path <new folder>]
#
# An existing folder is never overwritten or deleted.
[CmdletBinding(SupportsShouldProcess)]
param(
    [ValidateNotNullOrEmpty()]
    [string]$Path = (Join-Path ([IO.Path]::GetTempPath()) 'keeper-fidelity')
)

Set-StrictMode -Version 3.0
$ErrorActionPreference = 'Stop'

if (Test-Path -LiteralPath $Path) {
    throw "'$Path' already exists; choose another -Path or remove it yourself."
}
if (-not $PSCmdlet.ShouldProcess($Path, 'Create fidelity fixture')) {
    return
}

$Stamp = [datetime]::new(2026, 1, 15, 12, 0, 0, [DateTimeKind]::Utc)
$Files = @(
    'Documents/Notes.txt'
    'Documents/Reports/Quarterly Report.pdf'
    'Pictures/Photo.png'
    'Pictures/Scan.jpg'
    'A very long file name that has to wrap or truncate in every view mode of the browser.txt'
    'Ünïcode – 日本語のファイル名.txt'
    '.hidden-settings'
    'Read Only/locked.txt'
)
$Files += 1..60 | ForEach-Object { 'Item {0:d2}.txt' -f $_ }

$null = New-Item -ItemType Directory -Path $Path
foreach ($Relative in $Files) {
    $File = Join-Path $Path $Relative
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $File) -Force
    Set-Content -LiteralPath $File -Value $Relative -Encoding utf8NoBOM
    (Get-Item -LiteralPath $File -Force).LastWriteTimeUtc = $Stamp
}
(Get-Item -LiteralPath (Join-Path $Path '.hidden-settings') -Force).Attributes = 'Hidden'
$null = New-Item -ItemType Directory -Path (Join-Path $Path 'Writable')
# A non-writable destination: the read-only attribute on the file inside.
# Folder ACLs are left alone so the tree can always be removed.
(Get-Item -LiteralPath (Join-Path $Path 'Read Only/locked.txt')).IsReadOnly = $true

# Folder times change as their contents are written, so they are set last.
Get-ChildItem -LiteralPath $Path -Directory -Recurse |
    ForEach-Object { $_.LastWriteTimeUtc = $Stamp }

Get-Item -LiteralPath $Path
