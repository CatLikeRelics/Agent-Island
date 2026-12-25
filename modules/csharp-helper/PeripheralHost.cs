using System.Collections.Concurrent;
using System.IO;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using Forms = System.Windows.Forms;

namespace AgentIsland.Peripherals;

internal static class Identity
{
    public static string Hash(string value) =>
        Convert.ToHexStringLower(SHA256.HashData(Encoding.UTF8.GetBytes(value.ToUpperInvariant())));
}

internal static class JsonFormat
{
    public static readonly JsonSerializerOptions Options = new(JsonSerializerDefaults.Web);
    public static void Write<T>(T value) => Console.WriteLine(JsonSerializer.Serialize(value, Options));
}

internal sealed record DisplayOptions(bool Enabled = false, string? MonitorId = null, int Gap = 8,
    string Style = "ring", string Color = "#3A9960");
internal sealed record DeviceOptions(string? Name, bool Visible, string Model, string Connection, bool Supported, string? Color = null);
internal sealed record Preferences(DisplayOptions Display, Dictionary<string, DeviceOptions> Devices, Dictionary<string, string>? DeviceAliases = null)
{
    public static readonly Preferences Defaults = new(new(), new(StringComparer.Ordinal));
}
internal sealed record MainSettings(string Theme = "glass");
internal sealed record AppConfig(Preferences? Peripherals, MainSettings? Settings);
internal sealed record PeripheralDevice(string Id, string Model, string Connection, string Receiver, bool Supported,
    string Status, int? Percent = null, bool? Charging = null, DateTimeOffset? SampledAt = null, string? BatteryHint = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string[]? InstanceIds = null, bool Stale = false);
internal sealed record PeripheralMonitor(string Id, string Name, bool Primary);
internal sealed record Snapshot(PeripheralMonitor[] Monitors, PeripheralDevice[] Devices, string? ActiveMonitorId, string TaskbarStatus);
internal sealed record PanelEntry(string Name, string Status, int? Percent, bool? Charging, string? Color = null, bool Stale = false)
{
    public bool IsCharging => !Stale && Status == "online" && Percent.HasValue && Charging == true;
}

internal sealed class ConfigReader(string path)
{
    private (DateTime, long)? lastFile;
    public AppConfig Current { get; private set; } = new(null, null);

