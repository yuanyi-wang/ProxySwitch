param(
    [Parameter(Mandatory = $true)][int]$ProcessId,
    [ValidateSet('snapshot', 'list', 'click', 'settext', 'hit', 'exitapp', 'trayrect')][string]$Action = 'list',
    [string]$Out = '',
    [int]$X = 0,
    [int]$Y = 0,
    [int]$ControlId = 0,
    [string]$Value = ''
)

# Developer-only harness for exercising our own ProxySwitch settings window with
# posted window messages and PrintWindow. It does not send system input and is
# not used by the application at runtime.

Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;

public static class ProxySwitchUiProbe
{
    public delegate bool EnumProc(IntPtr hwnd, IntPtr lparam);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] public struct NOTIFYICONIDENTIFIER { public uint cbSize; public IntPtr hWnd; public uint uID; public Guid guidItem; }
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr lp);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, EnumProc cb, IntPtr lp);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder sb, int max);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd, StringBuilder sb, int max);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr wp, IntPtr lp);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr hwnd, uint msg, IntPtr wp, string lp);
    [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr hwnd, uint msg, IntPtr wp, IntPtr lp);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hwnd, ref POINT pt);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT pt);
    [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr hwnd);
    [DllImport("shell32.dll")] static extern int Shell_NotifyIconGetRect(ref NOTIFYICONIDENTIFIER id, out RECT location);

    static string Text(IntPtr hwnd)
    {
        var sb = new StringBuilder(1024);
        GetWindowText(hwnd, sb, sb.Capacity);
        return sb.ToString();
    }

    static string Class(IntPtr hwnd)
    {
        var sb = new StringBuilder(256);
        GetClassName(hwnd, sb, sb.Capacity);
        return sb.ToString();
    }

    public static IntPtr FindWindow(int pid)
    {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, l) =>
        {
            uint p;
            GetWindowThreadProcessId(h, out p);
            if (p == (uint)pid && IsWindowVisible(h) && Text(h).Contains("ProxySwitch"))
                found = h;
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static IntPtr FindByClass(int pid, string wanted)
    {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, l) =>
        {
            uint p;
            GetWindowThreadProcessId(h, out p);
            if (p == (uint)pid && Class(h) == wanted) found = h;
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static string ListChildren(IntPtr parent)
    {
        var lines = new List<string>();
        EnumChildWindows(parent, (h, l) =>
        {
            RECT r;
            GetWindowRect(h, out r);
            lines.Add(String.Format("{0}|{1}|{2}|{3},{4},{5},{6}|{7}",
                GetDlgCtrlID(h), Class(h), h.ToInt64(), r.Left, r.Top, r.Right, r.Bottom, Text(h)));
            return true;
        }, IntPtr.Zero);
        return String.Join("\n", lines);
    }

    public static bool Snapshot(IntPtr hwnd, string path)
    {
        RECT rc;
        if (!GetWindowRect(hwnd, out rc)) return false;
        int w = rc.Right - rc.Left, h = rc.Bottom - rc.Top;
        using (var bmp = new Bitmap(w, h, PixelFormat.Format32bppRgb))
        using (var g = Graphics.FromImage(bmp))
        {
            g.Clear(Color.FromArgb(244, 246, 251));
            IntPtr hdc = g.GetHdc();
            bool ok = PrintWindow(hwnd, hdc, 2);
            g.ReleaseHdc(hdc);
            bmp.Save(path, ImageFormat.Png);
            return ok;
        }
    }

    public static void Click(IntPtr hwnd, int x, int y)
    {
        IntPtr lp = (IntPtr)((y << 16) | (x & 0xFFFF));
        PostMessage(hwnd, 0x0200, IntPtr.Zero, lp);
        PostMessage(hwnd, 0x0201, (IntPtr)1, lp);
        System.Threading.Thread.Sleep(60);
        PostMessage(hwnd, 0x0202, IntPtr.Zero, lp);
    }

    public static bool SetTextById(IntPtr parent, int id, string value)
    {
        IntPtr target = IntPtr.Zero;
        EnumChildWindows(parent, (h, l) =>
        {
            if (GetDlgCtrlID(h) == id) { target = h; return false; }
            return true;
        }, IntPtr.Zero);
        if (target == IntPtr.Zero) return false;
        SendMessage(target, 0x000C, IntPtr.Zero, value);
        return true;
    }

    public static bool FocusById(IntPtr parent, int id)
    {
        IntPtr target = IntPtr.Zero;
        EnumChildWindows(parent, (h, l) =>
        {
            if (GetDlgCtrlID(h) == id) { target = h; return false; }
            return true;
        }, IntPtr.Zero);
        if (target == IntPtr.Zero) return false;
        SendMessage(parent, 0x0021, IntPtr.Zero, IntPtr.Zero); // WM_MOUSEACTIVATE placeholder
        return true;
    }

    public static string Hit(IntPtr parent, int x, int y)
    {
        POINT pt = new POINT { X = x, Y = y };
        ClientToScreen(parent, ref pt);
        IntPtr h = WindowFromPoint(pt);
        return String.Format("screen={0},{1} hwnd=0x{2:X} id={3} class={4} text={5} parent=0x{6:X}",
            pt.X, pt.Y, h.ToInt64(), GetDlgCtrlID(h), Class(h), Text(h), GetParent(h).ToInt64());
    }

    public static string TrayRect(int pid)
    {
        IntPtr tray = FindByClass(pid, "ProxySwitch.TrayHostWindow");
        if (tray == IntPtr.Zero) return "NO_TRAY_WINDOW";
        var id = new NOTIFYICONIDENTIFIER { cbSize = (uint)Marshal.SizeOf(typeof(NOTIFYICONIDENTIFIER)), hWnd = tray, uID = 1 };
        RECT r;
        int hr = Shell_NotifyIconGetRect(ref id, out r);
        return String.Format("hr=0x{0:X8} rect={1},{2},{3},{4}", hr, r.Left, r.Top, r.Right, r.Bottom);
    }
}
'@

if ($Action -eq 'exitapp') {
    $tray = [ProxySwitchUiProbe]::FindByClass($ProcessId, 'ProxySwitch.TrayHostWindow')
    if ($tray -eq [IntPtr]::Zero) { Write-Output 'NO_TRAY_WINDOW'; exit 2 }
    [ProxySwitchUiProbe]::PostMessage($tray, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
    Write-Output 'exit_requested'
    exit 0
}
if ($Action -eq 'trayrect') {
    Write-Output ([ProxySwitchUiProbe]::TrayRect($ProcessId))
    exit 0
}

$hwnd = [ProxySwitchUiProbe]::FindWindow($ProcessId)
if ($hwnd -eq [IntPtr]::Zero) {
    Write-Output "NO_WINDOW"
    exit 2
}
Write-Output ("HWND=0x{0:X}" -f $hwnd.ToInt64())

switch ($Action) {
    'list' {
        foreach ($line in ([ProxySwitchUiProbe]::ListChildren($hwnd) -split "`n")) {
            if ($line.Trim().Length -gt 0) { Write-Output $line }
        }
    }
    'snapshot' {
        if ([string]::IsNullOrWhiteSpace($Out)) { throw 'Out is required for snapshot' }
        $ok = [ProxySwitchUiProbe]::Snapshot($hwnd, $Out)
        Write-Output "snapshot=$ok path=$Out"
    }
    'click' {
        [ProxySwitchUiProbe]::Click($hwnd, $X, $Y)
        Write-Output "clicked=$X,$Y"
    }
    'settext' {
        $ok = [ProxySwitchUiProbe]::SetTextById($hwnd, $ControlId, $Value)
        Write-Output "settext=$ok id=$ControlId"
    }
    'hit' {
        Write-Output ([ProxySwitchUiProbe]::Hit($hwnd, $X, $Y))
    }
}
