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

if (-not $IsWindows) {
    throw 'This capture script only supports Windows.'
}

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
$Handle = (Get-Process -Id $ProcessId).MainWindowHandle
if ($Handle -eq [IntPtr]::Zero) { throw "process $ProcessId has no main window" }
$Rect = New-Object KeeperSurface+RECT
if (-not [KeeperSurface]::GetWindowRect($Handle, [ref]$Rect)) { throw 'GetWindowRect failed' }
$Bitmap = [System.Drawing.Bitmap]::new($Rect.Right - $Rect.Left, $Rect.Bottom - $Rect.Top)
$Graphics = [System.Drawing.Graphics]::FromImage($Bitmap)
try {
    $Context = $Graphics.GetHdc()
    try { $Printed = [KeeperSurface]::PrintWindow($Handle, $Context, 2) }
    finally { $Graphics.ReleaseHdc($Context) }
    if (-not $Printed) { throw 'PrintWindow failed' }
    $Bitmap.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
} finally {
    $Graphics.Dispose()
    $Bitmap.Dispose()
}
