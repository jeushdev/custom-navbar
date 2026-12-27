using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace CustomDock;

/// Draws the pixel art around the dock or the Start panel. All positions are in art pixels. At the bottom, things stand
/// on its top edge. At the top there is no room for that, so they hang from its bottom edge. On an upright dock they stand
/// on its short top end and grow along the side facing the screen. Everything can be drawn partly grown: snow piles up,
/// plants grow, and things that are built go up from the ground.
public sealed class Scene
{
    private const int Room = 30, RoomAbove = 54, RoomBelow = 44, Gap = 2;
    private const int Particles = 30;

    private static readonly Dictionary<char, uint> Palette = new()
    {
        ['w'] = 0xfff6f8fc, ['s'] = 0xffc3d0e2, ['i'] = 0xffa9cdec, ['k'] = 0xff2b2f38, ['o'] = 0xffe8804a,
        ['r'] = 0xffd9573f, ['g'] = 0xff6cc24a, ['G'] = 0xff3f8f35, ['d'] = 0xff8a5a3a, ['D'] = 0xff6b432a,
        ['y'] = 0xfff4c542, ['p'] = 0xfff7b6cc, ['q'] = 0xffe58bae, ['l'] = 0xffffe3ec, ['b'] = 0xff6e4536,
        ['B'] = 0xff523126, ['t'] = 0xff9aa3ad, ['T'] = 0xff6f7882, ['e'] = 0xff2f6b4a, ['c'] = 0xffefe2cc,
        ['a'] = 0xff93654a, ['Q'] = 0xffc4648f, ['R'] = 0xffa83a2c,
    };

    private static readonly string[]
        Snowman = ["...kkkk...", "...kkkk...", "..kkkkkk..", "...wwww...", "..wkwwkw..", "..wwoooo..", "..wwwwws..",
            "..rrrrrr..", ".wwwwrrws.", "bwwkwrrwwb", "wwwwwwwwws", "wwwkwwwwss", ".wwwwwwss."],
        Pine = ["....w....", "...wee...", "..weeee..", "...eee...", "..wweee..", ".weeeeee.", "...eee...", ".wweeeee.",
            "weeeeeeee", "....b....", "....b...."],
        Bunny = [".c.c....", ".c.c....", ".cccc...", "ckccc...", ".cccccc.", ".ccccccw", ".cc..cc."],
        Flower = [".r.", "ryr", ".r.", ".G.", "GG."],
        Mushroom = [".rrr.", "rwrrr", "rrrwr", "..c..", "..c.."],
        Lantern = ["...T...", "..TTT..", ".TTTTT.", "..tyt..", "..tyt..", ".TTTTT.", "...t...", "...t...", "..ttt.."],
        Gate = ["r................r", "rrrrrrrrrrrrrrrrrr", ".RRRRRRRRRRRRRRRR.", "...rR...rR...rR...", "...rR...rR...rR...",
            "..rrrrrrrrrrrrrr..", "...rR........rR...", "...rR........rR...", "...rR........rR...", "...rR........rR...",
            "...rR........rR...", "...rR........rR...", "...rR........rR...", "...kk........kk..."];

    private readonly SceneKind _kind;
    private readonly uint[] _still, _frame;
    private readonly double[] _fall;
    private readonly int _dockRight, _dockBottom;
    private readonly DockEdge _edge;
    private double _growth = -1; // What _still shows, from 0 for nothing to 1 for all of it.
    private int _tick;

    public Scene(SceneKind kind, DockEdge edge, int dockWidth, int dockHeight)
    {
        (_kind, _edge) = (kind, edge);
        (DockX, DockY, Width, Height) = edge switch
        {
            DockEdge.Top => (Room, Gap, dockWidth + 2 * Room, Gap + dockHeight + RoomBelow),
            DockEdge.Left => (Gap, Room, Gap + dockWidth + Room, Room + dockHeight + Gap),
            DockEdge.Right => (Room, Room, Room + dockWidth + Gap, Room + dockHeight + Gap),
            _ => (Room, RoomAbove, dockWidth + 2 * Room, RoomAbove + 23),
        };
        (_dockRight, _dockBottom) = (DockX + dockWidth, DockY + dockHeight);
        _fall = [.. Enumerable.Range(0, Particles).Select(i => (double)(i * 53 % Height))];
        _still = new uint[Width * Height];
        _frame = new uint[Width * Height];
    }

