using System.Windows;
using System.Windows.Media;

namespace CustomDock;

/// Grass: every window is a car of a train, which rolls until the chosen one is in the middle. The icons above show the
/// whole train.
public sealed class Train : SwitchScene
{
    private const double CarWidth = 292, CarStep = CarWidth + 18, EngineCell = 7, WheelSize = 17;

    private static readonly string[]
        FlowerRows = [".r.", "ryr", ".r.", ".G.", "GG."],
        EngineRows = ["....kkkk............", "....kkkk....yy......", ".....kk.....yy..rrrrrrr", ".....kk....kkkk.riiiiir",
            ".....kk....kkkk.riiiiir", "..rrrrrrrrrrrrrrriiiiir", ".rrrrrrrrrrrrrrrrrrrrrr", "yrrrrrrrrrrrrrrrrrrrrrr",
            "yrrroooooooooooooooooor", ".rrroooooooooooooooooor", "kkkkkkkkkkkkkkkkkkkkkkk"];
    private static readonly Drawing
        Rails = DrawRails(), Engine = Pixels(23, 11, dot => Sprite(dot, EngineRows, 0, 10), EngineCell), Wheel = DrawWheel();
    private static readonly Brush
        Iron = Solid(0xff2b2f38), Roof = Solid(0xffefe2cc), Shine = Solid(0x40ffffff), Dim = Solid(0x610c101c), Marked = Solid(0x33ffffff);
    private static readonly Brush[] CarColors =
        [Solid(0xffd9573f), Solid(0xff3f8f35), Solid(0xff3f6fb5), Solid(0xffc4648f), Solid(0xffb8791f), Solid(0xff2f6b4a)];

    private double _middle, _speed;

    /// The train would roll away under the mouse.
    public override bool PointingChooses => false;

    private double CarTop => Math.Round(ScreenHeight * 0.417);
    private double RailHeight => CarTop + 214;
    private double IconStep => Math.Min(44, (ScreenWidth - 80) / Signs.Count);
    private Rect Overview
    {
        get
        {
            var width = Math.Max(Signs.Count * IconStep + 20, 240);
            return new((ScreenWidth - width) / 2, CarTop - 112, width, 70);
        }
    }

    protected override void Settle()
    {
        base.Settle();
        (_middle, _speed) = (Chosen, 0);
    }

    protected override void OnChosen(int direction) { }

    protected override bool Move(double seconds) => Spring(ref _middle, ref _speed, Chosen, 170, 21, seconds);

    /// It rolls in from the left.
    private double CarX(double index) => (ScreenWidth - CarWidth) / 2 + (index - _middle) * CarStep - (1 - Presence) * 240;

    protected override void PlaceSigns()
    {
        for (var i = 0; i < Signs.Count; i++)
        {
            var sign = Signs[i];
            sign.Place = new(CarX(i), CarTop, CarWidth, 210);
            sign.Picture = new(CarX(i) + CarWidth / 2 - 132, CarTop + 10, 264, 165);
            sign.Light = 0.62 + 0.38 * sign.Growth;
        }
    }

    protected override int? SignAtUnits(Point point)
    {
        for (var i = 0; i < Signs.Count; i++)
            if (IconPlace(i).Contains(point)) return i;
        return Overview.Contains(point) ? Chosen : base.SignAtUnits(point);
    }

    private Rect IconPlace(int index)
    {
        var overview = Overview;
        return new(Middle(overview) + (index - Signs.Count / 2.0) * IconStep, overview.Y + 5, IconStep, 40);
    }

    protected override void Draw(DrawingContext dc)
    {
        var rail = RailHeight;
        DrawAt(dc, Rails, 0, rail - 8 * Cell);
        var engine = CarX(0) - 23 * EngineCell - 18;
        if (engine + CarStep > 0)
        {
            DrawAt(dc, Engine, engine, rail - 14 - 11 * EngineCell);
            foreach (var x in (int[])[22, 66, 128]) DrawTurningWheel(dc, engine + x, rail);
            dc.DrawRectangle(Iron, null, new(engine + 158, rail - 34, 24, 7));
        }
        for (var i = 0; i < Signs.Count; i++)
        {
            var x = CarX(i);
            if (x < ScreenWidth + 30 && x + CarStep > 0) DrawCar(dc, i, x, rail);
        }
        DrawOverview(dc);
    }

