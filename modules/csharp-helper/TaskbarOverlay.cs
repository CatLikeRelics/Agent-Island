using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.Runtime.InteropServices;
using Forms = System.Windows.Forms;

namespace AgentIsland.Peripherals;

internal sealed class TaskbarOverlay : Forms.Form
{
    private sealed record Probe(TaskbarHost Host, TaskbarLayout? Layout, DateTimeOffset FinishedAt);
    private readonly Forms.ToolTip tooltip = new() { ShowAlways = true, StripAmpersands = false };
    private readonly Forms.Timer hoverTimer = new() { Interval = 400 };
    private Task<Probe>? pending;
    private Probe? lastProbe;
    private DateTimeOffset nextProbe;
    private PanelEntry[] drawn = [];
    private DisplayOptions? previousDisplay;
    private Rectangle previousArea;
    private bool previousLight;
    private int previousDpi;
    private int cell;
    private int hovered = -1;

    public TaskbarOverlay()
    {
        Text = "Agent Island 外设电量";
        AccessibleName = Text;
        ShowInTaskbar = false;
        FormBorderStyle = Forms.FormBorderStyle.None;
        StartPosition = Forms.FormStartPosition.Manual;
        AutoScaleMode = Forms.AutoScaleMode.None;
        hoverTimer.Tick += (_, _) => ShowHoveredDevice();
    }

    protected override bool ShowWithoutActivation => true;
    protected override Forms.CreateParams CreateParams
    {
        get
        {
            var parameters = base.CreateParams;
            parameters.ExStyle |= 0x08000000 | 0x00080000 | 0x00000080; // no activate, layered, tool window
            return parameters;
        }
    }

    protected override void WndProc(ref Forms.Message message)
    {
        if (message.Msg == 0x0021) { message.Result = 4; return; } // WM_MOUSEACTIVATE / MA_NOACTIVATEANDEAT
        base.WndProc(ref message);
    }

    public string Update(DesktopMonitor? screen, DisplayOptions display, PanelEntry[] entries, bool light, DateTimeOffset now)
    {
        if (!display.Enabled || entries.Length == 0)
            return Conceal(display.Enabled ? "noDevices" : "disabled");
        if (screen is null || ShellTaskbar.Find(screen) is not { } host) return Conceal("noTaskbar");
        if (!ShellTaskbar.IsFullyVisible(host)) return Conceal("hidden");

        if (pending is { IsCompleted: true } completed)
        {
            if (completed.IsCompletedSuccessfully) lastProbe = completed.Result;
            else { _ = completed.Exception; lastProbe = null; }
            pending = null;
        }
        if (pending is null && (now >= nextProbe || lastProbe?.Host != host))
        {
            // UI Automation can call into Explorer. Keep those calls away from the
            // window's message loop and never use an old shell's coordinates.
            pending = Task.Run(() => new Probe(host, ShellTaskbar.ReadLayout(host), DateTimeOffset.UtcNow));
            nextProbe = now.AddMilliseconds(350);
        }
        if (lastProbe?.Layout is not { } layout || lastProbe.Host != host || now - lastProbe.FinishedAt > TimeSpan.FromSeconds(1.2))
            return Conceal("noAnchor", invalidate: false);

        int width = TaskbarPlacement.Scale(display.Style == "percentage" ? 66 : 34, host.Dpi);
        var size = new Size(entries.Length * width, TaskbarPlacement.Scale(32, host.Dpi));
        if (!TaskbarPlacement.TryPlace(host, layout, Math.Clamp(display.Gap, 0, 32), size, out var area))
            return Conceal("noSpace", invalidate: false);
        if (!ShellTaskbar.ShellOwns(area, host.Window, Handle)) return Conceal("hidden", invalidate: false);

        bool redraw = !Visible || area.Size != previousArea.Size || previousDpi != host.Dpi || previousLight != light
            || previousDisplay?.Style != display.Style || previousDisplay?.Color != display.Color || !entries.SequenceEqual(drawn);
        if (redraw)
        {
            using Bitmap bitmap = Draw(entries, size, width, display, host.Dpi, light);
            if (!PaintLayer(bitmap, area)) return Conceal("noAnchor");
            drawn = entries;
            cell = width;
            previousDisplay = display;
            previousDpi = host.Dpi;
            previousLight = light;
        }
        if (!Visible) Show();
        if (redraw || previousArea != area)
        {
            _ = SetWindowPos(Handle, new nint(-1), area.Left, area.Top, area.Width, area.Height, 0x0010 | 0x0200);
            ClearTooltip();
            TrackHover(PointToClient(MousePosition));
        }
        previousArea = area;
        return "shown";
    }

    private string Conceal(string status, bool invalidate = true)
    {
        if (Visible) { ClearTooltip(); Hide(); }
        if (invalidate) lastProbe = null;
        return status;
    }