    public int Width { get; }
    public int Height { get; }
    /// Where the dock's top left corner is in the picture.
    public int DockX { get; }
    public int DockY { get; }
    private int Edge => DockY;

    /// Draws a frame into target: the scenery as far as it has grown, and maybe the particles, a step further if they move.
    public void Draw(WriteableBitmap target, double growth, bool withParticles, bool moveParticles)
    {
        DrawStill(growth);
        if (moveParticles) _tick++;
        _still.CopyTo(_frame, 0);
        for (var i = 0; withParticles && i < Particles; i++) DrawParticle(i, moveParticles);
        target.WritePixels(new Int32Rect(0, 0, Width, Height), _frame, Width * 4, 0);
    }

    private void DrawStill(double growth)
    {
        if (growth == _growth) return;
        _growth = growth;
        Array.Clear(_still);
        if (_edge == DockEdge.Bottom) DrawStanding();
        else if (_edge == DockEdge.Top) DrawHanging();
        else DrawUpright(_edge == DockEdge.Left ? 1 : -1);
    }

    /// How far something has grown that starts and is done at these points of the whole growth.
    private double Grown(double start, double done)
    {
        var part = Math.Clamp((_growth - start) / (done - start), 0, 1);
        return part * part * (3 - 2 * part);
    }

    /// From 0 up to 1, different for each place, so that not everything grows at once.
    private static double Chance(int x, int y) => Noise(x, y) % 100 / 100.0;

    private void DrawParticle(int i, bool move)
    {
        var x = i * 37 % 100 / 100.0 * Width;
        if (_kind == SceneKind.Grass)
        {
            if (i > 13 || Math.Sin(_tick / 9.0 + i) < -0.1) return;
            var home = Edge == RoomAbove ? 20 + i * 11 % 34 : 6 + i * 53 % (Height - 12);
            var (flyX, flyY) = ((int)(x + 4 * Math.Sin(_tick / 25.0 + i)), (int)(home + 3 * Math.Cos(_tick / 20.0 + i)));
            if (!IsDock(flyX, flyY)) Dot(_frame, flyX, flyY, 'y');
            return;
        }
        var blossom = _kind != SceneKind.Snow;
        if (move) _fall[i] += (0.35 + i % 4 * 0.15) * (blossom ? 0.7 : 1);
        if (_fall[i] > Height) _fall[i] = 0;
        x += blossom ? -0.6 * _fall[i] + 2 * Math.Sin(_tick / 8.0 + i) : 2 * Math.Sin(_tick / 14.0 + i);
        x = (x % Width + Width) % Width;
        if (IsDock((int)x, (int)_fall[i])) return; // Behind it.
        Dot(_frame, (int)x, (int)_fall[i], blossom ? 'p' : 'w');
        if (blossom && i % 2 == 1) Dot(_frame, (int)x + 1, (int)_fall[i], 'p');
    }

    private bool IsDock(int x, int y) => x >= DockX && x < _dockRight && y >= DockY && y < _dockBottom;

    private void DrawStanding()
    {
        if (_kind == SceneKind.Snow) DrawSnow(DockX, _dockRight);
        else if (_kind == SceneKind.Grass) DrawGrass(DockX, _dockRight);
        else DrawCherryGarden(DockX, _dockRight);
    }

