using System.Drawing;
using System.IO;
using System.Text.Json;

namespace AgentIsland.Peripherals;

internal static class SelfTests
{
    public static int Run()
    {
        Hechi();
        Razer();
        Mchose();
        Selection();
        DeskDevices();
        Placement();
        Preferences();
        ViperIdentityAndIdleReadings();
        PersistenceAndWake().GetAwaiter().GetResult();
        ChargingIndicators();
        Console.WriteLine("Passed 10 peripheral test groups (HECHI, Razer, MCHOSE, descriptor selection, desk devices, taskbar placement, preferences/reconnection, identity and idle readings, persistent cache and activity refresh, charging indicators).");
        return 0;
    }

    private static void Hechi()
    {
        // Synthetic upstream fixture layout (test_atk_hechi.py); no local capture.
        byte[] reply = BatteryProtocols.HechiQuery();
        Check(BatteryProtocols.ParseHechi(reply).Status == "unknown", "HECHI rejects a request echo");
        reply[2] = 0x18; reply[17] = 1; reply[18] = 78; reply[20] = 1;
        Check(BatteryProtocols.ParseHechi(reply) == new Reading("online", 78, true), "HECHI uses exact status and level fields");
        reply[20] = 0;
        Check(BatteryProtocols.ParseHechi(reply) == new Reading("sleeping"), "HECHI refuses a retained level on link down");
        reply[18] = 0; reply[20] = 1;
        Check(BatteryProtocols.ParseHechi(reply).Percent is null, "HECHI zero has no verified battery meaning");
        reply[17] = 2;
        Check(BatteryProtocols.ParseHechi(reply).Status == "unknown", "HECHI rejects invalid charge flag");
        Check(BatteryProtocols.ParseHechi(reply.AsSpan(0, 16)).Status == "unknown", "HECHI rejects a short frame");
    }

    private static void Razer()
    {
        // Report structure and XOR from Battery Hub and MouseDock; synthetic response.
        byte[] reply = BatteryProtocols.RazerQuery(0x1f, 0x80);
        Check(BatteryProtocols.ParseRazer(reply, 0x1f).Status == "unknown", "Razer rejects a request echo");
        reply[1] = 2; reply[10] = 128; reply[89] ^= 128;
        Check(BatteryProtocols.ParseRazer(reply, 0x1f) == new Reading("online", 50), "Razer scales 0–255");
        Check(BatteryProtocols.ParseRazer(reply, 0x3f).Status == "unknown", "Razer rejects a mismatched transaction");
        reply[10] = 0; reply[89] ^= 128;
        Check(BatteryProtocols.ParseRazer(reply, 0x1f).Status == "sleeping", "Razer zero is receiver standby");
        reply[89] ^= 1;
        Check(BatteryProtocols.ParseRazer(reply, 0x1f).Status == "unknown", "Razer rejects an invalid checksum");
    }

    private static void Mchose()
    {
        // The A7 V3 Ultra+ #276 record supplies the prefix and XOR A1; padding is reconstructed.
        byte[] modern = Convert.FromHexString("4D010110000900003738264004000000001002002A0008E4A1");
        Array.Resize(ref modern, 64);
        Check(BatteryProtocols.ParseModern(modern, "MCHOSE A7 V3 Ultra+") == new Reading("online", 42, false),
            "MCHOSE accepts the sourced Ultra+ 42% report");
        Check(BatteryProtocols.ParseModern(modern, "MCHOSE A7 V3 Pro").Status == "unknown", "MCHOSE refuses a model mismatch");
        modern[20] ^= 1;
        Check(BatteryProtocols.ParseModern(modern, "MCHOSE A7 V3 Ultra+").Status == "unknown", "MCHOSE V3 refuses a bad XOR");
        Check(BatteryProtocols.ParseModern(BatteryProtocols.ModernQuery(), "MCHOSE A7 V3 Ultra+").Status == "unknown",
            "MCHOSE V3 refuses a request echo");

        byte[] legacy = BatteryProtocols.LegacyQuery(21);
        byte[] payload = Convert.FromHexString("3738214000010000090001"); // Known A7 V2 body, synthetic online 0%.
        for (int index = 0; index < payload.Length; index++) legacy[index + 2] = (byte)(payload[index] ^ 0xff);
        Check(BatteryProtocols.ParseLegacy(legacy, 0x100b, 21) == new Reading("online", 0, true),
            "MCHOSE V2 retains an explicitly online zero");
        legacy[10] = 0xfe;
        Check(BatteryProtocols.ParseLegacy(legacy, 0x100b, 21).Status == "sleeping", "MCHOSE V2 separates link down from true zero");
    }

