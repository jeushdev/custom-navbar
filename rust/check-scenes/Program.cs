using System.IO;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using CustomDock;

/// Writes one line for every frame the C# scenes draw, for the Rust test to compare with: its sizes and a hash of its pixels.
var lines = new List<string>();
foreach (var kind in Enum.GetValues<SceneKind>())
    foreach (var edge in Enum.GetValues<DockEdge>())
        foreach (var length in (int[])[90, 187, 240, 311])
        {
            var upright = edge is DockEdge.Left or DockEdge.Right;
            var scene = new Scene(kind, edge, upright ? 15 : length, upright ? length : 15);
            var bitmap = new WriteableBitmap(scene.Width, scene.Height, 96, 96, PixelFormats.Bgra32, null);
            var pixels = new uint[scene.Width * scene.Height];
            for (var step = 0; step <= 160; step++) // Grows in 60 steps, then only the particles move, and at the end they are gone.
            {
                scene.Draw(bitmap, Math.Min(1, step / 60.0), step < 160, step % 3 != 1);
                bitmap.CopyPixels(pixels, scene.Width * 4, 0);
                var hash = 0xcbf29ce484222325;
                foreach (var pixel in pixels) hash = (hash ^ pixel) * 0x100000001b3;
                lines.Add($"{kind} {edge} {length} {step} {scene.Width}x{scene.Height} {scene.DockX},{scene.DockY} {hash:x16}");
            }
        }
File.WriteAllLines(args[0], lines);