    private void DrawHanging()
    {
        var edge = _dockBottom - 1;
        if (_kind == SceneKind.Snow)
        {
            int[] icicles = [2, 4, 7, 3, 1, 2, 5, 3, 1, 1, 3, 6, 9, 5, 2, 1, 2, 4, 2];
            for (var x = DockX + 3; x < _dockRight - 3; x++)
            {
                var late = 0.25 * Chance(x, 1);
                var part = Grown(late, late + 0.5);
                var length = Round(icicles[x % icicles.Length] * part);
                for (var y = 0; part > 0 && y <= length; y++) Dot(x, edge + y, y == 0 ? 's' : y == length && length > 3 ? 'w' : 'i');
            }
            const int span = 34; // A string of lights sags between hooks.
            for (var x = DockX + 6; x < _dockRight - 6; x++)
            {
                var along = (x - DockX - 6) % span / (double)span;
                var y = edge + 3 + Round(32 * along * (1 - along));
                var across = (x - DockX) / (double)(_dockRight - DockX);
                if (across < Grown(0.3, 0.75)) Dot(x, y, 'k');
                if ((x - DockX) % 7 != 3 || across >= Grown(0.45, 1)) continue; // The lights go on one by one.
                var color = "rygi"[(x - DockX) / 7 % 4];
                foreach (var (dx, dy) in ((int, int)[])[(0, 1), (0, 2), (1, 1), (1, 2)]) Dot(x + dx, y + dy, color);
            }
        }
        else if (_kind == SceneKind.Grass)
        {
            for (var x = DockX + 3; x < _dockRight - 3; x++)
            {
                if (Chance(x, 8) >= Grown(0, 0.35)) continue;
                Dot(x, edge, 'G');
                Dot(x, edge + 1, x % 3 == 0 ? 'g' : 'G');
                var late = 0.3 * Chance(x, 9);
                if (Noise(x, 1) % 4 == 0) Vine(x, edge + 1, 3 + Noise(x, 2) % 5, false, Grown(0.2 + late, 0.6 + late));
            }
            for (var x = DockX + 9; x < _dockRight - 6; x += 13)
            {
                var late = 0.25 * Chance(x, 9);
                Vine(x, edge + 1, 9 + Noise(x, 3) % 10, true, Grown(0.15 + late, 0.75 + late));
            }
        }
        else
        {
            var (middle, reach) = ((DockX + _dockRight) / 2, (_dockRight - DockX) / 2 * Grown(0, 0.4));
            for (var x = DockX + 3; x < _dockRight - 3; x++)
                if (Math.Abs(x - middle) < reach) Dot(x, edge, x % 9 < 7 ? 'b' : 'B');
            var lanterns = ((int[])[22, 50, 79]).Select(part => DockX + (_dockRight - DockX) * part / 100).ToList();
            for (var x = DockX + 6; x < _dockRight - 6; x += 4)
            {
                var late = 0.35 * Chance(x, 9);
                if (!lanterns.Any(lantern => x >= lantern - 2 && x <= lantern + 8)) Strand(x, edge + 1, 4 + Noise(x, 4) % 14, Grown(0.2 + late, 0.65 + late));
            }
            foreach (var x in lanterns)
            {
                var lowered = Round(11 * Grown(0.45, 0.9)); // Lets the lantern down from behind the dock.
                for (var y = 1; y < lowered - 5; y++) Dot(x + 3, edge + y, 'k');
                Sprite(Lantern[Math.Max(0, 6 - lowered)..6], x, edge + lowered);
            }
        }
    }

