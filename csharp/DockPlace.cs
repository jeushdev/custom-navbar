namespace CustomDock;

/// Where the dock is when it is showing, and its glass window, which other parts line up with.
public readonly record struct DockPlace(NativeRect Bounds, DockEdge Edge, nint Glass);
