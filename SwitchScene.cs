using System.Globalization;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace CustomDock;

/// One open window in the switcher.
public sealed class Sign(nint window, string title, ImageSource? icon)
{
    public nint Window { get; } = window;
    public string Title { get; } = title;
    public ImageSource? Icon { get; } = icon;
    /// Without one, the app's icon shows instead.
    public bool HasPicture { get; set; }
    /// A still picture of the window, which moves together with the sign.
    public ImageSource? Still { get; set; }
    /// From 0, a small sign, to 1, the chosen one at full size.
    public double Growth { get; set; }
    /// Where the sign and the window's picture on it are drawn, and how bright the picture is, from 0 to 1.
    public Rect Place { get; set; }
    public Rect Picture { get; set; }
    public double Light { get; set; } = 1;
}

/// What the window switcher shows. Each scenery of the dock has its own. The screen is always 960 units wide here.
public abstract class SwitchScene : FrameworkElement
{
    protected const double ScreenWidth = 960, Cell = 4;
    private const double Gap = 9, BigSign = 250, SmallSign = 122, SideMargin = 20, PictureRatio = 0.625;
    /// The largest a window's picture gets.
    public static readonly Size LargestPicture = new(264, 165);

    private static readonly Dictionary<char, uint> Palette = new()
    {
        ['w'] = 0xfff6f8fc, ['s'] = 0xffc3d0e2, ['i'] = 0xffa9cdec, ['k'] = 0xff2b2f38, ['o'] = 0xffe8804a, ['r'] = 0xffd9573f,
        ['e'] = 0xff2f6b4a, ['b'] = 0xff6e4536, ['B'] = 0xff523126, ['a'] = 0xff93654a, ['p'] = 0xfff7b6cc, ['q'] = 0xffe58bae,
        ['l'] = 0xffffe3ec, ['Q'] = 0xffc4648f, ['g'] = 0xff6cc24a, ['G'] = 0xff3f8f35, ['d'] = 0xff8a5a3a, ['D'] = 0xff6b432a,
        ['y'] = 0xfff4c542, ['t'] = 0xff9aa3ad, ['T'] = 0xff6f7882,
    };
    protected static readonly Brush Board = Solid(0xed262624), White = Solid(0xffffffff);
    protected static readonly Pen EdgePen = Line(Solid(0x80ffffff), 1.5), ChosenPen = Line(White, 3);
    private static readonly Brush Shade = Solid(0x8c0c101c), NoPicture = Solid(0xff1b1b1a);
    private static readonly Typeface
        Regular = new(new("Segoe UI Variable Text, Segoe UI"), FontStyles.Normal, FontWeights.Normal, FontStretches.Normal),
        Bold = new(new("Segoe UI Variable Text, Segoe UI"), FontStyles.Normal, FontWeights.SemiBold, FontStretches.Normal);

    private readonly List<Bit> _bits = [];
    private readonly Random _random = new();

    /// A bit of snow or a petal that flies off.
    private sealed record Bit(double X, double Y, double SpeedX, double SpeedY, double Life, Brush Color, double Size);

    public IReadOnlyList<Sign> Signs { get; private set; } = [];
    public int Chosen { get; private set; }
    /// How far the scene has faded in, from 0 to 1.
    public double Presence { get; private set; }
    /// Whether pointing at a sign chooses it. Otherwise it takes a click.
    public virtual bool PointingChooses => true;
    public double Zoom => ActualWidth / ScreenWidth;
    protected double ScreenHeight => ActualHeight / Zoom;

    /// Starts with this sign already chosen, before anything shows.
    public void Reset(IReadOnlyList<Sign> signs, int chosen)
    {
        (Signs, Chosen, Presence) = (signs, chosen, 0);
        Settle();
        InvalidateVisual();
    }

    public void Choose(int index)
    {
        if (index == Chosen) return;
        var direction = Math.Sign(index - Chosen);
        Chosen = index;
        if (Presence > 0) OnChosen(direction);
    }