    protected override void OnMouseMove(Forms.MouseEventArgs e)
    {
        base.OnMouseMove(e);
        TrackHover(e.Location);
    }

    protected override void OnMouseLeave(EventArgs e)
    {
        base.OnMouseLeave(e);
        ClearTooltip();
    }

    private int HoverIndex(Point point) =>
        cell > 0 && ClientRectangle.Contains(point) && point.X / cell < drawn.Length ? point.X / cell : -1;

    private void TrackHover(Point point)
    {
        int index = HoverIndex(point);
        if (index == hovered) return;
        ClearTooltip();
        if (index < 0) return;
        hovered = index;
        hoverTimer.Start();
    }

    private void ClearTooltip()
    {
        hoverTimer.Stop();
        if (hovered >= 0) tooltip.Hide(this);
        hovered = -1;
    }

    private void ShowHoveredDevice()
    {
        hoverTimer.Stop();
        if (!Visible || hovered < 0 || HoverIndex(PointToClient(MousePosition)) != hovered) return;
        var screen = Forms.Screen.FromPoint(MousePosition);
        int offset = TaskbarPlacement.Scale(42, previousDpi);
        int y = Top - screen.Bounds.Top >= offset ? -offset : ClientSize.Height + 4;
        tooltip.Show(TooltipText(drawn[hovered]), this, hovered * cell + cell / 2, y, 5000);
    }

    internal static string TooltipText(PanelEntry entry)
    {
        string summary = entry.Percent.HasValue ? $"{entry.Percent}%{(entry.Stale ? " · 上次读数" : entry.IsCharging ? " · 充电中" : "")}"
            : entry.Status switch
            {
                "offline" => "已断开",
                "sleeping" => "休眠或未连接",
                "timeout" => "暂无电量读数",
                "unsupported" => "电量未适配",
                _ => "电量未知",
            };
        return $"{entry.Name}\n{summary}";
    }

