using System.IO;
using System.Text.Json;

namespace AgentIsland.Peripherals;

internal sealed record BatterySample(int Percent, DateTimeOffset At, string? MouseId = null);

internal sealed class BatteryCache(string path)
{
    private const int MaxEntries = 96;
    private readonly Dictionary<string, BatterySample> readings = Read(path);
    private bool dirty;

    public BatterySample? Find(string instanceId, string? mouseId) =>
        mouseId is null ? readings.GetValueOrDefault(instanceId)
            : readings.Values.Where(sample => sample.MouseId == mouseId).MaxBy(sample => sample.At);

    public void Save(string instanceId, BatterySample sample)
    {
        var lastSaved = readings.GetValueOrDefault(instanceId);
        if (lastSaved is null || sample.Percent != lastSaved.Percent || sample.MouseId != lastSaved.MouseId
            || sample.At - lastSaved.At >= TimeSpan.FromMinutes(1))
        {
            readings[instanceId] = sample;
            if (readings.Count > MaxEntries)
                readings.Remove(readings.MinBy(pair => pair.Value.At).Key);
            dirty = true;
        }
        if (!dirty) return;

        // Persist changes while the app is running, even if shutdown gives us no
        // chance to flush. Replace the cache only after the new file is complete.
        string temp = path + ".tmp";
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(path))!);
            using (var stream = new FileStream(temp, FileMode.Create, FileAccess.Write, FileShare.None))
            {
                JsonSerializer.Serialize(stream, readings, JsonFormat.Options);
                stream.Flush(flushToDisk: true);
            }
            File.Move(temp, path, overwrite: true);
            dirty = false;
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException) { }
    }

    private static Dictionary<string, BatterySample> Read(string path)
    {
        try
        {
            var file = new FileInfo(path);
            if (!file.Exists || file.Length > 131_072) return [];
            using var stream = file.OpenRead();
            var data = JsonSerializer.Deserialize<Dictionary<string, BatterySample>>(stream, JsonFormat.Options);
            if (data is null) return [];
            return data.Where(pair => ValidId(pair.Key)
                && pair.Value is { Percent: >= 0 and <= 100 } sample
                && sample.At != default && (sample.MouseId is null || ValidId(sample.MouseId)))
                .OrderByDescending(pair => pair.Value.At).Take(MaxEntries).ToDictionary(pair => pair.Key, pair => pair.Value);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or JsonException) { return []; }
    }

    private static bool ValidId(string id) => id.Length == 64 && id.All(Uri.IsHexDigit);
}
