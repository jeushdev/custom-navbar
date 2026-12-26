using System.Windows;
using System.Windows.Media;

namespace CustomDock;

/// Cherry blossom: the windows hang from a branch. The chosen one drops lower, and its neighbours swing along.
public sealed class Branch : SwitchScene
{
    private static readonly int[] RopeLengths = [60, 96, 72, 104, 64, 88];
    private static readonly Drawing Blossoms = DrawBranch();
    private static readonly Pen Rope = Line(Solid(0xffd9573f), 2.5);
    private static readonly Brush Petal = Solid(0xfff7b6cc), DarkPetal = Solid(0xffe58bae);

    private double[] _angles = [], _speeds = [];

    protected override void Settle()
    {
        base.Settle();
        (_angles, _speeds) = (new double[Signs.Count], new double[Signs.Count]);
    }

    protected override void OnChosen(int direction)
    {
        for (var i = 0; i < Signs.Count; i++)
            _speeds[i] -= direction * Math.Abs(i - Chosen) switch { 0 => 0.9, 1 => 0.6, _ => 0.25 };
        Scatter(Middle(Signs[Chosen].Place), 80, -direction * 30, 110, 8, Petal, DarkPetal);
    }

    protected override bool Move(double seconds)
    {
        var moves = false;
        for (var i = 0; i < _angles.Length; i++) moves |= Spring(ref _angles[i], ref _speeds[i], 0, 70, 3.6, seconds);
        return moves;
    }

    /// The signs swing but stay upright, because Windows can't tilt their live pictures.
    protected override void PlaceSigns() => PlaceRow((i, middle, _) =>
    {
        var length = RopeLengths[i % RopeLengths.Length] + 34 * Signs[i].Growth;
        return new(middle - Math.Sin(_angles[i]) * length, KnotHeight(middle) + Math.Cos(_angles[i]) * length);
    });

    protected override void Draw(DrawingContext dc)
    {
        for (var i = 0; i < Signs.Count; i++)
        {
            var place = Signs[i].Place;
            var length = RopeLengths[i % RopeLengths.Length] + 34 * Signs[i].Growth;
            var knot = Middle(place) + Math.Sin(_angles[i]) * length;
            foreach (var side in (int[])[-1, 1])
                dc.DrawLine(Rope, new(knot, KnotHeight(knot)), new(Middle(place) + side * place.Width * 0.32, place.Y));
            DrawSign(dc, i);
        }
        DrawAt(dc, Blossoms, 0, 0);
    }

    private static double KnotHeight(double x) => BranchHeight(x / Cell) * Cell + 8;
    private static double BranchHeight(double x) => 13 + 3 * Math.Sin(x / 26) + (x > 150 ? (x - 150) * 0.03 : 0);

    private static Drawing DrawBranch() => Pixels(240, 40, dot =>
    {
        void Blossom(int middle, int offset, int radius)
        {
            var height = (int)Math.Round(BranchHeight(middle)) + offset;
            for (var y = -radius; y <= radius; y++)
                for (var x = -radius; x <= radius; x++)
                {
                    var (distance, noise) = (x * x + y * y, Noise(middle + x, height + y));
                    if (distance > radius * radius + 1 || (distance > (radius - 1) * (radius - 1) && noise % 3 == 0)) continue;
                    var shade = (x * 0.5 + y) / radius + noise % 5 * 0.12 - 0.24;
                    dot(middle + x, height + y, shade < -0.6 ? 'l' : shade < 0.1 ? 'p' : shade < 0.65 ? 'q' : 'Q');
                }
        }

        int[] behind = [18, 44, 58, 92, 110, 143, 171, 186, 214, 232], before = [8, 31, 70, 101, 127, 158, 198, 223];
        for (var i = 0; i < behind.Length; i++) Blossom(behind[i], -4 - i % 2 * 2, 5 + i % 3);
        for (var x = 0; x < 240; x++)
        {
            var (thickness, top) = ((int)Math.Round(5 - x / 70.0), (int)Math.Round(BranchHeight(x)));
            for (var j = 0; j < thickness; j++) dot(x, top + j, j == 0 ? 'a' : j < thickness - 1 ? 'b' : 'B');
        }
        for (var i = 0; i < before.Length; i++) Blossom(before[i], i % 2 == 1 ? 3 : -1, 3 + i % 2);
    });
}
