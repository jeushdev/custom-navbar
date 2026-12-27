using System.Runtime.InteropServices;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace CustomDock;

/// Loads the full-size icon Windows shows for an app or file.
internal static class ShellIcon
{
    private const int Size = 96, IconOnly = 0x4;

    public static ImageSource? Load(string path)
    {
        var type = typeof(IImageFactory).GUID;
        if (SHCreateItemFromParsingName(path, 0, ref type, out var factory) != 0) return null;
        if (factory.GetImage(new NativeSize { Width = Size, Height = Size }, IconOnly, out var bitmap) != 0) return null;
        try
        {
            return CopyPixels(bitmap);
        }
        finally
        {
            DeleteObject(bitmap);
        }
    }

    // WPF's own converter drops the transparency, so the pixels are copied by hand.
    private static BitmapSource CopyPixels(nint bitmap)
    {
        GetObject(bitmap, Marshal.SizeOf<BitmapInfo>(), out var info);
        var header = new BitmapHeader { Size = 40, Width = info.Width, Height = -info.Height, Planes = 1, BitCount = 32 };
        var pixels = new byte[info.Width * info.Height * 4];
        var screen = GetDC(0);
        GetDIBits(screen, bitmap, 0, (uint)info.Height, pixels, ref header, 0);
        ReleaseDC(0, screen);
        // Most apps store edge pixels at full brightness. Reading those as already faded leaves a bright outline.
        var fullBrightness = false;
        for (var i = 0; i < pixels.Length; i += 4)
            fullBrightness |= Math.Max(pixels[i], Math.Max(pixels[i + 1], pixels[i + 2])) > pixels[i + 3];
        var image = BitmapSource.Create(info.Width, info.Height, 96, 96, fullBrightness ? PixelFormats.Bgra32 : PixelFormats.Pbgra32, null, pixels, info.Width * 4);
        image.Freeze();
        return image;
    }

    [ComImport, Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IImageFactory
    {
        [PreserveSig] int GetImage(NativeSize size, int flags, out nint bitmap);
    }

    [StructLayout(LayoutKind.Sequential)] private struct NativeSize { public int Width, Height; }
    [StructLayout(LayoutKind.Sequential)] private struct BitmapInfo { public int Type, Width, Height, Stride; public ushort Planes, BitsPerPixel; public nint Bits; }
    [StructLayout(LayoutKind.Sequential)]
    private struct BitmapHeader { public uint Size; public int Width, Height; public ushort Planes, BitCount; public uint Compression, ImageSize; public int XDensity, YDensity; public uint Used, Important; }

    [DllImport("shell32.dll", CharSet = CharSet.Unicode)] private static extern int SHCreateItemFromParsingName(string path, nint context, ref Guid type, [MarshalAs(UnmanagedType.Interface)] out IImageFactory item);
    [DllImport("gdi32.dll", EntryPoint = "GetObjectW")] private static extern int GetObject(nint handle, int size, out BitmapInfo info);
    [DllImport("gdi32.dll")] private static extern int GetDIBits(nint dc, nint bitmap, uint start, uint lines, byte[] pixels, ref BitmapHeader header, uint usage);
    [DllImport("gdi32.dll")] private static extern bool DeleteObject(nint handle);
    [DllImport("user32.dll")] private static extern nint GetDC(nint hwnd);
    [DllImport("user32.dll")] private static extern int ReleaseDC(nint hwnd, nint dc);
}