    public void Refresh()
    {
        try
        {
            var file = new FileInfo(path);
            if (!file.Exists) return;
            var stamp = (file.LastWriteTimeUtc, file.Length);
            if (lastFile == stamp) return;
            using var stream = File.Open(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
            if (JsonSerializer.Deserialize<AppConfig>(stream, JsonFormat.Options) is { } config)
            {
                Current = config;
                lastFile = stamp;
            }
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or JsonException) { }
    }
}

internal sealed class DeviceInventory(BatteryCache cache,
    Func<IReadOnlyList<HidCollection>>? enumerate = null,
    Func<HidCollection, Protocol, CancellationToken, Task<Reading>>? read = null)
{
    private sealed class Tracked(PeripheralDevice device)
    {
        public PeripheralDevice Device { get; set; } = device;
        public HidCollection? Channel { get; init; }
        public Protocol? Protocol { get; init; }
        public Task<Reading>? Pending { get; set; }
        public BatterySample? Sample { get; set; }
        public string? MouseId { get; set; }
        public bool RetryingWake { get; set; }
        public long NextWake { get; set; }
        public long NextRead { get; set; }
    }

    private readonly Dictionary<string, Tracked> known = new(StringComparer.Ordinal);
    private IReadOnlyDictionary<string, string> mousePaths = new Dictionary<string, string>();
    private IReadOnlyDictionary<string, string>? aliases;
    private readonly ConcurrentDictionary<string, long> activity = new(StringComparer.Ordinal);

    public void SetAliases(IReadOnlyDictionary<string, string>? value) => Volatile.Write(ref aliases, value);

    public void MouseMoved(string path)
    {
        if (Volatile.Read(ref mousePaths).TryGetValue(MouseInterfaceKey(path), out var id))
            activity[id] = Environment.TickCount64;
    }

    internal static string MouseInterfaceKey(string path)
    {
        // Windows Raw Input reports the mouse interface class, whereas the
        // matching SetupAPI path reports HID. Preserve the exact instance and collection.
        int separator = path.LastIndexOf('#');
        if (separator < 0) return path;
        ReadOnlySpan<char> interfaceClass = path.AsSpan(separator + 1);
        return interfaceClass.Equals("{378de44c-56ef-11d1-bc8c-00a0c91405dd}", StringComparison.OrdinalIgnoreCase)
            || interfaceClass.Equals("{4d1e55b2-f16f-11cf-88cb-001111000030}", StringComparison.OrdinalIgnoreCase)
            ? path[..separator] : path;
    }

    public Task Run(Action<PeripheralDevice[]> publish, CancellationToken token) => Task.Run(async () =>
    {
        Task<IReadOnlyList<HidCollection>>? inventory = null;
        var readBattery = read ?? BatteryProtocols.ReadAsync;
        long nextInventory = 0;
        IReadOnlyDictionary<string, string>? publishedAliases = null;
        while (!token.IsCancellationRequested)
        {
            long now = Environment.TickCount64;
            var currentAliases = Volatile.Read(ref aliases);
            bool changed = !ReferenceEquals(currentAliases, publishedAliases);
            if (inventory?.IsCompleted == true)
            {
                if (inventory.IsCompletedSuccessfully) changed |= Reconcile(inventory.Result, currentAliases);
                else _ = inventory.Exception;
                inventory = null;
                nextInventory = now + 1000;
            }
            if (inventory is null && now >= nextInventory)
                inventory = Task.Run(enumerate ?? HidInventory.Enumerate, token);

            foreach (var item in known.Values)
            {
                if (item.Channel is not { } channel || item.Protocol is not { } protocol) continue;
                if (item.Pending?.IsCompleted == true)
                {
                    var result = item.Pending.IsCompletedSuccessfully ? item.Pending.Result : new Reading("unknown");
                    _ = item.Pending.Exception;
                    item.Pending = null;
                    item.MouseId = result.MouseId ?? item.MouseId;
                    (item.Device, item.Sample) = ApplyReading(item.Device, result with { MouseId = item.MouseId }, item.Sample, DateTimeOffset.UtcNow);
                    if (item.Device is { Status: "online", Percent: not null } && item.Sample is { } fresh)
                        cache.Save(item.Device.Id, fresh);
                    int delay = item.Device.Status == "online" ? 5000 : item.RetryingWake ? 1500 : 4000;
                    item.NextRead = now + delay;
                    item.RetryingWake = false;
                    changed = true;
                }
                string id = item.Device.Id;
                bool wake = item.Device.Status != "online" && now >= item.NextWake
                    && activity.TryGetValue(id, out long lastMove) && now - lastMove <= 1500;
                if (item.Pending is null && (now >= item.NextRead || wake))
                {
                    activity.TryRemove(id, out _);
                    item.RetryingWake = wake;
                    if (wake) item.NextWake = now + 5000;
                    item.Pending = Task.Run(() => readBattery(channel, protocol, token), token);
                }
            }
            if (changed)
            {
                publish(CollapseConnections(known.Values.Select(row => (row.Device, row.MouseId)), currentAliases)
                    .OrderBy(row => row.Status == "offline")
                    .ThenByDescending(row => row.Supported).ThenBy(row => row.Model, StringComparer.OrdinalIgnoreCase)
                    .ThenBy(row => row.Id, StringComparer.Ordinal).ToArray());
                publishedAliases = currentAliases;
            }
            await Task.Delay(100, token).ConfigureAwait(false);
        }
    }, token);

    private bool Reconcile(IReadOnlyList<HidCollection> collections, IReadOnlyDictionary<string, string>? currentAliases)
    {
        var present = new HashSet<string>(StringComparer.Ordinal);
        var paths = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        bool changed = false;
        foreach (var group in collections.GroupBy(channel => channel.Id).Take(96))
        {
            var channels = group.ToArray();
            var selected = BatteryProtocols.Select(channels);
            var first = selected?.Channel ?? channels.FirstOrDefault(channel => channel.IsDesktopInput) ?? channels[0];
            present.Add(group.Key);
            if (selected is not null)
            {
                foreach (var channel in channels.Where(channel => channel.UsagePage == 1 && channel.Usage == 2))
                    paths[MouseInterfaceKey(channel.Path)] = group.Key;
            }
            if (known.TryGetValue(group.Key, out var previous) && previous.Device.Status != "offline"
                && previous.Channel?.Path == selected?.Channel.Path && previous.Protocol == selected?.Protocol) continue;

            string model = selected?.Protocol.Model ?? ProductName(first);
            string bus = selected?.Protocol.Connection ?? (first.Hardware == "320F:5088" ? "2.4G" : first.Bus);
            string receiver = first.Version == 0 ? first.Hardware : $"{first.Hardware} · rev {first.Version:X4}";
            var device = new PeripheralDevice(group.Key, model, bus, receiver, selected is not null,
                selected is null ? "unsupported" : "unknown", BatteryHint: selected is null ? MissingBatteryChannel(first) : null);
            var mouseId = cache.Find(group.Key, null)?.MouseId ?? previous?.MouseId ?? currentAliases?.GetValueOrDefault(group.Key);
            var sample = selected is null ? null : cache.Find(group.Key, mouseId);
            if (sample is not null) (device, _) = ApplyReading(device, new Reading("unknown"), sample, DateTimeOffset.UtcNow);
            known[group.Key] = new Tracked(device)
            {
                Channel = selected?.Channel, Protocol = selected?.Protocol, MouseId = mouseId, Sample = sample,
            };
            changed = true;
        }
        foreach (var (id, item) in known.ToArray())
        {
            if (present.Contains(id)) continue;
            activity.TryRemove(id, out _);
            if (known.Count > 96) { known.Remove(id); changed = true; }
            else if (item.Device.Status != "offline")
            {
                known[id] = new Tracked(Offline(item.Device)) { MouseId = item.MouseId };
                changed = true;
            }
        }
        Volatile.Write(ref mousePaths, paths);
        return changed;
    }

    internal static IEnumerable<PeripheralDevice> CollapseConnections(IEnumerable<(PeripheralDevice Device, string? MouseId)> rows,
        IReadOnlyDictionary<string, string>? aliases)
    {
        var groups = rows.GroupBy(row => row.MouseId ?? aliases?.GetValueOrDefault(row.Device.Id) ?? row.Device.Id);
        foreach (var group in groups)
        {
            var preferred = group.Select(row => row.Device).OrderByDescending(device => device.Percent.HasValue && !device.Stale)
                .ThenByDescending(device => device.Percent.HasValue)
                .ThenBy(device => device.Status == "offline")
                .ThenByDescending(device => device.Connection == "USB 有线").First();
            if (group.Key == preferred.Id) { yield return preferred; continue; }
            // Only present or previously confirmed physical instances are aliases.
            // Prefer the currently active transport when choosing old preferences.
            yield return preferred with
            {
                Id = group.Key,
                InstanceIds = new[] { preferred.Id }.Concat(group.Select(row => row.Device.Id)).Distinct().ToArray(),
            };
        }
    }

    internal static PeripheralDevice Offline(PeripheralDevice previous) =>
        previous with { Status = "offline", Percent = null, Charging = null, SampledAt = null, BatteryHint = null, Stale = false };

    internal static (PeripheralDevice Device, BatterySample? LastSample) ApplyReading(
        PeripheralDevice descriptor, Reading reading, BatterySample? lastSample, DateTimeOffset now)
    {
        bool fresh = reading.Status == "online" && reading.Percent.HasValue;
        if (fresh) lastSample = new(reading.Percent!.Value, now, reading.MouseId);
        bool useLast = lastSample is not null && reading.Status is "timeout" or "sleeping" or "unknown";
        var displayed = fresh || useLast ? lastSample : null;
        return (descriptor with
        {
            Status = reading.Status, Percent = displayed?.Percent, Charging = fresh ? reading.Charging : null,
            SampledAt = displayed?.At, Stale = useLast,
            BatteryHint = displayed is null && descriptor.Connection == "2.4G" && reading.Status is "timeout" or "sleeping"
                ? "接收器已连接，尚未收到电量。请唤醒设备并确认它处于 2.4G 模式。"
                : null,
        }, lastSample);
    }

    private static string ProductName(HidCollection channel)
    {
        if (!string.IsNullOrWhiteSpace(channel.Product)) return channel.Product;
        if (!string.IsNullOrWhiteSpace(channel.SystemName)) return channel.SystemName;
        return $"HID 设备 {channel.Hardware}";
    }

    private static string MissingBatteryChannel(HidCollection channel) => channel.Hardware switch
    {
        "1532:0529" => "USB 声卡未提供外设电量。",
        "514C:4155" => "当前只检测到通用 HID 输入，无法读取电量。",
        "320F:5055" or "320F:5088" => "当前未检测到键盘的电量接口。",
        _ => "当前设备或连接方式尚未匹配到可读取的电量接口。",
    };
}

internal sealed class PeripheralHost(string configPath) : Forms.ApplicationContext
{
    private readonly CancellationTokenSource stopping = new();
    private readonly ConfigReader config = new(configPath);
    private readonly DeviceInventory inventory = new(new BatteryCache(Path.ChangeExtension(configPath, "battery-cache.json")));
    private readonly TaskbarOverlay overlay = new();
    private readonly Forms.Timer timer = new() { Interval = 150 };
    private MouseActivityWindow? mouseActivity;
    private Task? readLoop;
    private PeripheralDevice[]? nextDevices;
    private DesktopMonitor[] monitors = [];
    private PeripheralDevice[] devices = [];
    private DateTimeOffset afterMonitorScan;
    private DateTimeOffset afterReport;