    private static void Selection()
    {
        var packet = new HidReports(64, new Dictionary<byte, int?> { [0x0b] = 64 });
        var empty = new HidReports(0, new Dictionary<byte, int?>());
        var channel = new HidCollection("pathA", "receiverA", "USB", "Receiver", "", 0x373b, 0x1196, 0x100,
            0xffa0, 2, packet, packet, empty);
        Check(BatteryProtocols.Select([channel])?.Protocol.Model == "ATK A9 PRO MAX 8K", "ATK 1196 exact receiver");
        Check(BatteryProtocols.Select([channel with { Pid = 0x1148 }])?.Protocol.Model == "ATK HECHI 1K 接收器",
            "ATK 1148 does not inherit 1196's model name");
        Check(BatteryProtocols.Select([channel with { Pid = 0x1147 }]) is null, "HECHI wired PID is excluded");
        Check(BatteryProtocols.Select([channel, channel with { Path = "pathB", Output = empty }]) is null,
            "Ambiguous duplicate collection fails closed");
        Check(BatteryProtocols.Select([channel with { Input = new HidReports(64, new Dictionary<byte, int?> { [0x0b] = 63 }) }]) is null,
            "Report size must be proven per ID");
        Check(channel.Id != (channel with { Instance = "receiverB" }).Id, "Same-model receiver IDs differ");
        var receiver = channel with { Path = "hid&mi_00#razer", Vendor = 0x1532, Pid = 0x00a6, Product = "Razer Viper V2 Pro",
            UsagePage = 1, Usage = 2, Feature = new HidReports(91, new Dictionary<byte, int?>()) };
        var otherMouse = receiver with { Path = "hid&mi_01&col02#mouse", Feature = empty };
        Check(BatteryProtocols.Select([otherMouse, receiver])?.Channel == receiver,
            "Viper V2 Pro wireless uses MI_00 even when MI_01 advertises the same mouse usage");
        Check(BatteryProtocols.Select([receiver with { Pid = 0x00a5 }])?.Protocol.Connection == "USB 有线",
            "Viper V2 Pro keeps the wired 91-byte Feature route");
        Check(BatteryProtocols.Select([otherMouse with { Feature = receiver.Feature }]) is null,
            "Viper V2 Pro does not send the command to MI_01");
        Check(BatteryProtocols.Select([receiver, receiver with { Path = "hid&mi_00&col01#duplicate" }]) is null,
            "Ambiguous MI_00 mouse collections still fail closed");
    }

