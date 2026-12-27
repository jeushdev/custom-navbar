namespace CustomDock;

/// Turns key presses into window switching while Alt is held. It is asked about each key by StartKey, on that thread.
public sealed class SwitchKeys(Func<bool> canOpen, Action opening, Action<int> step, Action<bool> finish)
{
    private const int Tab = 0x09, AnyAlt = 0x12, Escape = 0x1B, Left = 0x25, Up = 0x26, Right = 0x27, Down = 0x28, LeftAlt = 0xA4, RightAlt = 0xA5;

    private readonly HashSet<int> _kept = [];
    private bool _open;

    /// Returns whether to keep the key from Windows and the apps. Ctrl+Alt+Tab stays with Windows.
    public bool Keeps(int key, bool released, bool alt, bool shift, bool control)
    {
        if (released)
        {
            if (_open && key is AnyAlt or LeftAlt or RightAlt)
            {
                _open = false;
                finish(true);
            }
            return _kept.Remove(key);
        }
        if (!alt) return false;
        var by = key switch
        {
            Tab when !control => shift ? -1 : 1,
            Left or Up when _open => -1,
            Right or Down when _open => 1,
            _ => 0,
        };
        if (by != 0 && (_open || canOpen()))
        {
            if (!_open) opening();
            _open = true;
            step(by);
        }
        else if (key == Escape && _open)
        {
            _open = false;
            finish(false);
        }
        else return false;
        _kept.Add(key);
        return true;
    }
}