    /// Inward is 1 if the screen is to the right of the dock, or -1 if it is to the left.
    private void DrawUpright(int inward)
    {
        var (middle, side) = ((DockX + _dockRight) / 2, inward > 0 ? _dockRight : DockX - 1);
        var top = new Dictionary<int, int>();
        for (var x = DockX; x < _dockRight; x++)
        {
            var fromEnd = Math.Min(x - DockX, _dockRight - 1 - x);
            top[x] = Edge + 1 - Round((Math.Min(fromEnd + 1, 4) + 1) * Grown(0, 0.35));
            for (var y = top[x]; y <= Edge; y++) Dot(x, y, EndColor(x, y, top[x]));
        }
        if (_kind == SceneKind.Snow) Build(Snowman, middle - 5, top[middle], Grown(0.3, 0.8));
        else if (_kind == SceneKind.Grass) Rise(Bunny, middle - 4, top[middle] - 1, Grown(0.45, 0.75));
        else SmallTree(middle - 1 + inward, top[middle], 9, 5, 0.2);

        for (var y = Edge + 12; y < _dockBottom - 8; y++)
        {
            var down = (y - Edge) / (double)(_dockBottom - Edge);
            var up = 1 - down;
            if (_kind == SceneKind.Snow)
            {
                if ((y - Edge - 12) % 19 != 0) continue;
                int[] ledge = [2, 4, 5, 3, 1, 1]; // Snow caught on the side, with an icicle under it.
                var part = Grown(0.15 + 0.4 * down, 0.5 + 0.5 * down);
                for (var row = 0; row < ledge.Length; row++)
                    for (var i = 0; i < Round(ledge[row] * part); i++) Dot(side + inward * i, y + row, row < 2 ? 'w' : row == 2 ? 's' : 'i');
            }
            else if (_kind == SceneKind.Grass)
            {
                if (up >= Grown(0, 0.85)) continue; // Climbs from the bottom.
                var x = side + inward * Round(1 + Math.Sin(y / 4.0));
                Dot(x, y, 'G');
                if (y % 4 == 0) foreach (var i in (int[])[1, 2]) Dot(x + inward * i, y - i + 1, 'g');
                if (y % 23 == 7) Bloom(x + (inward > 0 ? 1 : -3), y + 1, Grown(0.25 + 0.5 * up, 0.5 + 0.5 * up));
            }
            else
            {
                if (up >= Grown(0, 0.75)) continue;
                var x = side + inward * Round(0.6 + 0.8 * Math.Sin(y / 6.0));
                var part = Grown(0.2 + 0.45 * up, 0.55 + 0.45 * up);
                Dot(x, y, 'b');
                Dot(x - inward, y, 'B');
                if ((y - Edge) % 17 == 0) Blossom(x + inward * 2, y, (2 + Noise(y, 7) % 2) * part);
                else if ((y - Edge) % 17 == 8) Blossom(x + inward, y, part);
            }
        }
    }

    private char EndColor(int x, int y, int top) => _kind switch
    {
        SceneKind.Snow => y == Edge ? 's' : 'w',
        SceneKind.Grass => y == top ? 'g' : y == top + 1 ? 'G' : 'd',
        _ => y > top + 1 ? 'G' : y == top ? 'p' : 'q',
    };

    private void Vine(int x, int top, int fullLength, bool withFlower, double part)
    {
        var length = Round(fullLength * part);
        for (var i = 0; i < length; i++)
        {
            var sway = Round(0.8 * Math.Sin(i / 3.0 + x));
            Dot(x + sway, top + i, 'G');
            if (i % 3 == 1) Dot(x + sway + (i % 2 == 0 ? 1 : -1), top + i, 'g');
        }
        if (withFlower) Bloom(x - 1 + Round(0.8 * Math.Sin(length / 3.0 + x)), top + length + 2, part);
    }

    /// Blossoms hanging in a row, wide at the top and thin at the end.
    private void Strand(int x, int top, int length, double part)
    {
        for (var i = 0; i < Round(length * part); i++)
        {
            var half = i < length / 3 ? 1.5 : i < length * 2 / 3 ? 1 : 0.5;
            for (var dx = (int)-half; dx <= half; dx++)
                if (Noise(x + dx, i) % 6 != 0) Dot(x + dx, top + i, "plqp"[Noise(x + dx, i + 9) % 4]);
        }
    }