    private static void Placement()
    {
        var primary = new DesktopMonitor("main", "屏幕 1", true, new Rectangle(0, 0, 1920, 1080));
        var extra = new DesktopMonitor("extra", "屏幕 2", false, new Rectangle(-1920, 0, 1920, 1080));
        Check(TaskbarPlacement.SelectMonitor([primary, extra], "extra") == extra, "Selected display wins");
        Check(TaskbarPlacement.SelectMonitor([primary], "extra") == primary, "Disconnected display falls back");
        Check(TaskbarPlacement.SelectMonitor([primary, extra], "extra") == extra, "Original display returns after reconnection");
        var bar = new TaskbarHost(0, new Rectangle(-1920, 1030, 1920, 50), extra.Bounds, 144, false);
        var centered = new TaskbarLayout(-695, [new Rectangle(-180, 1030, 180, 50)]);
        Check(TaskbarPlacement.TryPlace(bar, centered, 8, new Size(51, 48), out Rectangle placed) && placed.X == -683,
            "Rightmost app edge plus DPI-scaled gap on a negatively positioned monitor");
        Check(TaskbarPlacement.TryPlace(bar, centered with { LastAppRight = -745 }, 8, new Size(51, 48), out placed)
            && placed.X == -733, "Anchor follows changed app geometry");
        Check(!TaskbarPlacement.TryPlace(bar, centered with { LastAppRight = -241 }, 8, new Size(51, 48), out _),
            "An intersection with a tray button hides the overlay");
    }

    private static void DeskDevices()
    {
        static HidReports Report(byte id, int size) => new(size, new Dictionary<byte, int?> { [id] = size });
        var empty = new HidReports(0, new Dictionary<byte, int?>());
        var atk = new HidCollection("&MI_01&COL05", "test", "USB", "Wireless mouse -8K NANO dongle", "",
            0x373b, 0x111b, 0x0100, 0xff02, 2, Report(8, 17), Report(8, 17), empty);
        Check(BatteryProtocols.Select([atk])?.Protocol.Kind == ProtocolKind.AtkCompX, "The exact NANO receiver uses its own protocol");
        Check(BatteryProtocols.Select([atk with { Pid = 0x111c }]) is null, "Do not generalize to other ATK PIDs");
        Check(BatteryProtocols.Select([atk with { Output = Report(8, 64) }]) is null, "CompX requires proven report 8 / 17 in both directions");
        var reply = BatteryProtocols.AtkCompXQuery();
        Check(reply[^1] == 0x49 && BatteryProtocols.ParseAtkCompX(reply).Percent is null, "CompX rejects its request echo");
        reply[6] = 72; reply[8] = 0x0f; reply[9] = 0xa0;
        reply[^1] = BatteryProtocols.CompXChecksum(reply.AsSpan(0, 16));
        Check(BatteryProtocols.ParseAtkCompX(reply) == new Reading("online", 72, false), "CompX reads the measured report fields");
        reply[6] = 73;
        Check(BatteryProtocols.ParseAtkCompX(reply).Percent is null, "CompX ignores corrupt replies");

        var keyboard = atk with { Vendor = 0x320f, Pid = 0x5055, Product = "Rainy 75", UsagePage = 0xff1c,
            Usage = 0x92, Input = Report(4, 64), Output = Report(4, 64) };
        var receiver = keyboard with { Pid = 0x5088, Product = "Wireless Gaming Keyboard" };
        Check(BatteryProtocols.Select([keyboard])?.Protocol.Connection == "USB 有线", "Exact Rainy name enables the wired protocol");
        Check(BatteryProtocols.Select([keyboard with { Product = "USB Keyboard" }]) is null, "Shared wired PID alone does not justify a query");
        Check(BatteryProtocols.Select([receiver])?.Protocol.Model == receiver.Product, "Keep the shared receiver's system name");
        Check(BatteryProtocols.Select([receiver, receiver with { Path = "another path" }]) is null, "Reject ambiguous keyboard interfaces");
        var frame = BatteryProtocols.KeyboardQuery(ProtocolKind.RainyWired);
        Check(BatteryProtocols.ParseKeyboard(frame, ProtocolKind.RainyWired, true).Percent is null, "Reject the Rainy command echo");
        frame[1] = 0x91; frame[8] = 76; frame[9] = 1;
        Check(BatteryProtocols.ParseKeyboard(frame, ProtocolKind.RainyWired, true) == new Reading("online", 76, true), "Response checksum need not echo the request");
        Check(BatteryProtocols.ParseKeyboard(frame, ProtocolKind.KeyboardReceiver, false) == new Reading("online", 76), "Shared keyboard receiver does not guess charging");
        frame[3] = 0xff;
        Check(BatteryProtocols.ParseKeyboard(frame, ProtocolKind.KeyboardReceiver, false).Status == "sleeping", "Offline keyboard reply cannot produce a level");
    }

