using System.Buffers.Binary;
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Win32.SafeHandles;

namespace AgentIsland.Peripherals;

internal enum ReportType { Input, Output, Feature }

internal sealed record HidReports(int Maximum, IReadOnlyDictionary<byte, int?> Lengths)
{
    public bool Proves(byte id, int size) => Lengths.TryGetValue(id, out int? actual) && actual == size;
}

internal sealed record HidCollection(
    string Path, string Instance, string Bus, string Product, string SystemName,
    ushort Vendor, ushort Pid, ushort Version, ushort UsagePage, ushort Usage,
    HidReports Input, HidReports Output, HidReports Feature)
{
    public string Id => Identity.Hash(Instance);
    public string Hardware => $"{Vendor:X4}:{Pid:X4}";
    public bool IsDesktopInput => UsagePage == 1 && Usage is 2 or 6;
}

internal static class HidInventory
{
    private const int HidSuccess = 0x00110000;
    private const int CapabilitySize = 72;
    private const uint AccessReadWrite = 0xC0000000;
    private const uint Overlapped = 0x40000000;

    public static IReadOnlyList<HidCollection> Enumerate()
    {
        HidD_GetHidGuid(out Guid hid);
        nint list = SetupDiGetClassDevs(ref hid, nint.Zero, nint.Zero, 0x12);
        if (list == new nint(-1)) return [];
        var collections = new List<HidCollection>();
        try
        {
            for (uint index = 0; index < 1024; index++)
            {
                var item = new InterfaceData { Size = Marshal.SizeOf<InterfaceData>() };
                if (!SetupDiEnumDeviceInterfaces(list, nint.Zero, ref hid, index, ref item)) break;
                _ = SetupDiGetDeviceInterfaceDetail(list, ref item, nint.Zero, 0, out uint size, nint.Zero);
                if (size is < 8 or > 32768) continue;
                var info = new DeviceInfo { Size = Marshal.SizeOf<DeviceInfo>() };
                nint detail = Marshal.AllocHGlobal((int)size);
                try
                {
                    Marshal.WriteInt32(detail, nint.Size == 8 ? 8 : 6);
                    if (!SetupDiGetDeviceInterfaceDetail(list, ref item, detail, size, out _, ref info)) continue;
                    string? path = Marshal.PtrToStringUni(detail + 4);
                    if (path is null) continue;
                    var collection = Inspect(path, info.DevInst, ReadName(list, ref info));
                    if (collection is not null) collections.Add(collection);
                }
                finally { Marshal.FreeHGlobal(detail); }
            }
            return collections;
        }
        finally { _ = SetupDiDestroyDeviceInfoList(list); }
    }

    private static HidCollection? Inspect(string path, uint devInst, string systemName)
    {
        using var device = CreateFile(path, 0, 3, nint.Zero, 3, 0, nint.Zero);
        if (device.IsInvalid) return null;
        var attrs = new Attributes { Size = Marshal.SizeOf<Attributes>() };
        if (!HidD_GetAttributes(device, ref attrs) || !HidD_GetPreparsedData(device, out nint data)) return null;
        try
        {
            if (HidP_GetCaps(data, out Caps caps) != HidSuccess) return null;
            if (caps.Page != 1 || caps.Usage is not (2 or 6))
                if (attrs.Vendor is not (0x1532 or 0x373b or 0x3837)
                    && !(attrs.Vendor == 0x320f && attrs.Product is 0x5055 or 0x5088 && caps.Page == 0xff1c && caps.Usage == 0x92))
                    return null;
            var physical = PhysicalInstance(devInst, attrs.Vendor, attrs.Product);
            if (physical is null) return null;
            var productBuffer = new byte[512];
            string product = HidD_GetProductString(device, productBuffer, productBuffer.Length) ? DecodeString(productBuffer) : "";
            return new(path, physical.Value.Id, physical.Value.Bus, product, systemName,
                attrs.Vendor, attrs.Product, attrs.Version, caps.Page, caps.Usage,
                Describe(data, ReportType.Input, caps.Input, caps.InputValues, caps.InputButtons),
                Describe(data, ReportType.Output, caps.Output, caps.OutputValues, caps.OutputButtons),
                Describe(data, ReportType.Feature, caps.Feature, caps.FeatureValues, caps.FeatureButtons));
        }
        finally { _ = HidD_FreePreparsedData(data); }
    }

