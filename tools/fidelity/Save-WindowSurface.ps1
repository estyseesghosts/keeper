#Requires -Version 7.4
# Saves one process's main window without activating it, so inactive-window
# appearance can be captured. Windows only.
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [int]$ProcessId,
    [Parameter(Mandatory)] [string]$Out
)

Set-StrictMode -Version 3.0
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class KeeperSurface {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr value);
}
'@
[void][KeeperSurface]::SetProcessDpiAwarenessContext([IntPtr]::new(-4))
$handle = (Get-Process -Id $ProcessId).MainWindowHandle
if ($handle -eq [IntPtr]::Zero) { throw "process $ProcessId has no main window" }
$rect = New-Object KeeperSurface+RECT
if (![KeeperSurface]::GetWindowRect($handle, [ref]$rect)) { throw 'GetWindowRect failed' }
$bitmap = [System.Drawing.Bitmap]::new($rect.Right - $rect.Left, $rect.Bottom - $rect.Top)
$graphics = [System.Drawing.Graphics]::FromImage($bitmap)
try {
    $context = $graphics.GetHdc()
    try { $printed = [KeeperSurface]::PrintWindow($handle, $context, 2) }
    finally { $graphics.ReleaseHdc($context) }
    if (!$printed) { throw 'PrintWindow failed' }
    $bitmap.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
} finally {
    $graphics.Dispose()
    $bitmap.Dispose()
}