    private static void Preferences()
    {
        var a = new PeripheralDevice("a", "相同型号", "2.4G", "", true, "online", 0, true, DateTimeOffset.UtcNow);
        var b = a with { Id = "b", Percent = 80 };
        var options = new Preferences(new(Enabled: true, MonitorId: "old", Gap: 10, Style: "segmented", Color: "#0EA5E9"),
            new Dictionary<string, DeviceOptions>
            {
                ["a"] = new("桌面鼠标", true, a.Model, a.Connection, true, "#0EA5E9"),
                ["b"] = new("备用鼠标", true, b.Model, b.Connection, true),
            });
        var restored = JsonSerializer.Deserialize<Preferences>(JsonSerializer.Serialize(options, JsonFormat.Options), JsonFormat.Options)!;
        Check(restored.Display == options.Display, "Display options round-trip");
        var entries = PeripheralHost.PanelEntries(restored, [a, DeviceInventory.Offline(b)]);
        Check(entries[0] == new PanelEntry("桌面鼠标", "online", 0, true, "#0EA5E9"), "A true zero, custom name and per-device color are preserved");
        Check(TaskbarOverlay.TooltipText(entries[0]) == "桌面鼠标\n0% · 充电中", "Hover shows the cell's custom device name");
        Check(entries[1] == new PanelEntry("备用鼠标", "offline", null, null), "Disconnect clears the old value");
        Check(PeripheralHost.PanelEntries(restored, [a, b])[1].Name == "备用鼠标", "Reconnect restores the name for that ID");
        var both = new[] { entries[0] with { Percent = 100, Charging = false, Color = "#DB6900" },
            entries[1] with { Percent = 100, Status = "online" } };
        using var bitmap = TaskbarOverlay.Draw(both, new Size(132, 32), 66, new(Style: "percentage", Color: "#01AB23"), 96, true);
        Check(bitmap.GetPixel(15, 16).ToArgb() == Color.FromArgb(219, 105, 0).ToArgb()
            && bitmap.GetPixel(81, 16).ToArgb() == Color.FromArgb(1, 171, 35).ToArgb(),
            "Per-device color only changes its own glyph, and legacy devices keep the default");
        restored.Devices["a"] = restored.Devices["a"] with { Visible = false };
        Check(PeripheralHost.PanelEntries(restored, [a, b]).Length == 1, "A device's own visibility switch controls its presence");
    }

