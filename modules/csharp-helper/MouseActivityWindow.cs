using System.Runtime.InteropServices;
using System.Text;
using Forms = System.Windows.Forms;

namespace AgentIsland.Peripherals;

internal sealed class MouseActivityWindow : Forms.NativeWindow, IDisposable
{
    private const uint InputSink = 0x00000100;
    private const uint DeviceNotify = 0x00002000;
    private const uint Remove = 0x00000001;
    private const uint InputHeader = 0x10000005;
    private const uint DeviceName = 0x20000007;
    private const int Input = 0x00ff;
    private const int DeviceChange = 0x00fe;
    private readonly Dictionary<nint, (string? Path, long LastSignal)> devices = [];
    private readonly Action<string> onActivity;
    private readonly bool registered;

    public MouseActivityWindow(Action<string> onActivity)
    {
        this.onActivity = onActivity;
        CreateHandle(new Forms.CreateParams { Parent = new nint(-3) });
        registered = Register(InputSink | DeviceNotify, Handle);
    }

    protected override void WndProc(ref Forms.Message message)
    {
        if (message.Msg == DeviceChange) devices.Remove(message.LParam);
        else if (message.Msg == Input) ReadActivity(message.LParam);
        base.WndProc(ref message);
    }

    private void ReadActivity(nint input)
    {
        // Only identify the source of mouse activity. The input payload is never read.
        uint size = (uint)Marshal.SizeOf<RawHeader>();
        if (GetRawInputData(input, InputHeader, out var header, ref size, size) != size
            || header.Type != 0 || header.Device == 0) return;
        long now = Environment.TickCount64;
        if (!devices.TryGetValue(header.Device, out var device))
            device = (FindPath(header.Device), now - 250);
        if (now - device.LastSignal < 250) return;
        devices[header.Device] = (device.Path, now);
        if (device.Path is { } path) onActivity(path);
    }

    private static string? FindPath(nint device)
    {
        uint chars = 0;
        if (GetRawInputDeviceInfo(device, DeviceName, null, ref chars) == uint.MaxValue || chars is 0 or > 32768) return null;
        var name = new StringBuilder((int)chars);
        return GetRawInputDeviceInfo(device, DeviceName, name, ref chars) == uint.MaxValue ? null : name.ToString();
    }

    private static bool Register(uint flags, nint handle)
    {
        var mouse = new RawDevice { UsagePage = 1, Usage = 2, Flags = flags, Target = handle };
        return RegisterRawInputDevices(ref mouse, 1, (uint)Marshal.SizeOf<RawDevice>());
    }

    public void Dispose()
    {
        if (registered) Register(Remove, 0);
        DestroyHandle();
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct RawHeader { public uint Type, Size; public nint Device, WParam; }
    [StructLayout(LayoutKind.Sequential)]
    private struct RawDevice { public ushort UsagePage, Usage; public uint Flags; public nint Target; }
    [DllImport("user32.dll")] private static extern uint GetRawInputData(nint input, uint command, out RawHeader data, ref uint size, uint headerSize);
    [DllImport("user32.dll", EntryPoint = "GetRawInputDeviceInfoW", CharSet = CharSet.Unicode)] private static extern uint GetRawInputDeviceInfo(nint device, uint command, StringBuilder? data, ref uint size);
    [DllImport("user32.dll")] private static extern bool RegisterRawInputDevices(ref RawDevice devices, uint count, uint size);
}
