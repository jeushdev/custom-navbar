//! Battery, network and the track that is playing.
use windows::core::Result;
use windows::Media::Control::{GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playback};
use windows::Networking::Connectivity::NetworkInformation;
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
pub struct Network { pub name: String, pub bars: u8, pub is_wifi: bool }

#[derive(Clone, Debug, PartialEq)]
pub struct Track { pub label: String, pub is_playing: bool }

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

/// Talks to the player that has the media keys. Its calls wait for the player, so use it away from the dock's own thread.
pub struct Media(Manager);

impl Media {
    pub fn new() -> Result<Self> {
        Ok(Media(Manager::RequestAsync()?.get()?))
    }

    /// None if nothing plays. The player can also exit between finding it and reading it.
    pub fn track(&self) -> Option<Track> {
        let session = self.0.GetCurrentSession().ok()?;
        let media = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
        let (title, artist) = (media.Title().ok()?.to_string(), media.Artist().unwrap_or_default().to_string());
        if title.trim().is_empty() {
            return None;
        }
        Some(Track {
            label: if artist.trim().is_empty() { title } else { format!("{title} · {artist}") },
            is_playing: session.GetPlaybackInfo().and_then(|info| info.PlaybackStatus()).is_ok_and(|status| status == Playback::Playing),
        })
    }

    pub fn previous(&self) -> Result<bool> {
        self.0.GetCurrentSession()?.TrySkipPreviousAsync()?.get()
    }

    pub fn play_or_pause(&self) -> Result<bool> {
        self.0.GetCurrentSession()?.TryTogglePlayPauseAsync()?.get()
    }

    pub fn next(&self) -> Result<bool> {
        self.0.GetCurrentSession()?.TrySkipNextAsync()?.get()
    }
}
