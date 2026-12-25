using System.Buffers.Binary;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Text.Json;

namespace AgentIsland.Peripherals;

internal enum ProtocolKind { Hechi, Razer, RazerV4, MchoseLegacy, MchoseV3, AtkCompX, RainyWired, KeyboardReceiver }
internal sealed record Protocol(ProtocolKind Kind, string Model, byte Transaction = 0, int ReportSize = 0, string Connection = "2.4G");
internal sealed record Reading(string Status, int? Percent = null, bool? Charging = null, string? MouseId = null);

internal static class BatteryProtocols
{
    private static readonly IReadOnlyDictionary<ushort, (string Name, byte Tid)> RazerReceivers =
        new Dictionary<ushort, (string, byte)>
        {
            [0x007b] = ("Razer Viper Ultimate", 0xff),
            [0x00b8] = ("Razer Viper V3 HyperSpeed", 0x1f),
            [0x00c1] = ("Razer Viper V3 Pro", 0x1f),
            [0x00df] = ("Razer Viper V3 Pro SE", 0x1f),
            [0x009f] = ("Razer Viper Mini Signature Edition", 0x1f),
            [0x007d] = ("Razer DeathAdder V2 Pro", 0x3f),
            [0x009c] = ("Razer DeathAdder V2 X HyperSpeed", 0x1f),
            [0x00b7] = ("Razer DeathAdder V3 Pro", 0x1f),
            [0x00c3] = ("Razer DeathAdder V3 Pro", 0x1f),
            [0x00c5] = ("Razer DeathAdder V3 HyperSpeed", 0x1f),
            [0x00bf] = ("Razer DeathAdder V4 Pro", 0x1f),
        };

    private static readonly IReadOnlyDictionary<string, ushort> ModernA7 =
        new Dictionary<string, ushort>(StringComparer.OrdinalIgnoreCase)
        {
            ["MCHOSE A7 V3"] = 0x4030,
            ["MCHOSE A7 V3 Pro"] = 0x4031,
            ["MCHOSE A7 V3 Pro+"] = 0x4032,
            ["MCHOSE A7 V3 Ultra"] = 0x403d,
            ["MCHOSE A7 V3 Ultra+"] = 0x4033,
            ["MCHOSE A7 V3-X"] = 0x403a,
            ["MCHOSE A7 V3 Magnetic"] = 0x403f,
        };

    public static (HidCollection Channel, Protocol Protocol)? Select(IReadOnlyList<HidCollection> device)
    {
        var candidates = device.Select(channel => (Channel: channel, Protocol: Match(channel)))
            .Where(candidate => candidate.Protocol is not null).ToArray();
        if (candidates.Length != 1) return null;
        var match = candidates[0];
        int sameCollection = device.Count(channel => channel.UsagePage == match.Channel.UsagePage
            && channel.Usage == match.Channel.Usage && (!IsViperV2Pro(match.Channel) || Interface(channel.Path, 0)));
        return sameCollection == 1 ? (match.Channel, match.Protocol!) : null;
    }

