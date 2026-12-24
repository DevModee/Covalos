//! Local transport only. Never send system-wide media keys or fall back to the current session.
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Status,
    Toggle,
    Previous,
    Next,
}

#[derive(Serialize)]
pub struct Track {
    title: String,
    artist: String,
    playing: bool,
    position: i64,
    duration: i64,
    previous: bool,
    next: bool,
    toggle: bool,
    cover: Option<String>,
}

#[cfg(any(windows, test))]
fn spotify(id: &str) -> bool {
    let app = id.rsplit(['\\', '/']).next().unwrap_or_default();
    ["Spotify.exe", "Spotify", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"]
        .iter()
        .any(|name| app.eq_ignore_ascii_case(name))
}

#[cfg(windows)]
mod native {
    use super::*;
    use base64::Engine;
    use windows::{
        Media::Control::{
            GlobalSystemMediaTransportControlsSessionManager as Manager,
            GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
        },
        Storage::Streams::DataReader,
        core::Result,
    };

    fn thumbnail(props: &Properties) -> Result<Option<String>> {
        let stream = props.Thumbnail()?.OpenReadAsync()?.join()?;
        let size = stream.Size()?;
        if !(1..=524288).contains(&size) {
            return Ok(None);
        }
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
        if reader.LoadAsync(size as u32)?.join()? != size as u32 {
            return Ok(None);
        }
        let mut bytes = vec![0; size as usize];
        reader.ReadBytes(&mut bytes)?;
        let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            "png"
        } else if bytes.starts_with(&[255, 216, 255]) {
            "jpeg"
        } else {
            return Ok(None);
        };
        let image = base64::engine::general_purpose::STANDARD.encode(bytes);
        Ok(Some(format!("data:image/{mime};base64,{image}")))
    }

    pub(super) fn run(action: Action, known: &str) -> Result<Option<Track>> {
        let sessions = Manager::RequestAsync()?.join()?.GetSessions()?;
        for session in sessions {
            if !session.SourceAppUserModelId().is_ok_and(|id| spotify(&id.to_string_lossy())) {
                continue;
            }
            let playback = session.GetPlaybackInfo()?;
            let playing = playback.PlaybackStatus()? == Status::Playing;
            let controls = playback.Controls()?;
            let previous = controls.IsPreviousEnabled()?;
            let next = controls.IsNextEnabled()?;
            let toggle = controls.IsPlayPauseToggleEnabled()?;
            let direct = if playing { controls.IsPauseEnabled()? } else { controls.IsPlayEnabled()? };
            let ok = match action {
                Action::Status => true,
                Action::Previous if previous => session.TrySkipPreviousAsync()?.join()?,
                Action::Next if next => session.TrySkipNextAsync()?.join()?,
                Action::Toggle if toggle => session.TryTogglePlayPauseAsync()?.join()?,
                Action::Toggle if direct && playing => session.TryPauseAsync()?.join()?,
                Action::Toggle if direct => session.TryPlayAsync()?.join()?,
                _ => false,
            };
            if !ok {
                return Err(windows::core::Error::empty());
            }
            let props = session.TryGetMediaPropertiesAsync()?.join()?;
            let title = props.Title()?.to_string_lossy();
            let artist = props.Artist()?.to_string_lossy();
            let cover =
                if known == format!("{title}\n{artist}") { None } else { thumbnail(&props).ok().flatten() };
            let (position, duration) = session
                .GetTimelineProperties()
                .and_then(|t| {
                    let start = t.StartTime()?.Duration;
                    Ok(((t.Position()?.Duration - start) / 10000, (t.EndTime()?.Duration - start) / 10000))
                })
                .unwrap_or_default();
            return Ok(Some(Track {
                title,
                artist,
                cover,
                playing: session.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing,
                position,
                duration,
                previous,
                next,
                toggle: toggle || direct,
            }));
        }
        Ok(None)
    }
}

#[tauri::command]
pub async fn spotify_transport(action: Action, known: String) -> Result<Option<Track>, String> {
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(move || native::run(action, &known))
            .await
            .map_err(|_| "No se pudo consultar Windows.")?
            .map_err(|_| "Spotify no respondió a los controles de Windows.".into())
    }
    #[cfg(not(windows))]
    {
        let _ = (action, known);
        Err("Solo disponible en Windows.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_only_spotify_desktop() {
        for id in ["Spotify.exe", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", r"C:\Apps\SPOTIFY.EXE"] {
            assert!(spotify(id));
        }
        for id in ["SpotifyHelper.exe", "Browser!Spotify", "chrome.exe", "spotify.exe.bak", ""] {
            assert!(!spotify(id));
        }
        assert!(serde_json::from_str::<Action>("\"volume\"").is_err());
    }
}
