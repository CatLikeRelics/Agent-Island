using System.Drawing;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows.Automation;
using Forms = System.Windows.Forms;

namespace AgentIsland.Peripherals;

internal sealed record DesktopMonitor(string Id, string Name, bool Primary, Rectangle Bounds);
internal sealed record TaskbarHost(nint Window, Rectangle Bounds, Rectangle Screen, int Dpi, bool Primary);
internal sealed record TaskbarLayout(int LastAppRight, Rectangle[] Occupied);

internal static class TaskbarPlacement
{
    public static DesktopMonitor? SelectMonitor(IReadOnlyList<DesktopMonitor> screens, string? preferred) =>
        screens.FirstOrDefault(screen => screen.Id == preferred)
        ?? screens.FirstOrDefault(screen => screen.Primary) ?? screens.FirstOrDefault();

    public static bool TryPlace(TaskbarHost host, TaskbarLayout layout, int gap, Size size, out Rectangle destination)
    {
        var bar = Rectangle.Intersect(host.Bounds, host.Screen);
        int left = layout.LastAppRight + Scale(gap, host.Dpi);
        destination = new Rectangle(left, bar.Top + (bar.Height - size.Height) / 2, size.Width, size.Height);
        Rectangle safe = Rectangle.FromLTRB(bar.Left, bar.Top, bar.Right - Scale(12, host.Dpi), bar.Bottom);
        return layout.LastAppRight > bar.Left && size.Width > 0 && size.Height > 0
            && safe.Contains(destination) && !layout.Occupied.Any(destination.IntersectsWith);
    }

    public static int Scale(int logical, int dpi) => (int)Math.Round(logical * dpi / 96d, MidpointRounding.AwayFromZero);
}

internal static class DesktopInventory
{
    public static DesktopMonitor[] Screens()
    {
        return Forms.Screen.AllScreens.Select((screen, index) =>
        {
            var monitor = new DisplayDevice { Size = Marshal.SizeOf<DisplayDevice>() };
            string name = $"屏幕 {DisplayNumber(screen.DeviceName, index + 1)}";
            string key = screen.DeviceName;
            // EDD_GET_DEVICE_INTERFACE_NAME returns the physical monitor interface path.
            if (EnumDisplayDevices(screen.DeviceName, 0, ref monitor, 1) && !string.IsNullOrWhiteSpace(monitor.DeviceId))
            {
                key = monitor.DeviceId;
                if (!string.IsNullOrWhiteSpace(monitor.Description)) name += $" · {monitor.Description}";
            }
            return new DesktopMonitor(Identity.Hash(key), name, screen.Primary, screen.Bounds);
        }).ToArray();
    }