    private static Protocol? Match(HidCollection channel)
    {
        if (channel.Bus != "USB") return null;
        var usage = (channel.UsagePage, channel.Usage);
        // The V2 Pro receiver exposes a second mouse collection on MI_01 without
        // the battery Feature. On MI_00 Windows reports 91 bytes even when the
        // unnumbered vendor data have no exposed value/button capabilities.
        if (IsViperV2Pro(channel))
        {
            if (usage != (0x0001, 2) || !Interface(channel.Path, 0) || channel.Feature.Maximum != 91
                || !(channel.Feature.Proves(0, 91) || channel.Feature.Lengths.Count == 0)
                || !string.Equals(channel.Product, "Razer Viper V2 Pro", StringComparison.OrdinalIgnoreCase))
                return null;
            return new(ProtocolKind.Razer, channel.Product, 0x1f,
                Connection: channel.Pid == 0x00a5 ? "USB 有线" : "2.4G");
        }
        if (channel.Vendor == 0x373b && channel.Pid == 0x111b && usage == (0xff02, 2)
            && Interface(channel.Path, 1) && channel.Feature.Maximum == 0 && PacketChannel(channel, 0x08, 17)
            && string.Equals(channel.Product, "Wireless mouse -8K NANO dongle", StringComparison.OrdinalIgnoreCase))
            return new(ProtocolKind.AtkCompX, "ATK 8K NANO 接收器");
        if (channel.Vendor == 0x320f && usage == (0xff1c, 0x92) && channel.Feature.Maximum == 0
            && PacketChannel(channel, 0x04, 64))
        {
            if (channel.Pid == 0x5055 && RainyName(channel.Product))
                return new(ProtocolKind.RainyWired, "WOBKEY Rainy 75", Connection: "USB 有线");
            if (channel.Pid == 0x5088 && (RainyName(channel.Product)
                || string.Equals(channel.Product, "Wireless Gaming Keyboard", StringComparison.OrdinalIgnoreCase)))
                return new(ProtocolKind.KeyboardReceiver, channel.Product);
        }
        if (channel.Vendor == 0x373b && channel.Pid is 0x1196 or 0x1148 && usage == (0xffa0, 2)
            && PacketChannel(channel, 0x0b))
        {
            string model = channel.Pid == 0x1196 ? "ATK A9 PRO MAX 8K"
                : channel.Product.Contains("A9 PRO MAX", StringComparison.OrdinalIgnoreCase) ? "ATK A9 PRO MAX" : "ATK HECHI 1K 接收器";
            return new(ProtocolKind.Hechi, model);
        }
        if (channel.Vendor == 0x1532 && channel.Feature.Proves(0, 91))
        {
            if (channel.Pid == 0x00e6 && usage == (0x000c, 1) && Interface(channel.Path, 3))
                return new(ProtocolKind.RazerV4, "Razer Viper V4 Pro", 0x1f);
            if (RazerReceivers.TryGetValue(channel.Pid, out var profile)
                && (usage is (0x000c, 1) or (0x0001, 2) or (0xff00, 1)))
                return new(ProtocolKind.Razer, profile.Name, profile.Tid);
        }
        if (channel.Vendor != 0x3837 || usage != (0xff01, 1)) return null;
        if (channel.Pid is 0x1001 or 0x100b)
        {
            string model = channel.Pid == 0x1001 ? "MCHOSE K7 Ultra" : "MCHOSE A7 V2 Ultra+";
            int size = channel.Feature.Proves(0x11, 21) ? 21 : channel.Feature.Proves(0x11, 65) ? 65 : 0;
            if (size > 0 && string.Equals(channel.Product, model, StringComparison.OrdinalIgnoreCase))
                return new(ProtocolKind.MchoseLegacy, model, ReportSize: size);
        }
        if (channel.Pid is 0x1014 or 0x1018 && ModernA7.ContainsKey(channel.Product) && PacketChannel(channel, 0x4d))
            return new(ProtocolKind.MchoseV3, channel.Product);
        return null;
    }

    private static bool Interface(string path, int number) =>
        path.Contains($"&MI_{number:X2}#", StringComparison.OrdinalIgnoreCase)
        || path.Contains($"&MI_{number:X2}&COL", StringComparison.OrdinalIgnoreCase);

    private static bool IsViperV2Pro(HidCollection channel) =>
        channel.Vendor == 0x1532 && channel.Pid is 0x00a5 or 0x00a6;

    private static bool PacketChannel(HidCollection channel, byte id, int size = 64) =>
        channel.Input.Maximum == size && channel.Output.Maximum == size
        && channel.Input.Proves(id, size) && channel.Output.Proves(id, size);

    private static bool RainyName(string name) =>
        name.Replace(" ", "").Replace("-", "").ToUpperInvariant()
            is "RAINY75" or "WOBRAINY75" or "WOBKEYRAINY75" or "RAINY75RGB" or "WOBKEYRAINY75RGB";

    private static bool UsesFeature(ProtocolKind kind) => kind is ProtocolKind.Razer or ProtocolKind.RazerV4 or ProtocolKind.MchoseLegacy;

    public static async Task<Reading> ReadAsync(HidCollection channel, Protocol protocol, CancellationToken stopping)
    {
        using var deadline = CancellationTokenSource.CreateLinkedTokenSource(stopping);
        int timeout = protocol.Kind switch
        {
            ProtocolKind.AtkCompX => 1750,
            ProtocolKind.KeyboardReceiver => 4050,
            ProtocolKind.RainyWired => 2500,
            _ => UsesFeature(protocol.Kind) ? 2500 : 700,
        };
        deadline.CancelAfter(TimeSpan.FromMilliseconds(timeout));
        try
        {
            return UsesFeature(protocol.Kind) ? await FeatureProcess(channel.Id, deadline.Token).ConfigureAwait(false)
                : await PacketExchange(channel, protocol, deadline.Token).ConfigureAwait(false);
        }
        catch (OperationCanceledException) { return new("timeout"); }
        catch (Exception error) when (error is IOException or InvalidOperationException or UnauthorizedAccessException
            or System.ComponentModel.Win32Exception or JsonException)
        {
            return new("unknown");
        }
    }