    private static void ViperIdentityAndIdleReadings()
    {
        static byte[] SerialReply(string serial)
        {
            var frame = BatteryProtocols.RazerQuery(0x1f, 0x82, 0, 0x16);
            frame[1] = 2;
            for (int i = 0; i < serial.Length; i++) { frame[9 + i] = (byte)serial[i]; frame[89] ^= frame[9 + i]; }
            return frame;
        }
        string? firstId = BatteryProtocols.ParseViperIdentity(SerialReply("TESTUNIT0000123"), 0x1f);
        string? otherId = BatteryProtocols.ParseViperIdentity(SerialReply("TESTUNIT0000124"), 0x1f);
        Check(firstId is { Length: 64 } && otherId is { Length: 64 } && firstId != otherId, "Factory serials distinguish identical models");
        Check(BatteryProtocols.ParseViperIdentity(SerialReply("UNKWN0000001234"), 0x1f) is null, "Placeholder serials never bind devices");
        Check(BatteryProtocols.ParseViperIdentity(SerialReply("TESTUNIT0000123"), 0x3f) is null, "Unexpected response transaction cannot bind devices");

        var wired = new PeripheralDevice("wire", "Razer Viper V2 Pro", "USB 有线", "", true, "unknown");
        var radio = wired with { Id = "radio", Connection = "2.4G" };
        var other = radio with { Id = "other" };
        var instant = DateTimeOffset.UtcNow;
        var (fresh, last) = DeviceInventory.ApplyReading(wired, new("online", 83, true), null, instant);
        var (idle, _) = DeviceInventory.ApplyReading(wired, new("timeout"), last, instant.AddSeconds(12));
        Check(idle is { Percent: 83, Stale: true, Charging: null } && idle.SampledAt == instant, "A timeout keeps the original valid sample and timestamp");
        Check(DeviceInventory.ApplyReading(wired, new("sleeping"), last, instant).Device.Stale, "Idle radio sleep also keeps its sample");
        Check(DeviceInventory.ApplyReading(wired, new("unknown"), last, instant).Device is { Percent: 83, Stale: true },
            "Malformed frames cannot replace the previous valid reading");
        Check(DeviceInventory.Offline(idle) is { Percent: null, Stale: false }, "Removal clears an old sample");
        Check(DeviceInventory.ApplyReading(wired, new("timeout"), null, instant).Device.Percent is null,
            "A newly connected device cannot inherit an old reading");
        Check(TaskbarOverlay.TooltipText(new("桌面鼠标", idle.Status, idle.Percent, idle.Charging, Stale: idle.Stale)) == "桌面鼠标\n83% · 上次读数",
            "An idle device shows the last value in the taskbar tooltip without a timeout label");

        var modes = DeviceInventory.CollapseConnections([(fresh, firstId), (radio, firstId), (other, otherId)], null).ToArray();
        Check(modes.Length == 2 && modes[0].Connection == "USB 有线" && modes[0].InstanceIds!.SequenceEqual(["wire", "radio"]),
            "Verified modes share one row and prefer the live cable");
        var aliases = new Dictionary<string, string> { ["wire"] = firstId!, ["radio"] = firstId! };
        var resumed = DeviceInventory.CollapseConnections([(DeviceInventory.Offline(wired), null), (radio with { Status = "online", Percent = 82 }, firstId)], aliases).Single();
        Check(resumed.Id == firstId && resumed.Connection == "2.4G", "Switching modes retains the same ID and uses the active reading");
        Check(DeviceInventory.CollapseConnections([(fresh, null), (radio, null)], null).Count() == 2,
            "Identical names alone are insufficient for merging");
    }

