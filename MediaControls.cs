using System.Runtime.InteropServices;
using Windows.Media.Control;

namespace CustomDock;

public sealed record TrackInfo(string Label, bool IsPlaying);

public sealed class MediaControls
{
    private GlobalSystemMediaTransportControlsSessionManager? _manager;

    public async Task<TrackInfo?> ReadAsync()
    {
        try
        {
            _manager ??= await GlobalSystemMediaTransportControlsSessionManager.RequestAsync();
            if (_manager.GetCurrentSession() is not { } session) return null;
            var media = await session.TryGetMediaPropertiesAsync();
            if (string.IsNullOrWhiteSpace(media?.Title)) return null;
            var label = string.IsNullOrWhiteSpace(media.Artist) ? media.Title : $"{media.Title} · {media.Artist}";
            var status = session.GetPlaybackInfo()?.PlaybackStatus;
            return new TrackInfo(label, status == GlobalSystemMediaTransportControlsSessionPlaybackStatus.Playing);
        }
        catch (COMException)
        {
            // The player can exit between finding its session and reading it.
            return null;
        }
    }

    public Task PreviousAsync() => SendAsync(async s => await s.TrySkipPreviousAsync());
    public Task PlayPauseAsync() => SendAsync(async s => await s.TryTogglePlayPauseAsync());
    public Task NextAsync() => SendAsync(async s => await s.TrySkipNextAsync());

    private async Task SendAsync(Func<GlobalSystemMediaTransportControlsSession, Task<bool>> command)
    {
        try
        {
            if (_manager?.GetCurrentSession() is { } session) await command(session);
        }
        catch (COMException)
        {
            // The player exited; the next refresh hides the controls.
        }
    }
}