    /// Moves everything on by this many seconds. Returns whether anything still moves.
    public bool Advance(double seconds, bool animated)
    {
        InvalidateVisual();
        if (!animated)
        {
            Presence = 1;
            Settle();
            PlaceSigns();
            return false;
        }
        const double step = 0.004;
        var moves = false;
        for (var left = Math.Min(seconds, 0.05); left > 0; left -= step)
        {
            Presence = Approach(Presence, 1, 16 * step);
            for (var i = 0; i < Signs.Count; i++) Signs[i].Growth = Approach(Signs[i].Growth, Goal(i), 20 * step);
            moves = Move(step);
        }
        for (var i = _bits.Count - 1; i >= 0; i--)
        {
            var bit = _bits[i];
            _bits[i] = bit with { X = bit.X + bit.SpeedX * seconds, Y = bit.Y + bit.SpeedY * seconds, Life = bit.Life - seconds };
            if (_bits[i].Life <= 0) _bits.RemoveAt(i);
        }
        PlaceSigns();
        return moves || _bits.Count > 0 || Presence != 1 || Signs.Where((s, i) => s.Growth != Goal(i)).Any();
    }

    public int? SignAt(Point point) => SignAtUnits(new(point.X / Zoom, point.Y / Zoom));

    protected virtual int? SignAtUnits(Point point)
    {
        for (var i = 0; i < Signs.Count; i++)
            if (Signs[i].Place.Contains(point)) return i;
        return null;
    }

    /// Puts everything where it belongs at once.
    protected virtual void Settle()
    {
        for (var i = 0; i < Signs.Count; i++) Signs[i].Growth = Goal(i);
        _bits.Clear();
    }

    /// Something happens on the way to another sign. The direction is 1 or -1.
    protected abstract void OnChosen(int direction);
    /// Moves the scene's own things on. Returns whether any of them still moves.
    protected abstract bool Move(double seconds);
    protected abstract void PlaceSigns();
    protected abstract void Draw(DrawingContext dc);

    protected override void OnRender(DrawingContext dc)
    {
        if (Presence == 0 || Signs.Count == 0) return;
        dc.PushOpacity(Presence);
        dc.DrawRectangle(Shade, null, new(RenderSize));
        dc.PushTransform(new ScaleTransform(Zoom, Zoom));
        Draw(dc);
        foreach (var bit in _bits) dc.DrawRectangle(bit.Color, null, new(Snap(bit.X), Snap(bit.Y), bit.Size, bit.Size));
        dc.Pop();
        dc.Pop();
    }

    /// Lines the signs up. The chosen one is big, the others share what is left of the width. The function gets a sign's
    /// number, middle and height, and returns its middle and top.
    protected void PlaceRow(Func<int, double, double, Point> at)
    {
        var others = Signs.Count - 1;
        var small = others == 0 ? SmallSign : Math.Min(SmallSign, (ScreenWidth - 2 * SideMargin - BigSign) / others - Gap);
        var grown = Signs.Sum(s => s.Growth);
        var x = (ScreenWidth - Signs.Count * small - grown * (BigSign - small) - others * Gap) / 2;
        for (var i = 0; i < Signs.Count; i++)
        {
            var sign = Signs[i];
            var width = small + (BigSign - small) * sign.Growth;
            var header = 21 + 4 * sign.Growth;
            var picture = (width - 12) * PictureRatio;
            var height = header + picture + 6;
            var place = at(i, x + width / 2, height);
            sign.Place = new(place.X - width / 2, place.Y, width, height);
            sign.Picture = new(sign.Place.X + 6, place.Y + header, width - 12, picture);
            x += width + Gap;
        }
    }

    /// A sign with the app's icon, the window's title and its picture.
    protected void DrawSign(DrawingContext dc, int index)
    {
        var (sign, chosen) = (Signs[index], index == Chosen);
        var place = sign.Place;
        var (size, header) = (13 + 3 * sign.Growth, sign.Picture.Y - place.Y);
        var room = place.Width - size - 18;
        var fitsTitle = room >= 24; // With many windows, only the icon fits.
        dc.DrawRoundedRectangle(Board, EdgePen, place, 10, 10);
        DrawPicture(dc, sign, withIcon: fitsTitle);
        if (chosen) dc.DrawRoundedRectangle(null, ChosenPen, place, 10, 10);
        if (sign.Icon != null) dc.DrawImage(sign.Icon, new(place.X + (fitsTitle ? 7 : (place.Width - size) / 2), place.Y + (header - size) / 2 + 1, size, size));
        if (!fitsTitle) return;
        var text = Title(sign, chosen, 8 + 1.5 * sign.Growth, room);
        dc.DrawText(text, new(place.X + size + 12, place.Y + (header - text.Height) / 2 + 1));
    }