    internal static Bitmap Draw(PanelEntry[] entries, Size size, int cell, DisplayOptions display, int dpi, bool light)
    {
        var bitmap = new Bitmap(size.Width, size.Height, PixelFormat.Format32bppPArgb);
        using var graphics = Graphics.FromImage(bitmap);
        graphics.SmoothingMode = SmoothingMode.AntiAlias;
        graphics.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
        float scale = dpi / 96f;
        using var foreground = new SolidBrush(light ? Color.FromArgb(36, 55, 48) : Color.FromArgb(240, 240, 243));
        Color halo = light ? Color.FromArgb(233, 234, 230) : Color.FromArgb(16, 17, 20);
        using var hitTarget = new SolidBrush(Color.FromArgb(1, 128, 128, 128));
        Color defaultColor = ParseColor(display.Color, Color.FromArgb(58, 153, 96));
        using var track = new Pen(Color.FromArgb(85, foreground.Color), 2.6f * scale);
        using var font = new Font("Segoe UI", 11f * scale, FontStyle.Bold, GraphicsUnit.Pixel);
        using var centered = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center };
        for (int index = 0; index < entries.Length; index++)
        {
            int x = index * cell;
            var entry = entries[index];
            Color color = ParseColor(entry.Color, defaultColor);
            using var accent = new SolidBrush(color);
            Brush digits = entry.Percent.HasValue ? accent : foreground;
            using var progress = new Pen(color, 2.6f * scale);
            // Region accepted by the tooltip without adding a visibly opaque surface.
            graphics.FillRectangle(hitTarget, x, 0, cell, size.Height);
            float fraction = Math.Clamp(entry.Percent ?? 0, 0, 100) / 100f;
            string text = entry.Percent?.ToString() ?? "—";
            if (display.Style == "percentage")
            {
                var battery = new RectangleF(x + 5 * scale, (size.Height - 12 * scale) / 2, 19 * scale, 12 * scale);
                using var border = new Pen(color, 1.4f * scale) { StartCap = LineCap.Round, EndCap = LineCap.Round };
                graphics.DrawRoundedRectangle(border, battery, new SizeF(3.25f * scale, 3.25f * scale));
                float terminal = battery.Right + 2.5f * scale;
                graphics.DrawLine(border, terminal, battery.Top + 4 * scale, terminal, battery.Bottom - 4 * scale);
                if (fraction > 0)
                {
                    var fill = RectangleF.Inflate(battery, -2 * scale, -2 * scale);
                    fill.Width *= fraction;
                    float radius = Math.Min(1.75f * scale, fill.Width / 2);
                    graphics.FillRoundedRectangle(accent, fill, new SizeF(radius, radius));
                }
                if (entry.IsCharging)
                    DrawBolt(graphics, battery.Left + battery.Width / 2, size.Height / 2f, .8f * scale, foreground, halo);
                graphics.DrawString(entry.Percent.HasValue ? text + "%" : text, font, digits,
                    new RectangleF(x + 27 * scale, 0, cell - 27 * scale, size.Height), centered);
                continue;
            }
            float diameter = 25 * scale;
            var ring = new RectangleF(x + (cell - diameter) / 2, (size.Height - diameter) / 2, diameter, diameter);
            if (display.Style == "segmented")
            {
                for (int segment = 0; segment < 3; segment++)
                {
                    float start = -86 + segment * 120;
                    graphics.DrawArc(track, ring, start, 112);
                    float sweep = Math.Clamp(3 * fraction - segment, 0, 1) * 112;
                    if (sweep > 0) graphics.DrawArc(progress, ring, start, sweep);
                }
            }
            else
            {
                graphics.DrawEllipse(track, ring);
                if (fraction >= 1) graphics.DrawEllipse(progress, ring);
                else if (fraction > 0) graphics.DrawArc(progress, ring, -90, fraction * 360);
            }
            graphics.DrawString(text, font, digits, ring, centered);
            if (entry.IsCharging)
                DrawBolt(graphics, x + cell / 2f + 10 * scale, size.Height / 2f + 9 * scale, scale, foreground, halo);
        }
        return bitmap;
    }

    private static void DrawBolt(Graphics graphics, float x, float y, float scale, Brush foreground, Color halo)
    {
        // Match PeripheralBatteryGlyph.vue. Stroke first so any user-selected fill stays legible behind the bolt.
        PointF Point(float dx, float dy) => new(x + dx * scale, y + dy * scale);
        PointF[] bolt = [Point(3, -6), Point(-4.5f, 1.25f), Point(-1, 1.25f),
            Point(-3, 6), Point(4.5f, -1.25f), Point(1, -1.25f)];
        using var outline = new Pen(halo, 2 * scale) { LineJoin = LineJoin.Round };
        graphics.DrawPolygon(outline, bolt);
        graphics.FillPolygon(foreground, bolt);
    }

    private static Color ParseColor(string? value, Color fallback) =>
        value is { Length: 7 } && value[0] == '#'
        && int.TryParse(value.AsSpan(1), System.Globalization.NumberStyles.HexNumber, null, out int hex)
            ? Color.FromArgb(255, Color.FromArgb(hex)) : fallback;

    private bool PaintLayer(Bitmap bitmap, Rectangle area)
    {
        nint display = GetDC(nint.Zero);
        if (display == nint.Zero) return false;
        nint memory = CreateCompatibleDC(display);
        nint image = nint.Zero;
        nint original = nint.Zero;
        try
        {
            if (memory == nint.Zero) return false;
            image = bitmap.GetHbitmap(Color.FromArgb(0));
            original = SelectObject(memory, image);
            if (original == nint.Zero || original == new nint(-1)) return false;
            var destination = new NativePoint(area.X, area.Y);
            var source = new NativePoint(0, 0);
            var size = new NativePoint(area.Width, area.Height);
            var blend = new Blend { Alpha = 255, Format = 1 };
            return UpdateLayeredWindow(Handle, display, ref destination, ref size, memory, ref source, 0, ref blend, 2);
        }
        finally
        {
            if (original != nint.Zero && original != new nint(-1)) _ = SelectObject(memory, original);
            if (image != nint.Zero) _ = DeleteObject(image);
            if (memory != nint.Zero) _ = DeleteDC(memory);
            _ = ReleaseDC(nint.Zero, display);
        }
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing) { hoverTimer.Dispose(); tooltip.Dispose(); }
        base.Dispose(disposing);
    }

    [StructLayout(LayoutKind.Sequential)] private readonly record struct NativePoint(int X, int Y);
    [StructLayout(LayoutKind.Sequential)] private struct Blend { public byte Operation, Flags, Alpha, Format; }
    [DllImport("user32.dll")] private static extern nint GetDC(nint window);
    [DllImport("user32.dll")] private static extern int ReleaseDC(nint window, nint dc);
    [DllImport("gdi32.dll")] private static extern nint CreateCompatibleDC(nint dc);
    [DllImport("gdi32.dll")] private static extern bool DeleteDC(nint dc);
    [DllImport("gdi32.dll")] private static extern nint SelectObject(nint dc, nint resource);
    [DllImport("gdi32.dll")] private static extern bool DeleteObject(nint resource);
    [DllImport("user32.dll")] private static extern bool SetWindowPos(nint window, nint after, int x, int y, int width, int height, uint flags);
    [DllImport("user32.dll")] private static extern bool UpdateLayeredWindow(nint window, nint destinationDc, ref NativePoint destination,
        ref NativePoint size, nint sourceDc, ref NativePoint source, uint key, ref Blend blend, uint flags);
}
