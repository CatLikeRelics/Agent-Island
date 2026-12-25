using System.Text;
using System.Text.Json;
using Forms = System.Windows.Forms;

namespace AgentIsland.Peripherals;

internal static class Program
{
    private const int ProtocolVersion = 1;

    [STAThread]
    private static int Main(string[] args)
    {
        var utf8 = new UTF8Encoding(encoderShouldEmitUTF8Identifier: false);
        Console.InputEncoding = utf8;
        Console.OutputEncoding = utf8;
        if (args is ["--watch", var configPath])
        {
            Forms.Application.SetHighDpiMode(Forms.HighDpiMode.PerMonitorV2);
            Forms.Application.EnableVisualStyles();
            using var host = new PeripheralHost(configPath);
            host.Start();
            Forms.Application.Run(host);
            return 0;
        }
        if (args is ["--feature", var id] && id.Length == 64 && id.All(Uri.IsHexDigit))
        {
            JsonFormat.Write(BatteryProtocols.ReadFeature(id));
            return 0;
        }
        if (args is ["--self-test"]) return SelfTests.Run();
        if (args.Length != 0) return WriteError("unknown_command");

        return Ping();
    }

    private static int Ping()
    {
        try
        {
            using var request = JsonDocument.Parse(Console.ReadLine() ?? string.Empty);
            var body = request.RootElement;
            if (body.ValueKind != JsonValueKind.Object || !body.TryGetProperty("version", out var version)
                || version.ValueKind != JsonValueKind.Number || !version.TryGetInt32(out var requestedVersion)
                || !body.TryGetProperty("command", out var command) || command.ValueKind != JsonValueKind.String)
                return WriteError("invalid_request");
            if (requestedVersion != ProtocolVersion) return WriteError("unsupported_version");
            if (command.GetString() != "ping") return WriteError("unknown_command");
            JsonFormat.Write(new { version = ProtocolVersion, ok = true });
            return 0;
        }
        catch (JsonException) { return WriteError("invalid_request"); }
    }

    private static int WriteError(string error)
    {
        JsonFormat.Write(new { version = ProtocolVersion, ok = false, error });
        return 1;
    }
}