    /// The still picture of the window. Windows draws the live one on top.
    protected static void DrawPicture(DrawingContext dc, Sign sign, bool withIcon = true)
    {
        var place = sign.Picture;
        dc.DrawRectangle(NoPicture, null, place);
        if (sign.Still is { } still)
        {
            var scale = Math.Min(place.Width / still.Width, place.Height / still.Height);
            var (width, height) = (still.Width * scale, still.Height * scale);
            dc.DrawImage(still, new(place.X + (place.Width - width) / 2, place.Y + (place.Height - height) / 2, width, height));
            return;
        }
        if (sign.HasPicture || sign.Icon == null || !withIcon) return;
        var size = place.Height * 0.45;
        dc.DrawImage(sign.Icon, new(Middle(place) - size / 2, place.Y + (place.Height - size) / 2, size, size));
    }

    protected FormattedText Title(Sign sign, bool bold, double size, double width) =>
        new(sign.Title, CultureInfo.CurrentUICulture, FlowDirection.LeftToRight, bold ? Bold : Regular, size, White, Zoom)
        {
            MaxTextWidth = width, MaxLineCount = 1, Trimming = TextTrimming.CharacterEllipsis,
        };

    /// Lets five bits fly from here, each a little differently.
    protected void Scatter(double x, double y, double speedX, double speedY, double size, params Brush[] colors)
    {
        for (var i = 0; i < 5; i++)
            _bits.Add(new(x + Spread(30), y, speedX + Spread(25), speedY + Spread(20), 0.8 + Spread(0.3), colors[i % colors.Length], size));
    }

    protected double Goal(int index) => index == Chosen ? 1 : 0;

    /// Pulls a value towards its goal, a little past it and back. Returns whether it still moves.
    protected static bool Spring(ref double value, ref double speed, double goal, double stiffness, double damping, double seconds)
    {
        speed += ((goal - value) * stiffness - speed * damping) * seconds;
        value += speed * seconds;
        if (Math.Abs(goal - value) >= 0.002 || Math.Abs(speed) >= 0.02) return true;
        (value, speed) = (goal, 0);
        return false;
    }

    /// A picture of square pixels, each Cell units wide.
    protected static Drawing Pixels(int width, int height, Action<Action<int, int, char>> draw, double cell = Cell)
    {
        var pixels = new uint[width * height];
        draw((x, y, color) =>
        {
            if (x >= 0 && x < width && y >= 0 && y < height) pixels[y * width + x] = Palette[color];
        });
        var image = new DrawingGroup();
        RenderOptions.SetBitmapScalingMode(image, BitmapScalingMode.NearestNeighbor);
        image.Children.Add(new ImageDrawing(BitmapSource.Create(width, height, 96, 96, PixelFormats.Bgra32, null, pixels, width * 4),
            new(0, 0, width * cell, height * cell)));
        image.Freeze();
        return image;
    }

    protected static void Sprite(Action<int, int, char> dot, string[] rows, int x, int bottom)
    {
        for (var j = 0; j < rows.Length; j++)
            for (var i = 0; i < rows[j].Length; i++)
                if (rows[j][i] != '.') dot(x + i, bottom - rows.Length + 1 + j, rows[j][i]);
    }

    /// The same number for the same dot every time, so that the scenery always looks alike.
    protected static uint Noise(int x, int y)
    {
        var n = unchecked((uint)(x * 374761393 + y * 668265263));
        n = unchecked((n ^ (n >> 13)) * 1274126177);
        return (n ^ (n >> 16)) & 0xffff;
    }

    protected static void DrawAt(DrawingContext dc, Drawing drawing, double x, double y)
    {
        dc.PushTransform(new TranslateTransform(x, y));
        dc.DrawDrawing(drawing);
        dc.Pop();
    }

    protected static double Middle(Rect place) => place.X + place.Width / 2;

    protected static Brush Solid(uint argb)
    {
        var brush = new SolidColorBrush(Color.FromArgb((byte)(argb >> 24), (byte)(argb >> 16), (byte)(argb >> 8), (byte)argb));
        brush.Freeze();
        return brush;
    }

    protected static Pen Line(Brush brush, double width)
    {
        var pen = new Pen(brush, width);
        pen.Freeze();
        return pen;
    }

    private static double Approach(double value, double goal, double part) =>
        Math.Abs(goal - value) < 0.004 ? goal : value + (goal - value) * part;

    private double Spread(double range) => (_random.NextDouble() * 2 - 1) * range;
    private static double Snap(double value) => Math.Round(value / Cell) * Cell;
}
