using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace CustomDock;

/// Takes a small still picture of a window, cut the same way as Windows' live picture of it. It is kept in memory only.
public static class Snapshot
{
    private static readonly SemaphoreSlim Turns = new(3); // Each one needs a picture of the whole window for a moment.

    /// The picture fits in this many pixels. Returns nothing if the window doesn't respond or can't be drawn.
    public static async Task<ImageSource?> TakeAsync(nint window, Size most)
    {
        await Turns.WaitAsync();
        try
        {
            return await Task.Run(() => Take(window, most));
        }
        finally
        {
            Turns.Release();
        }
    }

    private static BitmapSource? Take(nint window, Size most)
    {
        const int visibleFrame = 9, wholeContent = 2, smooth = 4, copy = 0xCC0020;
        // The window's own size includes an invisible border for resizing.
        if (IsHungAppWindow(window) || !GetWindowRect(window, out var whole) ||
            DwmGetWindowAttribute(window, visibleFrame, out var frame, Marshal.SizeOf<NativeRect>()) != 0) return null;
        var (width, height) = (frame.Right - frame.Left, frame.Bottom - frame.Top);
        if (width <= 0 || height <= 0) return null;
        var scale = Math.Min(1, Math.Min(most.Width / width, most.Height / height));
        var (smallWidth, smallHeight) = (Math.Max(1, (int)Math.Round(width * scale)), Math.Max(1, (int)Math.Round(height * scale)));

        var screen = GetDC(0);
        var (large, small) = (CreateCompatibleDC(screen), CreateCompatibleDC(screen));
        var (largePicture, smallPicture) = (CreateCompatibleBitmap(screen, whole.Right - whole.Left, whole.Bottom - whole.Top), CreateCompatibleBitmap(screen, smallWidth, smallHeight));
        var (oldLarge, oldSmall) = (SelectObject(large, largePicture), SelectObject(small, smallPicture));
        try
        {
            if (!PrintWindow(window, large, wholeContent)) return null;
            SetStretchBltMode(small, smooth);
            if (!StretchBlt(small, 0, 0, smallWidth, smallHeight, large, frame.Left - whole.Left, frame.Top - whole.Top, width, height, copy)) return null;
            SelectObject(small, oldSmall); // WPF can't read it while it is in use.
            var picture = System.Windows.Interop.Imaging.CreateBitmapSourceFromHBitmap(smallPicture, 0, Int32Rect.Empty, BitmapSizeOptions.FromEmptyOptions());
            var opaque = new FormatConvertedBitmap(picture, PixelFormats.Bgr32, null, 0);
            var result = new WriteableBitmap(opaque); // A copy that doesn't need the ones above.
            result.Freeze();
            return result;
        }
        finally
        {
            SelectObject(small, oldSmall);
            SelectObject(large, oldLarge);
            DeleteDC(small);
            DeleteDC(large);
            DeleteObject(smallPicture);
            DeleteObject(largePicture);
            ReleaseDC(0, screen);
        }
    }

    [DllImport("user32.dll")] private static extern bool IsHungAppWindow(nint window);
    [DllImport("user32.dll")] private static extern bool GetWindowRect(nint window, out NativeRect rect);
    [DllImport("user32.dll")] private static extern bool PrintWindow(nint window, nint target, int flags);
    [DllImport("user32.dll")] private static extern nint GetDC(nint window);
    [DllImport("user32.dll")] private static extern int ReleaseDC(nint window, nint dc);
    [DllImport("dwmapi.dll")] private static extern int DwmGetWindowAttribute(nint window, int attribute, out NativeRect value, int size);
    [DllImport("gdi32.dll")] private static extern nint CreateCompatibleDC(nint dc);
    [DllImport("gdi32.dll")] private static extern nint CreateCompatibleBitmap(nint dc, int width, int height);
    [DllImport("gdi32.dll")] private static extern nint SelectObject(nint dc, nint item);
    [DllImport("gdi32.dll")] private static extern int SetStretchBltMode(nint dc, int mode);
    [DllImport("gdi32.dll")]
    private static extern bool StretchBlt(nint target, int x, int y, int width, int height, nint source, int sourceX, int sourceY, int sourceWidth, int sourceHeight, int operation);
    [DllImport("gdi32.dll")] private static extern bool DeleteDC(nint dc);
    [DllImport("gdi32.dll")] private static extern bool DeleteObject(nint item);
}