    private static string DisplayNumber(string deviceName, int fallback)
    {
        int last = deviceName.LastIndexOf("DISPLAY", StringComparison.OrdinalIgnoreCase);
        return last >= 0 && int.TryParse(deviceName[(last + 7)..], out int number) ? number.ToString() : fallback.ToString();
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct DisplayDevice
    {
        public int Size;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Description;
        public uint Flags;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceId;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceKey;
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern bool EnumDisplayDevices(string name, uint device, ref DisplayDevice result, uint flags);
}

internal static class ShellTaskbar
{
    public static TaskbarHost? Find(DesktopMonitor screen)
    {
        TaskbarHost? match = null;
        _ = EnumWindows((window, _) =>
        {
            string type = ClassName(window);
            if (type is not ("Shell_TrayWnd" or "Shell_SecondaryTrayWnd")) return true;
            if (!GetWindowRect(window, out NativeRect raw)) return true;
            var bar = raw.Rectangle;
            var onScreen = Rectangle.Intersect(bar, screen.Bounds);
            // A partially off-screen auto-hide bar still belongs to the display. Validate
            // its visible height separately on every frame before showing the overlay.
            if (bar.Width <= bar.Height || onScreen.Width < bar.Width * 0.8
                || (Math.Abs(bar.Top - screen.Bounds.Top) > bar.Height && Math.Abs(bar.Bottom - screen.Bounds.Bottom) > bar.Height))
                return true;
            int dpi = (int)GetDpiForWindow(window);
            match = new(window, bar, screen.Bounds, dpi > 0 ? dpi : 96, screen.Primary);
            return false;
        }, nint.Zero);
        return match;
    }

    public static bool IsFullyVisible(TaskbarHost host)
    {
        if (!IsWindowVisible(host.Window) || !GetWindowRect(host.Window, out NativeRect live) || live.Rectangle != host.Bounds)
            return false;
        var visible = Rectangle.Intersect(host.Bounds, host.Screen);
        if (visible.Height < host.Bounds.Height - TaskbarPlacement.Scale(2, host.Dpi)) return false;
        nint front = GetForegroundWindow();
        if (front == nint.Zero || front == host.Window) return true;
        if (!GetWindowRect(front, out NativeRect rect)) return true;
        if (!rect.Rectangle.Contains(host.Screen)) return true;
        return ClassName(front) is "Progman" or "WorkerW" or "Shell_TrayWnd" or "Shell_SecondaryTrayWnd";
    }

    public static bool ShellOwns(Rectangle area, nint shell, nint overlay)
    {
        _ = GetWindowThreadProcessId(shell, out uint shellProcess);
        foreach (int x in new[] { area.Left, area.Left + area.Width / 2, area.Right - 1 })
        {
            nint child = WindowFromPoint(new NativePoint(x, area.Top + area.Height / 2));
            nint root = GetAncestor(child, 2);
            if (root == overlay) continue;
            _ = GetWindowThreadProcessId(child, out uint owner);
            if (root != shell || owner != shellProcess) return false;
        }
        return true;
    }

    public static TaskbarLayout? ReadLayout(TaskbarHost host)
    {
        try
        {
            var root = AutomationElement.FromHandle(host.Window);
            if (root is null) return null;
            var request = new CacheRequest { AutomationElementMode = AutomationElementMode.None, TreeScope = TreeScope.Element };
            request.Add(AutomationElement.IsOffscreenProperty);
            request.Add(AutomationElement.ClassNameProperty);
            request.Add(AutomationElement.AutomationIdProperty);
            request.Add(AutomationElement.ControlTypeProperty);
            request.Add(AutomationElement.BoundingRectangleProperty);
            var children = new List<ShellElement>();
            using (request.Activate())
            {
                var condition = new OrCondition(
                    new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Button),
                    new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.ListItem),
                    new PropertyCondition(AutomationElement.ClassNameProperty, "MSTaskListWClass"),
                    new PropertyCondition(AutomationElement.ClassNameProperty, "MSTaskSwWClass"),
                    new PropertyCondition(AutomationElement.ClassNameProperty, "TrayNotifyWnd"),
                    new PropertyCondition(AutomationElement.ClassNameProperty, "SystemTray.SystemTrayFrame"),
                    new PropertyCondition(AutomationElement.AutomationIdProperty, "SystemTrayIcon"),
                    new PropertyCondition(AutomationElement.AutomationIdProperty, "NotifyItemIcon"));
                foreach (AutomationElement child in root.FindAll(TreeScope.Descendants, condition))
                {
                    var info = child.Cached;
                    if (info.IsOffscreen) continue;
                    var rect = info.BoundingRectangle;
                    if (rect.IsEmpty || !double.IsFinite(rect.Left) || !double.IsFinite(rect.Top)
                        || !double.IsFinite(rect.Right) || !double.IsFinite(rect.Bottom)) continue;
                    Rectangle bounds = Rectangle.Round(new RectangleF((float)rect.Left, (float)rect.Top, (float)rect.Width, (float)rect.Height));
                    bounds.Intersect(host.Bounds);
                    if (bounds.Width <= 0 || bounds.Height <= 0) continue;
                    bool button = info.ControlType == ControlType.Button || info.ControlType == ControlType.ListItem;
                    children.Add(new(info.ClassName ?? "", info.AutomationId ?? "", button, bounds));
                }
            }
            return Identify(children, host);
        }
        catch (Exception error) when (error is ElementNotAvailableException or COMException or InvalidOperationException or ArgumentException)
        {
            return null;
        }
    }