    private static async Task<Reading> FeatureProcess(string id, CancellationToken token)
    {
        var start = new ProcessStartInfo(Environment.ProcessPath!)
        {
            UseShellExecute = false, RedirectStandardOutput = true, CreateNoWindow = true,
        };
        start.ArgumentList.Add("--feature");
        start.ArgumentList.Add(id);
        using Process? process = Process.Start(start);
        if (process is null) return new("unknown");
        try
        {
            string? response = await process.StandardOutput.ReadLineAsync(token).ConfigureAwait(false);
            await process.WaitForExitAsync(token).ConfigureAwait(false);
            return process.ExitCode == 0 && response is not null
                ? JsonSerializer.Deserialize<Reading>(response, JsonFormat.Options) ?? new("unknown")
                : new("unknown");
        }
        finally
        {
            // The synchronous HID feature calls can block in a driver. Terminating this
            // one-shot reader closes the handle without blocking the inventory or window.
            if (!process.HasExited)
            {
                process.Kill();
                await process.WaitForExitAsync().ConfigureAwait(false);
            }
        }
    }

    public static Reading ReadFeature(string id)
    {
        var collections = HidInventory.Enumerate().Where(channel => channel.Id == id).ToArray();
        if (Select(collections) is not { } match || !UsesFeature(match.Protocol.Kind)) return new("unsupported");
        var (channel, protocol) = match;
        using var device = HidInventory.OpenFeature(channel);
        if (device.IsInvalid) return new("unknown");
        if (protocol.Kind is ProtocolKind.Razer or ProtocolKind.RazerV4)
        {
            int delay = protocol.Kind == ProtocolKind.RazerV4 ? 65 : 35;
            byte[]? raw = HidInventory.FeatureExchange(device, channel, RazerQuery(protocol.Transaction, 0x80), delay, RazerPending);
            var level = ParseRazer(raw, protocol.Transaction);
            if (level.Status != "online" || protocol.Kind == ProtocolKind.RazerV4) return level;
            byte[]? reply = HidInventory.FeatureExchange(device, channel, RazerQuery(protocol.Transaction, 0x84), delay, RazerPending);
            byte? charging = RazerValue(reply, protocol.Transaction, 0x84);
            // Use the paired mouse's factory serial, not the USB receiver's descriptor serial.
            string? mouseId = IsViperV2Pro(channel)
                ? ParseViperIdentity(HidInventory.FeatureExchange(device, channel, RazerQuery(protocol.Transaction, 0x82, 0, 0x16), delay, RazerPending), protocol.Transaction)
                : null;
            return level with { Charging = charging is 0 or 1 ? charging == 1 : null, MouseId = mouseId };
        }
        byte[] request = LegacyQuery(protocol.ReportSize);
        byte[]? first = HidInventory.FeatureExchange(device, channel, request);
        byte[]? second = HidInventory.FeatureExchange(device, channel, request);
        if (first is null || second is null || !first.AsSpan(0, 13).SequenceEqual(second.AsSpan(0, 13))) return new("unknown");
        return ParseLegacy(second, channel.Pid, protocol.ReportSize);
    }

    private static async Task<Reading> PacketExchange(HidCollection channel, Protocol protocol, CancellationToken token)
    {
        using var device = HidInventory.OpenIo(channel, async: true);
        if (device.IsInvalid) return new("unknown");
        await using var stream = new FileStream(device, FileAccess.ReadWrite, 1, isAsync: true);
        byte[] request = protocol.Kind switch
        {
            ProtocolKind.Hechi => HechiQuery(),
            ProtocolKind.AtkCompX => AtkCompXQuery(),
            ProtocolKind.RainyWired or ProtocolKind.KeyboardReceiver => KeyboardQuery(protocol.Kind),
            _ => ModernQuery(),
        };
        byte[] reply = new byte[request.Length];
        var (attempts, perAttempt) = protocol.Kind switch
        {
            ProtocolKind.AtkCompX => (2, 750),
            ProtocolKind.KeyboardReceiver => (3, 1250),
            _ => (1, 0),
        };
        bool badReply = false;
        for (int attempt = 0; attempt < attempts; attempt++)
        {
            using var exchange = CancellationTokenSource.CreateLinkedTokenSource(token);
            if (perAttempt > 0) exchange.CancelAfter(perAttempt);
            // As in the reference readers, discard late replies from an earlier query.
            if (attempts > 1 && !HidInventory.FlushInputQueue(device)) return new("unknown");
            try
            {
                await stream.WriteAsync(request, exchange.Token).ConfigureAwait(false);
                for (int frame = 0; frame < 8; frame++)
                {
                    if (await stream.ReadAsync(reply, exchange.Token).ConfigureAwait(false) != reply.Length)
                    {
                        badReply = true;
                        break;
                    }
                    Reading reading = protocol.Kind switch
                    {
                        ProtocolKind.Hechi => ParseHechi(reply),
                        ProtocolKind.AtkCompX => ParseAtkCompX(reply),
                        ProtocolKind.RainyWired or ProtocolKind.KeyboardReceiver => ParseKeyboard(reply, protocol.Kind, RainyName(protocol.Model)),
                        _ => ParseModern(reply, protocol.Model),
                    };
                    if (reading.Status != "unknown") return reading;
                    badReply |= reply[0] == request[0] && !reply.AsSpan().SequenceEqual(request);
                }
            }
            catch (OperationCanceledException) when (badReply || !token.IsCancellationRequested) { }
        }
        return new(badReply ? "unknown" : "timeout");
    }