    public void Start()
    {
        _ = Task.Run(() =>
        {
            try { while (Console.In.ReadLine() is not null) { } }
            catch (IOException) { }
            stopping.Cancel();
        });
        mouseActivity = new MouseActivityWindow(inventory.MouseMoved);
        timer.Tick += Tick;
        timer.Start();
        Tick(this, EventArgs.Empty);
    }

    private void Tick(object? sender, EventArgs args)
    {
        if (stopping.IsCancellationRequested) { ExitThread(); return; }
        config.Refresh();
        var now = DateTimeOffset.UtcNow;
        if (now >= afterMonitorScan)
        {
            monitors = DesktopInventory.Screens();
            afterMonitorScan = now.AddSeconds(1);
        }
        Preferences preferences = config.Current.Peripherals ?? Preferences.Defaults;
        inventory.SetAliases(preferences.DeviceAliases);
        if (readLoop is null || readLoop.IsCompleted)
        {
            _ = readLoop?.Exception;
            readLoop = inventory.Run(readings => Interlocked.Exchange(ref nextDevices, readings), stopping.Token);
        }
        if (Interlocked.Exchange(ref nextDevices, null) is { } readings)
        {
            devices = readings;
            afterReport = now;
        }
        var display = preferences.Display ?? new DisplayOptions();
        var screen = TaskbarPlacement.SelectMonitor(monitors, display.MonitorId);
        string status = overlay.Update(screen, display, PanelEntries(preferences, devices), config.Current.Settings?.Theme == "light", now);
        if (now < afterReport) return;
        afterReport = now.AddSeconds(1);
        try
        {
            JsonFormat.Write(new Snapshot(monitors.Select(screen => new PeripheralMonitor(screen.Id, screen.Name, screen.Primary)).ToArray(),
                devices, screen?.Id, status));
        }
        catch (IOException) { ExitThread(); }
    }