    internal static TaskbarLayout? Identify(IReadOnlyList<ShellElement> children, TaskbarHost host)
    {
        bool IsTray(ShellElement child) => child.ClassName is "TrayNotifyWnd"
            || child.ClassName.StartsWith("SystemTray.", StringComparison.Ordinal)
            || child.Id is "SystemTrayIcon" or "NotifyItemIcon";
        var tray = children.Where(IsTray).Select(child => child.Bounds).ToList();
        nint nativeTray = FindWindowEx(host.Window, nint.Zero, "TrayNotifyWnd", null);
        if (nativeTray != nint.Zero && GetWindowRect(nativeTray, out NativeRect native)
            && (native.Rectangle.Width > 0 && native.Rectangle.Height > 0))
            tray.Add(native.Rectangle);

        var legacy = children.Where(child => child.ClassName is "MSTaskListWClass" or "MSTaskSwWClass").Select(child => child.Bounds).ToArray();
        var buttons = children.Where(child => child.Button && !IsTray(child)).ToArray();
        var apps = buttons.Where(child => child.ClassName.Contains("TaskListButton", StringComparison.Ordinal)
            || child.Id.StartsWith("Appid:", StringComparison.OrdinalIgnoreCase)
            || (!IsShellButton(child.Id) && legacy.Any(parent => parent.Contains(child.Bounds)))).ToArray();
        if (apps.Length == 0 || (host.Primary && tray.Count == 0)) return null;
        int right = apps.Max(item => item.Bounds.Right);
        return new(right, buttons.Select(item => item.Bounds).Concat(tray).Concat(EmbeddedWindows(host)).ToArray());
    }

    private static List<Rectangle> EmbeddedWindows(TaskbarHost host)
    {
        var occupied = new List<Rectangle>();
        _ = GetWindowThreadProcessId(host.Window, out uint shellProcess);
        _ = EnumChildWindows(host.Window, (child, context) =>
        {
            if (GetParent(child) != host.Window || !IsWindowVisible(child)) return true;
            _ = GetWindowThreadProcessId(child, out uint owner);
            if (owner == shellProcess || !GetWindowRect(child, out NativeRect rect)) return true;
            var bounds = Rectangle.Intersect(rect.Rectangle, host.Bounds);
            if (bounds.Width > 0 && bounds.Height > 0) occupied.Add(bounds);
            return true;
        }, nint.Zero);
        return occupied;
    }

    private static bool IsShellButton(string id) => id is "StartButton" or "SearchButton" or "TaskViewButton"
        or "OverflowButton" or "WidgetsButton" or "TaskbarOverflowButton";

    private static string ClassName(nint window)
    {
        var name = new StringBuilder(128);
        _ = GetClassName(window, name, name.Capacity);
        return name.ToString();
    }

    internal sealed record ShellElement(string ClassName, string Id, bool Button, Rectangle Bounds);
    [StructLayout(LayoutKind.Sequential)]
    private struct NativeRect
    {
        public int Left, Top, Right, Bottom;
        public readonly Rectangle Rectangle => Rectangle.FromLTRB(Left, Top, Right, Bottom);
    }
    [StructLayout(LayoutKind.Sequential)]
    private readonly record struct NativePoint(int X, int Y);
    private delegate bool EnumWindowsProc(nint window, nint data);
    [DllImport("user32.dll")] private static extern bool EnumWindows(EnumWindowsProc callback, nint data);
    [DllImport("user32.dll")] private static extern bool EnumChildWindows(nint parent, EnumWindowsProc callback, nint data);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetClassName(nint window, StringBuilder name, int capacity);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern nint FindWindowEx(nint parent, nint after, string className, string? title);
    [DllImport("user32.dll")] private static extern bool GetWindowRect(nint window, out NativeRect rect);
    [DllImport("user32.dll")] private static extern bool IsWindowVisible(nint window);
    [DllImport("user32.dll")] private static extern uint GetDpiForWindow(nint window);
    [DllImport("user32.dll")] private static extern nint GetForegroundWindow();
    [DllImport("user32.dll")] private static extern nint WindowFromPoint(NativePoint point);
    [DllImport("user32.dll")] private static extern nint GetAncestor(nint window, uint flags);
    [DllImport("user32.dll")] private static extern nint GetParent(nint window);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(nint window, out uint processId);
}
