using System.Numerics;
using System.Runtime.InteropServices;
using Windows.UI;
using Windows.UI.Composition;
using Windows.UI.Composition.Desktop;
using WinRT;

namespace CustomDock;

/// The blurred, tinted glass under the dock. It is a window of its own, because WPF cannot blur what is behind it.
public sealed class GlassWindow
{
    private static readonly Color Tint = Color.FromArgb(0xAD, 0x26, 0x26, 0x24);

    // Windows removes the glass if these are garbage collected.
    private static object? _dispatcherQueue;
    private static Compositor? _compositor;
    private readonly DesktopWindowTarget _target;
    private readonly CompositionRoundedRectangleGeometry _shape;

    public GlassWindow(string title)
    {
        const uint popup = 0x80000000, clickThroughNoActivateNoBitmap = 0x20 | 0x80 | 0x8 | 0x08000000 | 0x00200000;
        Handle = CreateWindowEx(clickThroughNoActivateNoBitmap, "Static", title, popup, 0, 0, 0, 0, 0, 0, 0, 0);
        const int useHostBackdropBrush = 17;
        var yes = 1;
        DwmSetWindowAttribute(Handle, useHostBackdropBrush, ref yes, sizeof(int));

        if (_compositor is null)
        {
            var options = new QueueOptions { Size = Marshal.SizeOf<QueueOptions>(), ThreadType = 2, Apartment = 0 };
            Marshal.ThrowExceptionForHR(CreateDispatcherQueueController(options, out var queue));
            _dispatcherQueue = Marshal.GetObjectForIUnknown(queue);
            _compositor = new Compositor();
        }
        var compositor = _compositor;
        var interop = (ICompositorDesktopInterop)Marshal.GetObjectForIUnknown(((IWinRTObject)compositor).NativeObject.ThisPtr);
        interop.CreateDesktopWindowTarget(Handle, false, out var target);
        _target = DesktopWindowTarget.FromAbi(target);

        _shape = compositor.CreateRoundedRectangleGeometry();
        var root = compositor.CreateContainerVisual();
        root.RelativeSizeAdjustment = Vector2.One;
        root.Clip = compositor.CreateGeometricClip(_shape);
        foreach (var brush in (CompositionBrush[])[compositor.CreateHostBackdropBrush(), compositor.CreateColorBrush(Tint)])
        {
            var layer = compositor.CreateSpriteVisual();
            layer.RelativeSizeAdjustment = Vector2.One;
            layer.Brush = brush;
            root.Children.InsertAtTop(layer);
        }
        _target.Root = root;
    }

    public nint Handle { get; }

    public void SetSize(int width, int height, int radius)
    {
        _shape.Size = new Vector2(width, height);
        _shape.CornerRadius = new Vector2(radius);
        Native.SetWindowPos(Handle, 0, 0, 0, width, height, Native.NoActivate | Native.KeepOrder | Native.NoMove);
    }

    [ComImport, Guid("29E691FA-4567-4DCA-B319-D0F207EB6807"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface ICompositorDesktopInterop
    {
        void CreateDesktopWindowTarget(nint hwnd, [MarshalAs(UnmanagedType.Bool)] bool topmost, out nint target);
    }

    [StructLayout(LayoutKind.Sequential)] private struct QueueOptions { public int Size, ThreadType, Apartment; }

    [DllImport("coremessaging.dll")] private static extern int CreateDispatcherQueueController(QueueOptions options, out nint controller);
    [DllImport("dwmapi.dll")] private static extern int DwmSetWindowAttribute(nint hwnd, int attribute, ref int value, int size);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern nint CreateWindowEx(uint exStyle, string className, string title, uint style, int x, int y, int width, int height, nint parent, nint menu, nint instance, nint param);
}