    private static async Task PersistenceAndWake()
    {
        var folder = Directory.CreateTempSubdirectory("agent-island-battery-");
        string path = Path.Combine(folder.FullName, "battery.json");
        string invalidPath = Path.Combine(folder.FullName, "invalid.json");
        try
        {
            var reports = new HidReports(64, new Dictionary<byte, int?> { [0x0b] = 64 });
            var empty = new HidReports(0, new Dictionary<byte, int?>());
            var channel = new HidCollection("control", "test-mouse", "USB", "ATK", "", 0x373b, 0x1196, 1, 0xffa0, 2,
                reports, reports, empty);
            const string inputInstance = "HID#VID_373B&PID_1196&MI_01&Col02#same-instance";
            var input = channel with { Path = inputInstance + "#{4d1e55b2-f16f-11cf-88cb-001111000030}", UsagePage = 1, Usage = 2 };
            var slow = channel with { Path = "slow", Instance = "second-device" };
            new BatteryCache(path).Save(channel.Id, new BatterySample(67, DateTimeOffset.UtcNow));
            File.WriteAllText(invalidPath, "{invalid");
            Check(new BatteryCache(invalidPath).Find(channel.Id, null) is null, "An unreadable disk cache is ignored");

            var waiting = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
            var refreshed = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
            var slowProbe = new TaskCompletionSource<Reading>(TaskCreationOptions.RunContinuationsAsynchronously);
            int reads = 0;
            var inventory = new DeviceInventory(new BatteryCache(path), () => [channel, input, slow],
                (target, _, token) => target.Path == slow.Path ? slowProbe.Task.WaitAsync(token)
                    : Task.FromResult(Interlocked.Increment(ref reads) == 1 ? new Reading("sleeping") : new Reading("online", 71, true)));
            using var stop = new CancellationTokenSource(TimeSpan.FromSeconds(8));
            Task loop = inventory.Run(devices =>
            {
                var mouse = devices.Single(device => device.Id == channel.Id);
                if (mouse is { Status: "sleeping", Percent: 67, Stale: true, Charging: null }) waiting.TrySetResult();
                if (mouse is { Status: "online", Percent: 71, Stale: false, Charging: true }) refreshed.TrySetResult();
            }, stop.Token);
            try
            {
                await waiting.Task.WaitAsync(TimeSpan.FromSeconds(3));
                inventory.MouseMoved(inputInstance.Replace("same-instance", "different-instance", StringComparison.Ordinal)
                    + "#{378de44c-56ef-11d1-bc8c-00a0c91405dd}");
                await Task.Delay(250);
                Check(Volatile.Read(ref reads) == 1, "Another mouse cannot trigger this receiver's refresh");
                inventory.MouseMoved(inputInstance.ToLowerInvariant() + "#{378de44c-56ef-11d1-bc8c-00a0c91405dd}");
                await refreshed.Task.WaitAsync(TimeSpan.FromSeconds(2));
                Check(!slowProbe.Task.IsCompleted, "The waking mouse publishes before the slow device finishes");
                Check(new BatteryCache(path).Find(channel.Id, null)?.Percent == 71, "The refreshed level survives a worker restart");
            }
            finally
            {
                stop.Cancel();
                try { await loop; } catch (OperationCanceledException) { }
            }
        }
        finally
        {
            File.Delete(path);
            File.Delete(path + ".tmp");
            File.Delete(invalidPath);
            folder.Delete();
        }
    }

    private static void ChargingIndicators()
    {
        var entry = new PanelEntry("鼠标", "online", 0, true);
        Check(!(entry with { Percent = null }).IsCharging, "Missing reading clears the bolt");
        foreach (var status in new[] { "offline", "sleeping", "timeout", "unsupported", "unknown" })
            Check(!(entry with { Status = status }).IsCharging, "Ignore stale charging flag when " + status);

        foreach (string style in new[] { "ring", "segmented", "percentage" })
        foreach (var (dpi, light, level) in new[] { (96, false, 0), (96, true, 1), (144, true, 76), (192, false, 100) })
        {
            bool battery = style == "percentage";
            int width = TaskbarPlacement.Scale(battery ? 66 : 34, dpi);
            var size = new Size(width * 2, TaskbarPlacement.Scale(32, dpi));
            var display = new DisplayOptions(Style: style, Color: light ? "#243730" : "#F0F0F3");
            var idle = entry with { Percent = level, Charging = false };
            Bitmap Render(bool? charging) => TaskbarOverlay.Draw([idle, idle with { Charging = charging }], size, width, display, dpi, light);
            using var off = Render(false);
            using var on = Render(true);
            using var unknown = Render(null);
            int changed = 0;
            for (int y = 0; y < size.Height; y++)
            for (int x = 0; x < size.Width; x++)
            {
                Color original = off.GetPixel(x, y);
                Check(original == unknown.GetPixel(x, y), "Unknown charging state uses the unmarked glyph");
                if (original == on.GetPixel(x, y)) continue;
                changed++;
                float dx = (x - width) * 96f / dpi, dy = y * 96f / dpi;
                Check(battery ? dx is >= 8 and <= 21 && dy is >= 9 and <= 23 : dx >= 20 && dy >= 17,
                    "Bolt stays within the intended icon and clear of the adjacent device and digits");
            }
            Check(changed > 10, $"Charging must change the {style} glyph at {dpi} DPI and {level}%");
        }
    }

    private static void Check(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException(message);
    }
}