    private static (string Id, string Bus)? PhysicalInstance(uint devInst, ushort vendor, ushort pid)
    {
        string usb = $"USB\\VID_{vendor:X4}&PID_{pid:X4}";
        string? bluetooth = null;
        for (int depth = 0; depth < 16; depth++)
        {
            var value = new StringBuilder(512);
            if (CM_Get_Device_ID(devInst, value, value.Capacity, 0) == 0)
            {
                string instance = value.ToString().ToUpperInvariant();
                int separator = instance.IndexOf('\\', usb.Length > instance.Length ? instance.Length : usb.Length);
                if (instance.StartsWith(usb, StringComparison.Ordinal) && separator >= usb.Length
                    && !instance.AsSpan(0, separator).Contains("&MI_", StringComparison.Ordinal))
                    return (instance, "USB");
                if (instance.StartsWith("BTHENUM\\DEV_", StringComparison.Ordinal)
                    || instance.StartsWith("BTHLEDEVICE\\", StringComparison.Ordinal))
                    bluetooth = instance;
            }
            if (CM_Get_Parent(out devInst, devInst, 0) != 0) break;
        }
        return bluetooth is null ? null : (bluetooth, "蓝牙");
    }

    private static HidReports Describe(nint data, ReportType type, int maximum, ushort values, ushort buttons)
    {
        var lengths = new Dictionary<byte, int?>();
        if (maximum <= 0 || values > 512 || buttons > 512) return new(maximum, lengths);
        var valueCaps = new byte[values * CapabilitySize];
        var buttonCaps = new byte[buttons * CapabilitySize];
        if (values > 0 && HidP_GetValueCaps(type, valueCaps, ref values, data) != HidSuccess) return new(maximum, lengths);
        if (buttons > 0 && HidP_GetButtonCaps(type, buttonCaps, ref buttons, data) != HidSuccess) return new(maximum, lengths);
        var bits = new Dictionary<byte, int>();
        for (int i = 0; i < values; i++)
        {
            var value = valueCaps.AsSpan(i * CapabilitySize, CapabilitySize);
            if (value[3] != 0) continue; // HID aliases describe the same fields.
            int width = BinaryPrimitives.ReadUInt16LittleEndian(value[18..]);
            int count = BinaryPrimitives.ReadUInt16LittleEndian(value[20..]);
            if (width is <= 0 or > 64 || count is <= 0 or > 4096) return new(maximum, lengths);
            bits[value[2]] = bits.GetValueOrDefault(value[2]) + width * count;
        }
        var buttonIds = new HashSet<byte>();
        for (int i = 0; i < buttons; i++) buttonIds.Add(buttonCaps[i * CapabilitySize + 2]);
        byte[] ids = bits.Keys.Concat(buttonIds).Distinct().ToArray();
        foreach (byte id in ids)
        {
            if (HidP_InitializeReportForID(type, id, data, new byte[maximum], maximum) != HidSuccess) continue;
            // A single ID must occupy the direction's advertised length. For mixed vendor
            // reports only accept complete, byte-aligned value fields without button packing.
            if (ids.Length == 1) lengths[id] = maximum;
            else if (!buttonIds.Contains(id) && bits[id] % 8 == 0 && bits[id] / 8 + 1 <= maximum)
                lengths[id] = bits[id] / 8 + 1;
        }
        return new(maximum, lengths);
    }

    private static string ReadName(nint list, ref DeviceInfo info)
    {
        var data = new byte[512];
        return SetupDiGetDeviceRegistryProperty(list, ref info, 12, out _, data, data.Length, out _)
            || SetupDiGetDeviceRegistryProperty(list, ref info, 0, out _, data, data.Length, out _)
            ? DecodeString(data) : "";
    }

    private static string DecodeString(byte[] data) => Encoding.Unicode.GetString(data).Split('\0')[0].Trim();

    public static SafeFileHandle OpenIo(HidCollection collection, bool async) =>
        CreateFile(collection.Path, AccessReadWrite, 3, nint.Zero, 3, async ? Overlapped : 0, nint.Zero);

    public static SafeFileHandle OpenFeature(HidCollection collection)
    {
        var device = OpenIo(collection, async: false);
        if (!device.IsInvalid) return device;
        device.Dispose();
        // Windows may reserve ordinary mouse/keyboard input while still allowing feature IOCTLs.
        return CreateFile(collection.Path, 0, 3, nint.Zero, 3, 0, nint.Zero);
    }

    public static bool FlushInputQueue(SafeFileHandle device) => HidD_FlushQueue(device);