    internal static byte[] AtkCompXQuery()
    {
        var bytes = new byte[17];
        bytes[0] = 0x08;
        bytes[1] = 0x04;
        bytes[^1] = CompXChecksum(bytes.AsSpan(0, 16));
        return bytes;
    }

    internal static byte CompXChecksum(ReadOnlySpan<byte> bytes)
    {
        int checksum = 0x55;
        foreach (byte value in bytes) checksum -= value;
        return unchecked((byte)checksum);
    }

    internal static Reading ParseAtkCompX(ReadOnlySpan<byte> reply)
    {
        if (reply.Length != 17 || reply[0] != 0x08 || reply[1] != 0x04
            || reply[^1] != CompXChecksum(reply[..16]) || reply[6] > 100)
            return new("unknown");
        // A zero level remains a real reading when the device also reports battery voltage.
        int millivolts = BinaryPrimitives.ReadUInt16BigEndian(reply[8..]);
        if (millivolts == 0 && reply[6] == 0) return new("unknown");
        return new("online", reply[6], reply[7] is 0 or 1 ? reply[7] == 1 : null);
    }

    internal static byte[] KeyboardQuery(ProtocolKind kind)
    {
        var bytes = new byte[64];
        bytes[0] = 0x04;
        bytes[1] = kind == ProtocolKind.RainyWired ? (byte)0x20 : (byte)0;
        bytes[3] = 0x1a;
        bytes[4] = 6;
        return bytes;
    }

    internal static Reading ParseKeyboard(ReadOnlySpan<byte> reply, ProtocolKind kind, bool namedRainy)
    {
        if (reply.Length != 64 || reply[0] != 0x04 || reply[4] != 6) return new("unknown");
        if (reply[3] == 0xff && kind == ProtocolKind.KeyboardReceiver) return new("sleeping");
        if (reply[3] != 0x1a || reply[5] != 0 || reply[6] != 0 || reply[7] != 0 || reply[8] > 100
            || (namedRainy && reply[9] > 2) || reply.SequenceEqual(KeyboardQuery(kind))
            || reply[8..14].IndexOfAnyExcept((byte)0) < 0)
            return new("unknown");
        return new("online", reply[8], namedRainy ? reply[9] == 1 : null);
    }

    internal static byte[] HechiQuery()
    {
        var bytes = new byte[64];
        bytes[0] = 0x0b;
        bytes[1] = 0x13;
        return bytes;
    }

    internal static Reading ParseHechi(ReadOnlySpan<byte> reply)
    {
        if (reply.Length != 64 || reply[0] != 0x0b || reply[1] != 0x13 || reply[2] != 0x18 || reply[3] != 0
            || reply[17] > 1 || reply[18] > 100 || reply[19] > 1 || reply[20] > 1) return new("unknown");
        if (reply[20] == 0 || reply[18] == 0) return new("sleeping");
        return new("online", reply[18], reply[17] == 1);
    }

    internal static byte[] RazerQuery(byte transaction, byte command, byte commandClass = 7, byte size = 2)
    {
        var bytes = new byte[91];
        bytes[2] = transaction;
        bytes[6] = size;
        bytes[7] = commandClass;
        bytes[8] = command;
        bytes[89] = Xor(bytes.AsSpan(3, 86));
        return bytes;
    }

    private static bool RazerPending(byte[] reply) => reply[0] == 0 && reply[1] is 0 or 1;

    private static byte? RazerValue(ReadOnlySpan<byte> reply, byte transaction, byte command)
    {
        return RazerMatches(reply, transaction, 7, command, 2) ? reply[10] : null;
    }