    private void DrawSnow(int left, int right)
    {
        int[] icicles = [0, 0, 1, 2, 1, 0, 0, 0, 1, 0, 0, 0, 0];
        var surface = new Dictionary<int, int>();
        for (var x = left; x < right; x++)
        {
            var fromEnd = Math.Min(x - left, right - 1 - x);
            var mound = Math.Max(0, 5 * (1 - Math.Abs(right - 13 - x) / 20.0));
            var rounding = fromEnd switch { 0 => 4, 1 => 2, 2 => 1, _ => 0 };
            var top = Round(Edge - 3 - 1.4 * Math.Sin(x / 11.0) - 1.1 * Math.Sin(x / 5.0 + 2) - mound) + rounding;
            var late = 0.2 * Chance(x / 4, 1);
            surface[x] = top = Edge + 1 - Round((Edge + 1 - top) * Grown(0.1 + late, 0.65 + late));
            var bottom = Edge + (fromEnd < 3 ? 0 : Round(icicles[x % 13] * Grown(0.6, 1)));
            for (var y = top; y <= bottom; y++) Dot(x, y, y > Edge ? 'i' : y == Edge ? 's' : 'w');
        }
        Build(Snowman, right - 18, surface[right - 13], Grown(0.4, 0.95));
        Rise(Pine, left + 9, surface[left + 13] + 1, Grown(0.3, 0.75));
        Rise(Pine, left + 20, surface[left + 24] + 1, Grown(0.4, 0.85));
        for (var i = 0; i < 60; i++) // The snow that piles up.
        {
            var x = left + Noise(i, 11) % (right - left);
            var part = (_growth - 0.6 * Chance(i, 12)) / 0.3;
            if (part is > 0 and < 1) Dot(x, (int)(part * surface[x]), 'w');
        }
    }

    private void DrawGrass(int left, int right)
    {
        int[] steps = [3, 6, 6, 3, 3, 6, 3, 3, 9, 3];
        var surface = new Dictionary<int, int>();
        for (var x = left + 2; x < right - 2; x++)
        {
            var height = right - x < 20 ? 6 : steps[((x - left - 2) >> 3) % 10];
            var late = 0.25 * Chance((x - left - 2) >> 3, 1);
            var top = Edge + 2 - Round((height + 1) * Grown(late, late + 0.4));
            surface[x] = top;
            for (var y = top; y <= Edge + 1; y++)
            {
                var depth = y - top;
                Dot(x, y, depth == 0 ? 'g' : depth == 1 || (depth == 2 && x % 3 == 0) ? 'G' : (x * 5 + y * 3) % 7 == 0 ? 'D' : 'd');
            }
            if (x * 13 % 7 != 0) continue;
            var blade = Round((x % 2 == 1 ? 2 : 1) * Grown(0.35 + late, 0.6 + late));
            for (var i = 1; i <= blade; i++) Dot(x, top - i, 'g');
        }
        Rise(Bunny, right - 16, surface[right - 12] - 1, Grown(0.7, 0.95));
        Rise(Mushroom, left + 13, surface[left + 15] - 1, Grown(0.5, 0.8));
        foreach (var offset in (int[])[30, 58, 84, 120, 150, 184])
        {
            var late = 0.25 * Chance(offset, 1);
            if (left + offset < right - 24) Rise(Flower, left + offset - 1, surface[left + offset] - 1, Grown(0.4 + late, 0.75 + late));
        }
    }

    /// Several small trees, a red gate and a lantern on ground covered in petals.
    private void DrawCherryGarden(int left, int right)
    {
        var ground = PetalGround(left, right);
        var width = right - left;
        SmallTree(left + 17, ground[left + 17], 11, 7, 0.15);
        SmallTree(left + width * 40 / 100, ground[left + width * 40 / 100], 8, 5, 0.3);
        SmallTree(left + width * 72 / 100, ground[left + width * 72 / 100], 9, 6, 0.2);
        SmallTree(right - 15, ground[right - 15], 12, 7, 0.35);
        var gate = left + width * 55 / 100;
        Build(Gate, gate - 9, ground[gate] + 1, Grown(0.3, 0.75));
        Build(Lantern, left + width * 25 / 100, ground[left + width * 25 / 100] + 1, Grown(0.45, 0.8));
    }

