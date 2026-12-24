//! `covalos://extension/<id>` links from the website. A link only shows an item:
//! installing it always takes a click inside the window.
use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, Manager};
use tauri_plugin_deep_link::DeepLinkExt;

use crate::{App, Envelope, Event};

#[derive(Default)]
pub struct Pending(Mutex<Option<String>>);

/// The extension a link names, or nothing if it asks for anything else.
pub fn extension(url: &str) -> Option<&str> {
    let id = url.strip_prefix("covalos://extension/")?;
    let id = id.strip_suffix('/').unwrap_or(id);
    let part = |p: &str| {
        !p.is_empty() && p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    (id.len() <= 64 && id.contains('.') && id.split('.').all(part)).then_some(id)
}

pub fn listen(app: &AppHandle) {
    // Installers for Linux and Windows do not declare the scheme, so the app does.
    #[cfg(all(not(feature = "qa"), any(windows, target_os = "linux")))]
    let _ = app.deep_link().register_all();
    if let Ok(Some(urls)) = app.deep_link().get_current() {
        urls.iter().for_each(|url| receive(app, url.as_str()));
    }
    let handle = app.clone();
    app.deep_link().on_open_url(move |event| {
        event.urls().iter().for_each(|url| receive(&handle, url.as_str()));
    });
}

fn receive(app: &AppHandle, url: &str) {
    let Some(id) = extension(url) else { return };
    let pending = app.state::<Pending>();
    *pending.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(id.to_owned());
    deliver(&app.state::<App>(), &pending);
}

/// Hands the waiting link to the window, or keeps it until there is one.
pub fn deliver(app: &App, pending: &Pending) {
    let sink = app.sink.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(channel) = sink.as_ref() else { return };
    let mut waiting = pending.0.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(extension) = waiting.take() else { return };
    let epoch = 0;
    let _ = channel.send(Envelope { epoch, event: Event::Install { extension } });
}

#[cfg(test)]
mod tests {
    use super::extension;

    #[test]
    fn only_extension_links_with_a_plain_id_are_accepted() {
        assert_eq!(extension("covalos://extension/covalos.noche"), Some("covalos.noche"));
        assert_eq!(extension("covalos://extension/equipo.ciruela/"), Some("equipo.ciruela"));
        for bad in [
            "covalos://extension/",
            "covalos://extension/noche",
            "covalos://extension/covalos..noche",
            "covalos://extension/covalos.noche/install",
            "covalos://extension/covalos.noche?run=1",
            "covalos://run/covalos.noche",
            "https://extension/covalos.noche",
        ] {
            assert_eq!(extension(bad), None, "{bad}");
        }
    }
}