    private void DrawCar(DrawingContext dc, int index, double x, double rail)
    {
        var (sign, top) = (Signs[index], CarTop);
        if (index < Signs.Count - 1) dc.DrawRectangle(Iron, null, new(x + CarWidth - 4, rail - 34, 26, 7));
        dc.DrawRectangle(Iron, null, new(x + 10, rail - 32, CarWidth - 20, 10));
        Rect body = new(x, top - 4, CarWidth, 190), roof = new(x - 6, top - 14, CarWidth + 12, 14);
        dc.DrawRoundedRectangle(CarColors[index % CarColors.Length], null, body, 8, 8);
        dc.DrawRoundedRectangle(Roof, null, roof, 5, 5);
        dc.DrawRectangle(Shine, null, new(x, top + 176, CarWidth, 4));
        foreach (var wheel in (double[])[46, 86, CarWidth - 86, CarWidth - 46]) DrawTurningWheel(dc, x + wheel, rail);
        DrawPicture(dc, sign);
        if (index == Chosen) dc.DrawRoundedRectangle(null, ChosenPen, new(sign.Picture.X - 2, sign.Picture.Y - 2, 268, 169), 7, 7);
        dc.PushOpacity(1 - sign.Growth);
        dc.DrawRoundedRectangle(Dim, null, new(body.X, roof.Bottom, body.Width, body.Bottom - roof.Bottom), 6, 6);
        dc.DrawRoundedRectangle(Dim, null, roof, 5, 5);
        dc.Pop();
    }

    private void DrawTurningWheel(DrawingContext dc, double x, double rail)
    {
        dc.PushTransform(new TranslateTransform(x, rail - WheelSize));
        dc.PushTransform(new RotateTransform(-_middle * CarStep / WheelSize * 180 / Math.PI));
        dc.DrawDrawing(Wheel);
        dc.Pop();
        dc.Pop();
    }

    private void DrawOverview(DrawingContext dc)
    {
        var overview = Overview;
        dc.DrawRoundedRectangle(Board, EdgePen, overview, 14, 14);
        var size = Math.Min(26, IconStep - 6);
        for (var i = 0; i < Signs.Count; i++)
        {
            var place = IconPlace(i);
            if (i == Chosen) dc.DrawRoundedRectangle(Marked, null, new(place.X + 2, place.Y, place.Width - 4, place.Height), 9, 9);
            if (Signs[i].Icon is { } icon) dc.DrawImage(icon, new(Middle(place) - size / 2, place.Y + (place.Height - size) / 2, size, size));
        }
        var text = Title(Signs[Chosen], true, 9.5, overview.Width - 24);
        dc.DrawText(text, new(Middle(overview) - text.Width / 2, overview.Y + 57 - text.Height / 2));
    }

    private static Drawing DrawWheel()
    {
        var wheel = new DrawingGroup();
        using (var dc = wheel.Open())
        {
            var (iron, steel) = (Solid(0xff2b2f38), Solid(0xff9aa3ad));
            dc.DrawEllipse(iron, null, new(0, 0), WheelSize, WheelSize);
            dc.DrawEllipse(steel, null, new(0, 0), WheelSize - 5, WheelSize - 5);
            dc.DrawRectangle(iron, null, new(3 - WheelSize, -2, 2 * WheelSize - 6, 4));
            dc.DrawRectangle(iron, null, new(-2, 3 - WheelSize, 4, 2 * WheelSize - 6));
        }
        wheel.Freeze();
        return wheel;
    }

    private static Drawing DrawRails() => Pixels(240, 60, dot =>
    {
        for (var x = 0; x < 240; x++)
        {
            dot(x, 8, 't');
            dot(x, 9, 'T');
            if (x % 7 < 4)
            {
                dot(x, 10, 'b');
                dot(x, 11, 'B');
            }
            dot(x, 12, 'g');
            for (var y = 13; y < 60; y++) dot(x, y, y < 15 ? (Noise(x, y) % 3 == 0 ? 'g' : 'G') : Noise(x, y) % 7 == 0 ? 'D' : 'd');
        }
        foreach (var x in (int[])[9, 37, 64, 98, 139, 170, 205, 231]) Sprite(dot, FlowerRows, x, 13);
    });
}