    private Dictionary<int, int> PetalGround(int left, int right)
    {
        var surface = new Dictionary<int, int>();
        for (var x = left; x < right; x++)
        {
            var fromEnd = Math.Min(x - left, right - 1 - x);
            var top = Edge - Math.Min(fromEnd / 2, Round(4 * (0.6 + 0.4 * Math.Sin(x / 13.0))));
            var late = 0.15 * Chance(x / 4, 1);
            surface[x] = top = Edge + 1 - Round((Edge + 1 - top) * Grown(late, late + 0.35));
            for (var y = top; y <= Edge; y++)
                Dot(x, y, y > top + 1 ? 'G' : Noise(x, y) % 5 == 0 ? 'l' : y == top ? 'p' : 'q');
            if (Noise(x, 5) % 9 == 0 && Chance(x, 7) < Grown(0.5, 1)) Dot(x, Edge + 1 + Noise(x, 6) % 2, 'p'); // A few petals spill over the edge.
        }
        return surface;
    }

    /// The trunk goes up first, carrying the blossoms that then open.
    private void SmallTree(int x, int ground, int fullHeight, int radius, double start)
    {
        var up = Grown(start, start + 0.35);
        if (up == 0) return;
        var trunkHeight = Round(fullHeight * up);
        for (var j = -1; j < trunkHeight; j++)
        {
            Dot(x + j / 5, ground - j, 'a');
            Dot(x + 1 + j / 5, ground - j, 'b');
            Dot(x + 2 + j / 5, ground - j, 'B');
        }
        var top = ground - trunkHeight;
        var (first, second, last) = (Grown(start + 0.15, start + 0.55), Grown(start + 0.2, start + 0.6), Grown(start + 0.1, start + 0.65));
        Blossom(x + 2 - Round((radius + 1) * first), top, (radius - 2) * first);
        Blossom(x + 2 + Round(radius * second), top + 1, (radius - 2) * second);
        Blossom(x + 2, top - Round(3 * last), radius * last);
    }

    /// A round cluster lit from the top left, with a ragged edge.
    private void Blossom(int centerX, int centerY, double radius)
    {
        if (radius < 0.5) return;
        var reach = (int)Math.Ceiling(radius);
        for (var y = -reach; y <= reach; y++)
            for (var x = -reach; x <= reach; x++)
            {
                var distance = x * x + y * y;
                var noise = Noise(centerX + x, centerY + y);
                if (distance > radius * radius + 1 || (distance > (radius - 1) * (radius - 1) && noise % 3 == 0)) continue;
                var shade = (x * 0.5 + y) / radius + noise % 5 * 0.12 - 0.24;
                Dot(centerX + x, centerY + y, shade < -0.6 ? 'l' : shade < 0.1 ? 'p' : shade < 0.65 ? 'q' : 'Q');
            }
    }

    /// The same two numbers always give the same result, so a scene looks the same each time it is drawn.
    private static int Noise(int x, int y)
    {
        var n = unchecked((uint)(x * 374761393 + y * 668265263));
        n = (n ^ (n >> 13)) * 1274126177;
        return (int)((n ^ (n >> 16)) & 0xFFFF);
    }

    /// Comes up out of the ground.
    private void Rise(string[] rows, int x, int ground, double part) => Sprite(rows[..Round(rows.Length * part)], x, ground);

    /// Goes up from its lowest row.
    private void Build(string[] rows, int x, int ground, double part) => Sprite(rows[(rows.Length - Round(rows.Length * part))..], x, ground);

    /// A bud that opens into a flower.
    private void Bloom(int x, int bottom, double part)
    {
        if (part >= 1) Sprite(Flower[..3], x, bottom);
        else if (part > 0) Dot(x + 1, bottom - 1, part < 0.6 ? 'g' : 'r');
    }

    private void Sprite(string[] rows, int x, int bottom)
    {
        for (var j = 0; j < rows.Length; j++)
            for (var i = 0; i < rows[j].Length; i++)
                if (rows[j][i] != '.') Dot(x + i, bottom - rows.Length + 1 + j, rows[j][i]);
    }

    private void Dot(int x, int y, char color) => Dot(_still, x, y, color);

    private void Dot(uint[] pixels, int x, int y, char color)
    {
        if (x >= 0 && x < Width && y >= 0 && y < Height) pixels[y * Width + x] = Palette[color];
    }

    private static int Round(double value) => (int)Math.Floor(value + 0.5);
}
