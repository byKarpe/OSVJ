Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class UiProbe {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X; public int Y; }
    public delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hWnd, ref POINT p);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr hdcBlt, uint nFlags);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
}
"@

function Get-MainWindow($process) {
    $script:bestHwnd = [IntPtr]::Zero
    $script:bestArea = 0
    $callback = [UiProbe+EnumProc] {
        param($hwnd, $lparam)
        $owner = 0
        [UiProbe]::GetWindowThreadProcessId($hwnd, [ref]$owner) | Out-Null
        if ($owner -eq $process.Id -and [UiProbe]::IsWindowVisible($hwnd)) {
            $r = New-Object UiProbe+RECT
            [UiProbe]::GetWindowRect($hwnd, [ref]$r) | Out-Null
            $area = ($r.Right - $r.Left) * ($r.Bottom - $r.Top)
            if ($area -gt $script:bestArea) {
                $script:bestArea = $area
                $script:bestHwnd = $hwnd
            }
        }
        return $true
    }
    [UiProbe]::EnumWindows($callback, [IntPtr]::Zero) | Out-Null
    return $script:bestHwnd
}

function Get-ClientOrigin($hwnd) {
    $pt = New-Object UiProbe+POINT
    $pt.X = 0; $pt.Y = 0
    [UiProbe]::ClientToScreen($hwnd, [ref]$pt) | Out-Null
    return $pt
}

function Click-At($hwnd, $x, $y) {
    [UiProbe]::ShowWindowAsync($hwnd, 9) | Out-Null
    [UiProbe]::SetForegroundWindow($hwnd) | Out-Null
    Start-Sleep -Milliseconds 250
    $o = Get-ClientOrigin $hwnd
    [UiProbe]::SetCursorPos($o.X + $x, $o.Y + $y) | Out-Null
    Start-Sleep -Milliseconds 120
    [UiProbe]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 60
    [UiProbe]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 350
}

function Key($hwnd, $vk) {
    [UiProbe]::ShowWindowAsync($hwnd, 9) | Out-Null
    [UiProbe]::SetForegroundWindow($hwnd) | Out-Null
    Start-Sleep -Milliseconds 150
    [UiProbe]::PostMessage($hwnd, 0x0100, [IntPtr]$vk, [IntPtr]0x00000001) | Out-Null
    Start-Sleep -Milliseconds 60
    [UiProbe]::PostMessage($hwnd, 0x0101, [IntPtr]$vk, [IntPtr]0xC0000001) | Out-Null
    Start-Sleep -Milliseconds 400
}

function Capture($hwnd, $name) {
    $rect = New-Object UiProbe+RECT
    [UiProbe]::GetWindowRect($hwnd, [ref]$rect) | Out-Null
    $w = $rect.Right - $rect.Left
    $h = $rect.Bottom - $rect.Top
    $bmp = New-Object System.Drawing.Bitmap($w, $h)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $hdc = $g.GetHdc()
    [UiProbe]::PrintWindow($hwnd, $hdc, 2) | Out-Null
    $g.ReleaseHdc($hdc); $g.Dispose()
    $out = Join-Path $env:TEMP $name
    $bmp.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    "captured $out"
}

$exe = (Resolve-Path "$PSScriptRoot\..\target\release\OSVJ.exe").Path
$p = Start-Process -FilePath $exe -WorkingDirectory (Get-Location) -PassThru
Start-Sleep -Seconds 4
$hwnd = Get-MainWindow $p
if ($hwnd -eq [IntPtr]::Zero) { "NO_WINDOW"; Stop-Process -Id $p.Id -Force; exit 1 }
[UiProbe]::SetForegroundWindow($hwnd) | Out-Null
Capture $hwnd "osvj-01-main.png"

Key $hwnd 0x71   # F2: ajustes y control
Start-Sleep -Seconds 1
Capture $hwnd "osvj-02-ajustes.png"
Key $hwnd 0x1B   # Esc: cierra ventanas
Start-Sleep -Milliseconds 500

Key $hwnd 0x72   # F3: pestaña Salida / Mapeo
Start-Sleep -Seconds 1
Capture $hwnd "osvj-03-salida.png"

Key $hwnd 0x52   # R: grabar
Start-Sleep -Seconds 2
Capture $hwnd "osvj-04-grabando.png"
Key $hwnd 0x52
Start-Sleep -Seconds 2

$p.CloseMainWindow() | Out-Null
Start-Sleep -Seconds 2
$p.Refresh()
if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