    internal static PanelEntry[] PanelEntries(Preferences preferences, IReadOnlyList<PeripheralDevice> devices)
    {
        var selected = new List<PanelEntry>();
        var overrides = preferences.Devices ?? Preferences.Defaults.Devices;
        var absorbed = new HashSet<string>(preferences.DeviceAliases?.Keys.AsEnumerable() ?? []);
        foreach (var device in devices)
        {
            overrides.TryGetValue(device.Id, out var entry);
            foreach (string instance in device.InstanceIds ?? [])
            {
                absorbed.Add(instance);
                if (entry is null && preferences.DeviceAliases?.ContainsKey(instance) != true)
                    overrides.TryGetValue(instance, out entry);
            }
            if (entry?.Visible ?? device.Supported)
                selected.Add(new(entry?.Name ?? device.Model, device.Status, device.Percent, device.Charging, entry?.Color, device.Stale));
        }
        foreach (var (id, entry) in overrides)
            if (entry.Visible && !absorbed.Contains(id) && !devices.Any(device => device.Id == id))
                selected.Add(new(entry.Name ?? entry.Model, "offline", null, null, entry.Color));
        return selected.ToArray();
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            timer.Dispose();
            mouseActivity?.Dispose();
            overlay.Dispose();
            stopping.Cancel();
        }
        base.Dispose(disposing);
    }
}
