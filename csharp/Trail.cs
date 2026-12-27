using System.Windows;
using System.Windows.Media;

namespace CustomDock;

/// Snow: every window is a wooden sign, and a snowman hops to the chosen one.
public sealed class Trail : SwitchScene
{
    private static readonly string[]
        SnowmanRows = ["...kkkk...", "...kkkk...", "..kkkkkk..", "...wwww...", "..wkwwkw..", "..wwoooo..", "..wwwwws..",
            "..rrrrrr..", ".wwwwrrws.", "bwwkwrrwwb", "wwwwwwwwws", "wwwkwwwwss", ".wwwwwwss."],
        PineRows = ["....w....", "...wee...", "..weeee..", "...eee...", "..wweee..", ".weeeeee.", "...eee...", ".wweeeee.",
            "weeeeeeee", "....b....", "....b...."];
    private static readonly Drawing Ground = DrawGround(), Snowman = Pixels(10, 13, dot => Sprite(dot, SnowmanRows, 0, 12));
    private static readonly Brush Snow = Solid(0xfff6f8fc), Post = Solid(0xff523126), PostLight = Solid(0xff93654a);

    private double _snowman, _snowmanSpeed;

    private double GroundHeight => Math.Round(ScreenHeight * 0.72 / Cell) * Cell;

    protected override void Settle()
    {
        base.Settle();
        (_snowman, _snowmanSpeed) = (Chosen, 0);
    }

    protected override void OnChosen(int direction) =>
        Scatter(Middle(Signs[Chosen].Place), GroundHeight - 4, -direction * 40, -60, Cell, Snow);

    protected override bool Move(double seconds) => Spring(ref _snowman, ref _snowmanSpeed, Chosen, 240, 25, seconds);

    protected override void PlaceSigns()
    {
        var ground = GroundHeight;
        PlaceRow((i, middle, height) => new(middle, ground - 56 - height - 14 * Signs[i].Growth));
    }

    protected override void Draw(DrawingContext dc)
    {
        var ground = GroundHeight;
        DrawAt(dc, Ground, (ScreenWidth - 232 * Cell) / 2, ground - 20 * Cell);
        foreach (var sign in Signs) DrawPost(dc, sign, ground);
        DrawSnowman(dc, ground);
        for (var i = 0; i < Signs.Count; i++)
        {
            DrawSign(dc, i);
            var place = Signs[i].Place;
            dc.DrawRoundedRectangle(Snow, null, new(place.X + 8, place.Y - 5, place.Width - 16, 7), 3, 3);
            dc.DrawRoundedRectangle(Snow, null, new(place.X + place.Width * 0.55, place.Y - 9, place.Width * 0.25, 8), 3, 3);
        }
    }

    private static void DrawPost(DrawingContext dc, Sign sign, double ground)
    {
        var (middle, top, foot) = (Middle(sign.Place), sign.Place.Bottom - 4, ground + 6);
        dc.DrawRectangle(Post, null, new(middle - 5, top, 10, foot - top));
        dc.DrawRectangle(PostLight, null, new(middle - 5, top, 4, foot - top));
        dc.DrawRectangle(Snow, null, new(middle - 14, foot - 5, 28, 9));
    }

    private void DrawSnowman(DrawingContext dc, double ground)
    {
        var from = Math.Clamp((int)Math.Floor(_snowman), 0, Signs.Count - 1);
        var to = Math.Min(Signs.Count - 1, from + 1);
        var part = _snowman - from;
        var x = Middle(Signs[from].Place) * (1 - part) + Middle(Signs[to].Place) * part + 12;
        var hop = Math.Abs(_snowman - Math.Round(_snowman)) * 70; // It hops behind the signs.
        DrawAt(dc, Snowman, x, ground + 8 - 13 * Cell - hop);
    }

    private static Drawing DrawGround() => Pixels(232, 34, dot =>
    {
        int[] icicles = [0, 0, 1, 3, 1, 0, 0, 2, 1, 0, 0, 0, 0];
        static int Surface(int x) => (int)Math.Round(20 - 1.5 * Math.Sin(x / 11.0) - 1.2 * Math.Sin(x / 5.0 + 2));
        for (var x = 0; x < 232; x++)
        {
            var fromEnd = Math.Min(x, 231 - x);
            var top = Surface(x) + fromEnd switch { 0 => 4, 1 => 2, 2 => 1, _ => 0 };
            var bottom = 27 + (fromEnd < 3 ? -1 : icicles[x % 13]);
            for (var y = top; y <= bottom; y++) dot(x, y, y > 27 ? 'i' : y > 25 ? 's' : 'w');
        }
        Sprite(dot, PineRows, 2, Surface(6) + 1);
        Sprite(dot, PineRows, 221, Surface(225) + 1);
    });
}
