using System.Runtime.InteropServices;
using System.Windows;

namespace CustomDock;

/// A live picture of another window. Windows draws it on top of everything else in the window that shows it.
public sealed class LivePicture : IDisposable
{
    private const int HasVisible = 8;
    private readonly nint _thumbnail;
    private readonly Size _source;

    public LivePicture(nint target, nint window)
    {
        if (DwmRegisterThumbnail(target, window, out _thumbnail) == 0 && DwmQueryThumbnailSourceSize(_thumbnail, out var size) == 0)
            _source = new(size.Width, size.Height);
    }

    /// Some minimized windows have no picture, or only a title bar.
    public bool IsUsable => _source.Height >= 60;

    /// Fits the picture inside this place, in screen pixels from the target's top left corner, and cuts off whatever is
    /// outside the visible part.
    public void Show(Rect place, Rect visible, double opacity)
    {
        if (!IsUsable) return;
        const int hasPlace = 1, hasSourcePart = 2, hasOpacity = 4;
        var scale = Math.Min(place.Width / _source.Width, place.Height / _source.Height);
        var (width, height) = (_source.Width * scale, _source.Height * scale);
        var picture = new Rect(place.X + (place.Width - width) / 2, place.Y + (place.Height - height) / 2, width, height);
        var shown = Rect.Intersect(picture, visible);
        var isVisible = shown.Width >= 1 && shown.Height >= 1; // An empty one has a negative size.
        var part = isVisible ? new Rect((shown.X - picture.X) / scale, (shown.Y - picture.Y) / scale, shown.Width / scale, shown.Height / scale) : default;
        var properties = new Properties
        {
            Flags = isVisible ? hasPlace | hasSourcePart | hasOpacity | HasVisible : HasVisible,
            Place = isVisible ? ToPixels(shown) : default,
            SourcePart = ToPixels(part),
            Opacity = (byte)(255 * opacity),
            Visible = isVisible ? 1 : 0,
        };
        DwmUpdateThumbnailProperties(_thumbnail, ref properties);
    }

    public void Hide()
    {
        var properties = new Properties { Flags = HasVisible };
        if (IsUsable) DwmUpdateThumbnailProperties(_thumbnail, ref properties);
    }

    public void Dispose()
    {
        if (_thumbnail != 0) DwmUnregisterThumbnail(_thumbnail);
    }

    private static NativeRect ToPixels(Rect rect) => new()
    {
        Left = (int)Math.Round(rect.Left), Top = (int)Math.Round(rect.Top), Right = (int)Math.Round(rect.Right), Bottom = (int)Math.Round(rect.Bottom),
    };

    [StructLayout(LayoutKind.Sequential)] private struct PixelSize { public int Width, Height; }
    [StructLayout(LayoutKind.Sequential, Pack = 1)]
    private struct Properties
    {
        public int Flags;
        public NativeRect Place, SourcePart;
        public byte Opacity;
        public int Visible, ClientAreaOnly;
    }

    [DllImport("dwmapi.dll")] private static extern int DwmRegisterThumbnail(nint target, nint source, out nint thumbnail);
    [DllImport("dwmapi.dll")] private static extern int DwmUnregisterThumbnail(nint thumbnail);
    [DllImport("dwmapi.dll")] private static extern int DwmQueryThumbnailSourceSize(nint thumbnail, out PixelSize size);
    [DllImport("dwmapi.dll")] private static extern int DwmUpdateThumbnailProperties(nint thumbnail, ref Properties properties);
}
