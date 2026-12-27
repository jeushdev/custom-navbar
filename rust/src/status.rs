//! Battery, network and the track that is playing.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::Duration;
use windows::core::{Error, Result, RuntimeType};
use windows::Foundation::{AsyncOperationCompletedHandler, IAsyncOperation};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playback,
};
use windows::Networking::Connectivity::{NetworkInformation, NetworkStatusChangedEventHandler};
use windows::Win32::Foundation::ERROR_TIMEOUT;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

#[derive(Clone, Debug, PartialEq)]
pub struct Battery {
    pub percent: u8,
    pub plugged_in: bool,
    pub saver_on: bool,
    /// Until it is empty, if Windows knows.
    pub minutes_left: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    pub name: String,
    pub bars: u8,
    pub is_wifi: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub label: String,
    pub is_playing: bool,
}

/// None on a PC without a battery.
pub fn battery() -> Option<Battery> {
    let mut power = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut power) }.ok()?;
    (power.BatteryLifePercent <= 100).then_some(Battery {
        percent: power.BatteryLifePercent,
        plugged_in: power.ACLineStatus == 1,
        saver_on: power.SystemStatusFlag == 1,
        minutes_left: (power.BatteryLifeTime != u32::MAX).then_some(power.BatteryLifeTime / 60),
    })
}

/// None without internet, or while the network service restarts, for example after sleep.
pub fn network() -> Option<Network> {
    let profile = NetworkInformation::GetInternetConnectionProfile().ok()?;
    Some(Network {
        name: profile.ProfileName().ok()?.to_string(),
        bars: profile.GetSignalBars().and_then(|bars| bars.Value()).unwrap_or(5),
        is_wifi: profile.IsWlanConnectionProfile().ok()?,
    })
}

/// Turns true when the network has changed.
pub fn network_news() -> Arc<AtomicBool> {
    let news = Arc::new(AtomicBool::new(true));
    let tell = news.clone();
    let _ = NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| {
        tell.store(true, Ordering::Relaxed);
        Ok(())
    }));
    news
}

/// How long a player may take to answer. One that hangs would hold up the clock and the apps too.
const PATIENCE: Duration = Duration::from_millis(400);

/// Waits for the answer, but not forever.
fn finish<T: RuntimeType + 'static>(asked: &IAsyncOperation<T>, patience: Duration) -> Result<T> {
    let (send, done) = channel();
    asked.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
        let _ = send.send(());
        Ok(())
    }))?;
    if done.recv_timeout(patience).is_err() {
        let _ = asked.Cancel();
        return Err(Error::from_hresult(ERROR_TIMEOUT.to_hresult()));
    }
    asked.GetResults()
}

/// Talks to the player that has the media keys. Its calls wait for the player, so use it away from the dock's own thread.
pub struct Media(Manager);

impl Media {
    pub fn new() -> Result<Self> {
        Ok(Media(finish(&Manager::RequestAsync()?, Duration::from_secs(5))?))
    }

    /// The title, the artist, whether it plays and how far it is, from 0 to 1.
    pub fn song(&self) -> Option<(String, String, bool, f64)> {
        let (title, artist, is_playing) = self.playing()?;
        let at = || -> Result<f64> {
            let line = self.0.GetCurrentSession()?.GetTimelineProperties()?;
            // Players only tell now and then, so the time since then counts too. Both are in ticks of 100 ns.
            let since = if is_playing {
                crate::usage::now() * 10_000_000 + 116_444_736_000_000_000 - line.LastUpdatedTime()?.UniversalTime
            } else {
                0
            };
            let (start, end) = (line.StartTime()?.Duration, line.EndTime()?.Duration);
            Ok((line.Position()?.Duration - start + since.max(0)) as f64 / (end - start) as f64)
        };
        Some((title, artist, is_playing, at().ok().filter(|at| at.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0)))
    }

    /// None if nothing plays.
    pub fn track(&self) -> Option<Track> {
        let (title, artist, is_playing) = self.playing()?;
        Some(Track { label: if artist.trim().is_empty() { title } else { format!("{title} · {artist}") }, is_playing })
    }

    /// The player can also exit between finding it and reading it.
    fn playing(&self) -> Option<(String, String, bool)> {
        let session = self.0.GetCurrentSession().ok()?;
        let media = finish(&session.TryGetMediaPropertiesAsync().ok()?, PATIENCE).ok()?;
        let (title, artist) = (media.Title().ok()?.to_string(), media.Artist().unwrap_or_default().to_string());
        if title.trim().is_empty() {
            return None;
        }
        let is_playing = session
            .GetPlaybackInfo()
            .and_then(|info| info.PlaybackStatus())
            .is_ok_and(|status| status == Playback::Playing);
        Some((title, artist, is_playing))
    }

    pub fn previous(&self) -> Result<bool> {
        finish(&self.0.GetCurrentSession()?.TrySkipPreviousAsync()?, PATIENCE)
    }

    pub fn play_or_pause(&self) -> Result<bool> {
        finish(&self.0.GetCurrentSession()?.TryTogglePlayPauseAsync()?, PATIENCE)
    }

    pub fn next(&self) -> Result<bool> {
        finish(&self.0.GetCurrentSession()?.TrySkipNextAsync()?, PATIENCE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn does_not_wait_forever_for_a_player() {
        let start = Instant::now();
        assert!(finish(&Manager::RequestAsync().unwrap(), Duration::ZERO).is_err());
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