    private static bool RazerMatches(ReadOnlySpan<byte> reply, byte transaction, byte commandClass, byte command, byte size) =>
        reply.Length == 91 && reply[0] == 0 && reply[1] == 2 && reply[2] == transaction
        && reply[3] == 0 && reply[4] == 0 && reply[5] == 0 && reply[6] == size
        && reply[7] == commandClass && reply[8] == command && reply[89] == Xor(reply[3..89]);

    internal static string? ParseViperIdentity(ReadOnlySpan<byte> reply, byte transaction)
    {
        if (!RazerMatches(reply, transaction, 0, 0x82, 0x16)) return null;
        string serial = Encoding.ASCII.GetString(reply.Slice(9, 0x16)).Split('\0')[0].Trim();
        if (serial.Length < 10 || serial.StartsWith("UNKWN", StringComparison.OrdinalIgnoreCase)
            || !serial.All(value => char.IsAsciiLetterOrDigit(value) || value == '-')
            || !serial.Any(char.IsAsciiLetter) || !serial.Any(char.IsAsciiDigit)) return null;
        return Identity.Hash("RAZER-VIPER-V2-PRO:" + serial);
    }

    internal static Reading ParseRazer(ReadOnlySpan<byte> reply, byte transaction)
    {
        if (reply.Length == 91 && reply[0] == 0 && reply[1] == 4 && reply[2] == transaction
            && reply[7] == 7 && reply[8] == 0x80 && reply[89] == Xor(reply[3..89])) return new("timeout");
        return RazerValue(reply, transaction, 0x80) switch
        {
            null => new("unknown"),
            0 => new("sleeping"),
            byte level => new("online", (level * 100 + 127) / 255),
        };
    }

    internal static byte[] LegacyQuery(int size)
    {
        var bytes = new byte[size];
        bytes[0] = 0x11;
        bytes[1] = 0xf9;
        Array.Fill(bytes, (byte)0xff, 2, 19);
        return bytes;
    }

    internal static Reading ParseLegacy(ReadOnlySpan<byte> reply, ushort receiver, int size)
    {
        if (size is not (21 or 65) || reply.Length != size || reply[0] != 0x11 || reply[1] != 0xf9)
            return new("unknown");
        Span<byte> decoded = stackalloc byte[11];
        for (int index = 0; index < decoded.Length; index++) decoded[index] = (byte)(reply[index + 2] ^ 0xff);
        ushort vid = BinaryPrimitives.ReadUInt16LittleEndian(decoded);
        ushort pid = BinaryPrimitives.ReadUInt16LittleEndian(decoded[2..]);
        if (receiver == 0x100b && (vid != 0x3837 || pid != 0x4021)
            || receiver == 0x1001 && (vid is not (0x3837 or 0x5253) || pid is 0 or 0xffff)
            || receiver is not (0x100b or 0x1001) || decoded[9] > 100 || decoded[10] > 1) return new("unknown");
        if ((decoded[8] & 8) == 0) return new("sleeping");
        if ((decoded[8] & 7) != 1) return new("unknown");
        return new("online", decoded[9], decoded[10] == 1);
    }

    internal static byte[] ModernQuery()
    {
        var bytes = new byte[64];
        Convert.FromHexString("4D0101000009000008").CopyTo(bytes, 0);
        return bytes;
    }

    internal static Reading ParseModern(ReadOnlySpan<byte> reply, string model)
    {
        if (reply.Length != 64 || reply[0] != 0x4d || reply[1] != 1 || reply[2] > 1
            || reply[3] is < 13 or > 55 || reply[4] != 0 || reply[5] != 9) return new("unknown");
        int end = 8 + reply[3];
        if (reply[2] == 1 && reply[end] != Xor(reply[2..end])) return new("unknown");
        var data = reply[8..end];
        ushort vid = BinaryPrimitives.ReadUInt16LittleEndian(data);
        ushort pid = BinaryPrimitives.ReadUInt16LittleEndian(data[2..]);
        bool observedUltraAlias = pid == 0x4026 && string.Equals(model, "MCHOSE A7 V3 Ultra+", StringComparison.OrdinalIgnoreCase);
        if (vid != 0x3837 || (!observedUltraAlias && (!ModernA7.TryGetValue(model, out ushort expected) || pid != expected))
            || data[11] > 1 || data[12] > 100) return new("unknown");
        if (data[10] == 0) return new("sleeping");
        return new("online", data[12], data[11] == 1);
    }

    private static byte Xor(ReadOnlySpan<byte> bytes)
    {
        byte value = 0;
        foreach (byte next in bytes) value ^= next;
        return value;
    }
}