    public static byte[]? FeatureExchange(SafeFileHandle device, HidCollection collection, byte[] request,
        int settleMilliseconds = 35, Func<byte[], bool>? pending = null)
    {
        var output = new byte[collection.Feature.Maximum];
        request.CopyTo(output, 0);
        if (!HidD_SetFeature(device, output, output.Length)) return null;
        Thread.Sleep(settleMilliseconds);
        for (int attempt = 0; attempt < (pending is null ? 1 : 3); attempt++)
        {
            var input = new byte[output.Length];
            input[0] = request[0];
            if (!HidD_GetFeature(device, input, input.Length)) return null;
            if (pending?.Invoke(input) != true) return input[..request.Length];
            if (attempt < 2) Thread.Sleep(20);
        }
        return null;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct InterfaceData { public int Size; public Guid Class; public uint Flags; public nint Reserved; }
    [StructLayout(LayoutKind.Sequential)]
    private struct DeviceInfo { public int Size; public Guid Class; public uint DevInst; public nint Reserved; }
    [StructLayout(LayoutKind.Sequential)]
    private struct Attributes { public int Size; public ushort Vendor, Product, Version; }
    [StructLayout(LayoutKind.Sequential)]
    private struct Caps
    {
        public ushort Usage, Page, Input, Output, Feature;
        [MarshalAs(UnmanagedType.ByValArray, SizeConst = 17)] public ushort[] Reserved;
        public ushort Links, InputButtons, InputValues, InputData, OutputButtons, OutputValues, OutputData, FeatureButtons, FeatureValues, FeatureData;
    }

    [DllImport("setupapi.dll", CharSet = CharSet.Unicode)] private static extern nint SetupDiGetClassDevs(ref Guid guid, nint enumerator, nint parent, uint flags);
    [DllImport("setupapi.dll", SetLastError = true)] private static extern bool SetupDiEnumDeviceInterfaces(nint list, nint device, ref Guid guid, uint index, ref InterfaceData item);
    [DllImport("setupapi.dll", EntryPoint = "SetupDiGetDeviceInterfaceDetailW", SetLastError = true)] private static extern bool SetupDiGetDeviceInterfaceDetail(nint list, ref InterfaceData item, nint details, uint size, out uint needed, nint info);
    [DllImport("setupapi.dll", EntryPoint = "SetupDiGetDeviceInterfaceDetailW", SetLastError = true)] private static extern bool SetupDiGetDeviceInterfaceDetail(nint list, ref InterfaceData item, nint details, uint size, out uint needed, ref DeviceInfo info);
    [DllImport("setupapi.dll", CharSet = CharSet.Unicode)] private static extern bool SetupDiGetDeviceRegistryProperty(nint list, ref DeviceInfo info, uint property, out uint type, [Out] byte[] buffer, int size, out int needed);
    [DllImport("setupapi.dll")] private static extern bool SetupDiDestroyDeviceInfoList(nint list);
    [DllImport("cfgmgr32.dll", EntryPoint = "CM_Get_Device_IDW", CharSet = CharSet.Unicode)] private static extern int CM_Get_Device_ID(uint devInst, StringBuilder buffer, int size, uint flags);
    [DllImport("cfgmgr32.dll")] private static extern int CM_Get_Parent(out uint parent, uint devInst, uint flags);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] private static extern SafeFileHandle CreateFile(string path, uint access, uint share, nint security, uint disposition, uint flags, nint template);
    [DllImport("hid.dll")] private static extern void HidD_GetHidGuid(out Guid guid);
    [DllImport("hid.dll")] [return: MarshalAs(UnmanagedType.U1)] private static extern bool HidD_GetAttributes(SafeFileHandle device, ref Attributes attrs);
    [DllImport("hid.dll")] [return: MarshalAs(UnmanagedType.U1)] private static extern bool HidD_GetProductString(SafeFileHandle device, [Out] byte[] buffer, int size);
    [DllImport("hid.dll")] [return: MarshalAs(UnmanagedType.U1)] private static extern bool HidD_GetPreparsedData(SafeFileHandle device, out nint data);
    [DllImport("hid.dll")] [return: MarshalAs(UnmanagedType.U1)] private static extern bool HidD_FreePreparsedData(nint data);
    [DllImport("hid.dll")] private static extern int HidP_GetCaps(nint data, out Caps caps);
    [DllImport("hid.dll")] private static extern int HidP_GetValueCaps(ReportType type, [Out] byte[] values, ref ushort count, nint data);
    [DllImport("hid.dll")] private static extern int HidP_GetButtonCaps(ReportType type, [Out] byte[] buttons, ref ushort count, nint data);
    [DllImport("hid.dll")] private static extern int HidP_InitializeReportForID(ReportType type, byte id, nint data, [Out] byte[] report, int size);
    [DllImport("hid.dll")] [return: MarshalAs(UnmanagedType.U1)] private static extern bool HidD_FlushQueue(SafeFileHandle device);
    [DllImport("hid.dll")] [return: MarshalAs(UnmanagedType.U1)] private static extern bool HidD_SetFeature(SafeFileHandle device, byte[] buffer, int size);
    [DllImport("hid.dll")] [return: MarshalAs(UnmanagedType.U1)] private static extern bool HidD_GetFeature(SafeFileHandle device, [In, Out] byte[] buffer, int size);
}
