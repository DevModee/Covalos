//! Discord Rich Presence over the local IPC transport documented by Discord
//! (`discord-ipc-N` named pipe, framed JSON: little-endian opcode, length, payload).
//!
//! Off by default and privacy-first: nothing leaves the machine except to the local
//! Discord desktop client, and only coarse activity is shared unless the user opts in.
//! Uses Covalos's official Discord Application ID so Rich Presence works out of the box
//! without requiring users to register or configure their own app.

use std::sync::{
    Arc, Mutex,
    mpsc::{self, RecvTimeoutError, Sender},
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::{self, Frame, Margin, RichText, Stroke};

use super::theme::*;

/// Official public Discord Application ID for Covalos Rich Presence.
const COVALOS_APPLICATION_ID: &str = "1573944656377417818";

const ANIMATION_TICK: Duration = Duration::from_secs(5);
const IDLE_TICK: Duration = Duration::from_secs(15);
const RECONNECT_TICK: Duration = Duration::from_secs(10);
const BACKOFF_DURATION: Duration = Duration::from_secs(60);

const LUMA_EDIT_FACES: [&str; 6] = ["(•_•)", "(•_•)", "(-_-)", "(•_•)", "(•‿•)", "(•_•)"];
const LUMA_AGENT_FACES: [&str; 6] = [
    "o(•_•)o",
    "o(•_•)o",
    "o(-_-)o",
    "o(•_•)o",
    "o(•‿•)o",
    "o(•_•)o",
];
const DITHER_BARS: [&str; 6] = ["░▒▓█", "▒▓█▓", "▓█▓▒", "█▓▒░", "▒░▒▓", "░▒▓█"];
const DITHER_WAVES: [&str; 6] = [
    "░▒▓█▓▒░",
    "▒▓█▓▒░▒",
    "▓█▓▒░▒▓",
    "█▓▒░▒▓█",
    "▓▒░▒▓█▓",
    "▒░▒▓█▓▒",
];
const BRAILLE_SPINNERS: [&str; 6] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴"];
const BRAILLE_WAVES: [&str; 6] = ["⣀⣤⣶⣿⣶⣤", "⣤⣶⣿⣶⣤⣀", "⣶⣿⣶⣤⣀⣤", "⣿⣶⣤⣀⣤⣶", "⣶⣤⣀⣤⣶⣿", "⣤⣀⣤⣶⣿⣶"];
const BRAILLE_EQUALIZERS: [&str; 6] = [
    "⣀⣤⣶⣿⣶⣤⣀",
    "⣤⣶⣿⣶⣤⣀⣤",
    "⣶⣿⣶⣤⣀⣤⣶",
    "⣿⣶⣤⣀⣤⣶⣿",
    "⣶⣤⣀⣤⣶⣿⣶",
    "⣤⣀⣤⣶⣿⣶⣤",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum RpcStyle {
    #[default]
    LumaAscii,
    DitherWave,
    Minimal,
}

impl RpcStyle {
    pub(super) const ALL: [Self; 3] = [Self::LumaAscii, Self::DitherWave, Self::Minimal];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::LumaAscii => "ASCII Luma",
            Self::DitherWave => "Dither Signal",
            Self::Minimal => "Minimal",
        }
    }

    pub(super) fn animated(self) -> bool {
        !matches!(self, Self::Minimal)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct DiscordPreferences {
    pub(super) enabled: bool,
    pub(super) show_language: bool,
    /// Project names can be private; off by default.
    pub(super) show_project: bool,
    pub(super) show_activity: bool,
    pub(super) show_elapsed: bool,
    pub(super) style: RpcStyle,
    pub(super) animate: bool,
}

impl Default for DiscordPreferences {
    fn default() -> Self {
        Self {
            enabled: false,
            show_language: true,
            show_project: false,
            show_activity: true,
            show_elapsed: true,
            style: RpcStyle::LumaAscii,
            animate: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scene {
    Approval,
    Agents { count: usize },
    WorkHub,
    Reviewing,
    Terminal,
    Editing,
    Workspace,
    Resting,
    Idle,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Snapshot {
    pub(super) scene: Scene,
    pub(super) language: Option<String>,
    pub(super) language_asset: Option<String>,
    pub(super) project: Option<String>,
    pub(super) theme: &'static str,
    pub(super) open_files: usize,
    pub(super) lateral_slots: (usize, usize),
    pub(super) started: Option<u64>,
    pub(super) show_activity: bool,
    pub(super) show_language: bool,
    pub(super) style: RpcStyle,
    pub(super) animate: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Activity {
    pub(super) details: String,
    pub(super) state: Option<String>,
    pub(super) started: Option<u64>,
    pub(super) large_text: String,
    pub(super) small_image: Option<String>,
    pub(super) small_text: Option<String>,
}

fn context_summary(snapshot: &Snapshot) -> String {
    let mut parts = Vec::new();
    if let Some(project) = &snapshot.project {
        parts.push(project.clone());
    }
    if snapshot.lateral_slots.0 > 0 {
        parts.push(format!(
            "{}/{} slots",
            snapshot.lateral_slots.0, snapshot.lateral_slots.1
        ));
    } else if snapshot.project.is_none() && snapshot.open_files > 0 && snapshot.show_activity {
        let noun = if snapshot.open_files == 1 {
            "file"
        } else {
            "files"
        };
        parts.push(format!("{} {noun}", snapshot.open_files));
    }
    if parts.is_empty() {
        parts.push(snapshot.theme.to_owned());
    }
    parts.join(" · ")
}

fn concise_activity(snapshot: &Snapshot) -> String {
    if !snapshot.show_activity {
        return "Native IDE".to_owned();
    }
    match snapshot.scene {
        Scene::Approval => "Waiting for OK".to_owned(),
        Scene::Agents { count } if count > 0 => format!("Agents [{count}]"),
        Scene::Agents { .. } => "Agent Hub".to_owned(),
        Scene::WorkHub => "Work Hub".to_owned(),
        Scene::Reviewing => "Git Diff".to_owned(),
        Scene::Terminal => "Terminal".to_owned(),
        Scene::Editing => match snapshot
            .language
            .as_deref()
            .filter(|_| snapshot.show_language)
        {
            Some(lang) => lang.to_owned(),
            None => "Coding".to_owned(),
        },
        Scene::Resting => "Resting".to_owned(),
        Scene::Workspace | Scene::Idle => "Native IDE".to_owned(),
    }
}

pub(super) fn render_activity(snapshot: &Snapshot, frame: usize) -> Activity {
    let step = if snapshot.animate && snapshot.style.animated() {
        frame
    } else {
        0
    };
    let (small_image, small_text) = if snapshot.show_language {
        match (&snapshot.language_asset, &snapshot.language) {
            (Some(asset), Some(lang)) => (Some(asset.clone()), Some(lang.clone())),
            _ => (None, None),
        }
    } else {
        (None, None)
    };
    let context = context_summary(snapshot);

    match snapshot.style {
        RpcStyle::LumaAscii => {
            let face = if !snapshot.show_activity {
                LUMA_EDIT_FACES[step % LUMA_EDIT_FACES.len()]
            } else {
                match snapshot.scene {
                    Scene::Approval => ["(o_o)", "(O_O)"][step % 2],
                    Scene::Agents { .. } => LUMA_AGENT_FACES[step % LUMA_AGENT_FACES.len()],
                    Scene::WorkHub | Scene::Workspace | Scene::Idle => {
                        ["(•_•)", "(•‿•)", "(-_-)"][step % 3]
                    }
                    Scene::Reviewing | Scene::Terminal => ["(•_•)", "(•_•)", "(-_-)"][step % 3],
                    Scene::Editing => LUMA_EDIT_FACES[step % LUMA_EDIT_FACES.len()],
                    Scene::Resting => "(-_-)",
                }
            };

            let details = if !snapshot.show_activity {
                let bar = DITHER_BARS[step % DITHER_BARS.len()];
                format!("{face}  {bar}  Native IDE")
            } else {
                match snapshot.scene {
                    Scene::Approval => {
                        let glyph = ["!", "·"][step % 2];
                        format!("{face}  {glyph}  Waiting for OK")
                    }
                    Scene::Agents { count } => {
                        let spin = BRAILLE_SPINNERS[step % BRAILLE_SPINNERS.len()];
                        let label = if count > 0 {
                            format!("Agents [{count}]")
                        } else {
                            "Agent Hub".to_owned()
                        };
                        format!("{face}  {spin}  {label}")
                    }
                    Scene::WorkHub => {
                        let glyph = ["◈", "◇", "◈"][step % 3];
                        format!("{face}  {glyph}  Work Hub")
                    }
                    Scene::Reviewing => {
                        let glyph = ["[+ -]", "[- +]", "[+ ~]"][step % 3];
                        format!("{face}  {glyph}  Git Diff")
                    }
                    Scene::Terminal => {
                        let glyph = [">_", ">_█", ">_"][step % 3];
                        format!("{face}  {glyph}  Terminal")
                    }
                    Scene::Editing => {
                        let bar = DITHER_BARS[step % DITHER_BARS.len()];
                        let label = concise_activity(snapshot);
                        format!("{face}  {bar}  {label}")
                    }
                    Scene::Resting => {
                        let zzz = ["z", "zZ", "zZz"][step % 3];
                        format!("{face}  {zzz}  Resting")
                    }
                    Scene::Workspace | Scene::Idle => {
                        let bar = ["░▒▓", "▒▓░", "▓░▒"][step % 3];
                        format!("{face}  {bar}  Native IDE")
                    }
                }
            };

            let wave = if snapshot.show_activity && snapshot.scene == Scene::Resting {
                "· · ·"
            } else {
                BRAILLE_WAVES[step % BRAILLE_WAVES.len()]
            };

            Activity {
                details,
                state: Some(format!("{wave}  {context}")),
                started: snapshot.started,
                large_text: format!(
                    "Luma {face} · Covalos {} · {}",
                    crate::brand::RELEASE,
                    snapshot.theme
                ),
                small_image,
                small_text,
            }
        }
        RpcStyle::DitherWave => {
            let bar = DITHER_WAVES[step % DITHER_WAVES.len()];
            let eq = BRAILLE_EQUALIZERS[step % BRAILLE_EQUALIZERS.len()];
            let activity_label = concise_activity(snapshot);
            Activity {
                details: format!("{bar}  {activity_label}"),
                state: Some(format!("{eq}  {context}")),
                started: snapshot.started,
                large_text: format!("Covalos {} · {}", crate::brand::RELEASE, snapshot.theme),
                small_image,
                small_text,
            }
        }
        RpcStyle::Minimal => {
            let details = if !snapshot.show_activity {
                "Native IDE".to_owned()
            } else {
                match snapshot.scene {
                    Scene::Approval => "Waiting for approval".to_owned(),
                    Scene::Agents { count: 1 } => "Coordinating 1 agent".to_owned(),
                    Scene::Agents { count } if count > 1 => {
                        format!("Coordinating {count} agents")
                    }
                    Scene::Agents { .. } => "Agent Hub".to_owned(),
                    Scene::WorkHub => "Morning Work Hub".to_owned(),
                    Scene::Reviewing => "Reviewing diff".to_owned(),
                    Scene::Terminal => "Running terminal".to_owned(),
                    Scene::Editing => {
                        match snapshot
                            .language
                            .as_deref()
                            .filter(|_| snapshot.show_language)
                        {
                            Some(lang) => format!("Writing {lang}"),
                            None => "Writing code".to_owned(),
                        }
                    }
                    Scene::Resting => "Resting".to_owned(),
                    Scene::Workspace | Scene::Idle => "Native IDE".to_owned(),
                }
            };
            let state = match &snapshot.project {
                Some(project) => format!("{project} · {}", crate::brand::RELEASE),
                None => format!("{} · {}", snapshot.theme, crate::brand::RELEASE),
            };
            Activity {
                details,
                state: Some(state),
                started: snapshot.started,
                large_text: format!("Covalos {} · {}", crate::brand::RELEASE, snapshot.theme),
                small_image,
                small_text,
            }
        }
    }
}

enum Message {
    Set(Snapshot),
}

pub(super) struct Presence {
    sender: Option<Sender<Message>>,
    client: String,
    last: Option<Snapshot>,
    status: Arc<Mutex<&'static str>>,
}

impl Default for Presence {
    fn default() -> Self {
        Self {
            sender: None,
            client: String::new(),
            last: None,
            status: Arc::new(Mutex::new("Off")),
        }
    }
}

impl Presence {
    /// Called every frame; only dispatches to the background thread when the snapshot changes.
    pub(super) fn update(&mut self, prefs: &DiscordPreferences, snapshot: Snapshot) {
        if !prefs.enabled {
            if self.sender.take().is_some() {
                self.last = None;
            }
            *self.status.lock().unwrap_or_else(|e| e.into_inner()) = "Off";
            return;
        }
        let id = COVALOS_APPLICATION_ID;
        if self.sender.is_none() || self.client != id {
            // Dropping the old sender clears the old presence and stops its thread.
            self.sender = Some(spawn(id.to_owned(), self.status.clone()));
            self.client = id.to_owned();
            self.last = None;
        }
        if self.last.as_ref() != Some(&snapshot)
            && let Some(sender) = &self.sender
            && sender.send(Message::Set(snapshot.clone())).is_ok()
        {
            self.last = Some(snapshot);
        }
    }

    pub(super) fn status(&self) -> &'static str {
        *self.status.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn spawn(client: String, status: Arc<Mutex<&'static str>>) -> Sender<Message> {
    let (sender, receiver) = mpsc::channel::<Message>();
    std::thread::spawn(move || {
        let set = |s: &'static str| *status.lock().unwrap_or_else(|e| e.into_inner()) = s;
        let mut desired: Option<Snapshot> = None;
        let mut last_sent: Option<Activity> = None;
        let mut pipe: Option<ipc::Pipe> = None;
        let mut dirty = false;
        let mut frame: usize = 0;
        let mut backoff_until: Option<Instant> = None;

        loop {
            let now = Instant::now();
            if backoff_until.is_some_and(|until| now >= until) {
                backoff_until = None;
            }
            let animated = pipe.is_some()
                && desired
                    .as_ref()
                    .is_some_and(|s| s.animate && s.style.animated());
            let timeout = if animated {
                if backoff_until.is_some()
                    || desired
                        .as_ref()
                        .is_some_and(|s| matches!(s.scene, Scene::Resting))
                {
                    IDLE_TICK
                } else {
                    ANIMATION_TICK
                }
            } else {
                RECONNECT_TICK
            };

            match receiver.recv_timeout(timeout) {
                Ok(Message::Set(snapshot)) => {
                    if desired.as_ref() != Some(&snapshot) {
                        desired = Some(snapshot);
                        dirty = true;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    if animated && backoff_until.is_none() {
                        frame = frame.wrapping_add(1);
                        dirty = true;
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    if let Some(p) = pipe.as_mut() {
                        let _ = p.set_activity(None);
                    }
                    set("Off");
                    return;
                }
            }

            if pipe.is_none() {
                match ipc::Pipe::connect(&client) {
                    Ok(p) => {
                        pipe = Some(p);
                        last_sent = None;
                        dirty = true;
                    }
                    Err(_) => {
                        set("Discord is not running");
                        continue;
                    }
                }
            }

            if dirty
                && backoff_until.is_none()
                && let Some(p) = pipe.as_mut()
                && let Some(snapshot) = desired.as_ref()
            {
                let activity = render_activity(snapshot, frame);
                if last_sent.as_ref() == Some(&activity) {
                    dirty = false;
                    continue;
                }
                match p.set_activity(Some(&activity)) {
                    Ok(()) => {
                        dirty = false;
                        last_sent = Some(activity);
                        set("Connected");
                    }
                    Err(ipc::SetError::Rpc) => {
                        dirty = false;
                        backoff_until = Some(Instant::now() + BACKOFF_DURATION);
                        set("Connected");
                    }
                    Err(ipc::SetError::Io) => {
                        pipe = None;
                        last_sent = None;
                        set("Discord is not running");
                    }
                }
            }
        }
    });
    sender
}

/// Frame encoding for the Windows named-pipe transport, the only one so far.
#[cfg(any(windows, test))]
fn frame(op: u32, payload: &serde_json::Value) -> Vec<u8> {
    let body = payload.to_string().into_bytes();
    let mut out = Vec::with_capacity(body.len() + 8);
    out.extend_from_slice(&op.to_le_bytes());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

#[cfg(any(windows, test))]
pub(super) const BETA_URL: &str = "https://www.matiasgs.com/work/covalos";

#[cfg(any(windows, test))]
fn activity_payload(activity: Option<&Activity>, nonce: u64) -> serde_json::Value {
    activity_payload_with_buttons(activity, nonce, true)
}

#[cfg(any(windows, test))]
fn activity_payload_with_buttons(
    activity: Option<&Activity>,
    nonce: u64,
    include_buttons: bool,
) -> serde_json::Value {
    let activity = activity.map(|a| {
        let mut assets = serde_json::json!({
            "large_image": "covalos",
            "large_text": a.large_text,
        });
        if let (Some(small_image), Some(small_text)) = (&a.small_image, &a.small_text) {
            assets["small_image"] = serde_json::json!(small_image);
            assets["small_text"] = serde_json::json!(small_text);
        }
        let mut value = serde_json::json!({
            "details": a.details,
            "assets": assets,
        });
        if include_buttons {
            value["buttons"] = serde_json::json!([
                { "label": "View Covalos Beta", "url": BETA_URL }
            ]);
        }
        if let Some(state) = &a.state {
            value["state"] = serde_json::json!(state);
        }
        if let Some(start) = a.started {
            value["timestamps"] = serde_json::json!({ "start": start });
        }
        value
    });
    serde_json::json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": std::process::id(), "activity": activity },
        "nonce": nonce.to_string(),
    })
}

#[cfg(windows)]
mod ipc {
    use std::io::{Read, Write};

    pub(super) enum SetError {
        Rpc,
        Io,
    }

    impl From<std::io::Error> for SetError {
        fn from(_error: std::io::Error) -> Self {
            Self::Io
        }
    }

    pub(super) struct Pipe {
        file: std::fs::File,
        nonce: u64,
    }

    impl Pipe {
        pub(super) fn connect(client: &str) -> std::io::Result<Self> {
            let mut last = std::io::Error::other("no Discord pipe");
            for n in 0..10 {
                let path = format!(r"\\.\pipe\discord-ipc-{n}");
                match std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(&path)
                {
                    Ok(file) => {
                        let mut pipe = Self { file, nonce: 0 };
                        pipe.write(0, &serde_json::json!({ "v": 1, "client_id": client }))?;
                        pipe.read()?;
                        return Ok(pipe);
                    }
                    Err(error) => last = error,
                }
            }
            Err(last)
        }

        fn write(&mut self, op: u32, payload: &serde_json::Value) -> std::io::Result<()> {
            self.file.write_all(&super::frame(op, payload))
        }

        fn read(&mut self) -> std::io::Result<serde_json::Value> {
            let mut header = [0_u8; 8];
            self.file.read_exact(&mut header)?;
            let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
            if len > 1 << 20 {
                return Err(std::io::Error::other("oversized Discord frame"));
            }
            let mut body = vec![0; len];
            self.file.read_exact(&mut body)?;
            serde_json::from_slice(&body).map_err(std::io::Error::other)
        }

        pub(super) fn set_activity(
            &mut self,
            activity: Option<&super::Activity>,
        ) -> Result<(), SetError> {
            self.nonce += 1;
            self.write(1, &super::activity_payload(activity, self.nonce))?;
            let reply = self.read()?;
            if reply.get("evt").and_then(|e| e.as_str()) == Some("ERROR") {
                // Retry once without buttons in case the local Discord client rejects custom buttons.
                self.nonce += 1;
                self.write(
                    1,
                    &super::activity_payload_with_buttons(activity, self.nonce, false),
                )?;
                let retry = self.read()?;
                if retry.get("evt").and_then(|e| e.as_str()) == Some("ERROR") {
                    return Err(SetError::Rpc);
                }
            }
            Ok(())
        }
    }
}

#[cfg(not(windows))]
mod ipc {
    pub(super) enum SetError {
        #[allow(dead_code)]
        Rpc,
        #[allow(dead_code)]
        Io,
    }

    pub(super) struct Pipe;
    impl Pipe {
        pub(super) fn connect(_client: &str) -> std::io::Result<Self> {
            Err(std::io::Error::other(
                "Rich Presence is implemented for Windows only",
            ))
        }
        pub(super) fn set_activity(
            &mut self,
            _activity: Option<&super::Activity>,
        ) -> Result<(), SetError> {
            Ok(())
        }
    }
}

fn format_elapsed(started: u64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(started, |d| d.as_secs());
    let secs = now.saturating_sub(started);
    let mins = secs / 60;
    let rem = secs % 60;
    format!("{mins:02}:{rem:02} elapsed")
}

impl super::Editor {
    pub(super) fn discord_settings(&mut self, ui: &mut egui::Ui) {
        let focused = ui.input(|i| i.focused);
        let mood = self.agent_mood(focused);
        let snapshot = self.discord_snapshot(mood);
        let status = self.discord.status();
        let reduce_motion = self.preferences.reduce_motion;
        let animate_preview = snapshot.animate && snapshot.style.animated() && !reduce_motion;
        let preview_frame = if animate_preview {
            ui.ctx().request_repaint_after(Duration::from_millis(600));
            (ui.input(|i| i.time) / 1.2) as usize
        } else {
            0
        };
        let preview = render_activity(&snapshot, preview_frame);

        let palette = colors();
        let status_color = if status == "Connected" {
            palette.success
        } else {
            palette.muted
        };
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr("Live preview"))
                    .size(SMALL)
                    .color(palette.muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(tr(status)).size(SMALL).color(status_color));
            });
        });
        ui.add_space(4.0);
        Frame::new()
            .fill(palette.inset)
            .stroke(Stroke::new(1.0_f32, palette.border))
            .corner_radius(10)
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    let (badge_rect, _) =
                        ui.allocate_exact_size(egui::vec2(40.0, 40.0), egui::Sense::hover());
                    ui.painter().rect_filled(badge_rect, 8, palette.elevated);
                    ui.painter().rect_stroke(
                        badge_rect,
                        8,
                        Stroke::new(1.0_f32, palette.border),
                        egui::StrokeKind::Inside,
                    );
                    draw_icon(
                        ui.painter(),
                        badge_rect.center(),
                        Icon::Brand,
                        palette.accent,
                    );
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Covalos").strong().color(palette.text));
                            if let Some(lang) = &preview.small_text {
                                ui.label(
                                    RichText::new(lang)
                                        .size(SMALL - 1.0)
                                        .monospace()
                                        .color(palette.accent),
                                );
                            }
                        });
                        ui.label(
                            RichText::new(&preview.details)
                                .monospace()
                                .size(SMALL)
                                .color(palette.text),
                        );
                        if let Some(state) = &preview.state {
                            ui.label(
                                RichText::new(state)
                                    .monospace()
                                    .size(SMALL - 0.5)
                                    .color(palette.secondary),
                            );
                        }
                        if let Some(started) = preview.started {
                            ui.label(
                                RichText::new(format_elapsed(started))
                                    .monospace()
                                    .size(SMALL - 1.5)
                                    .color(palette.muted),
                            );
                        }
                    });
                });
            });
        ui.add_space(10.0);

        let d = &mut self.preferences.discord;
        checkbox(ui, &mut d.enabled, tr("Show Covalos activity in Discord"));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(tr("Presence style"));
            egui::ComboBox::from_id_salt("discord-rpc-style")
                .selected_text(tr(d.style.label()))
                .show_ui(ui, |ui| {
                    for style in RpcStyle::ALL {
                        ui.selectable_value(&mut d.style, style, tr(style.label()));
                    }
                });
        });
        ui.add_enabled_ui(d.style.animated(), |ui| {
            checkbox(ui, &mut d.animate, tr("Animate presence"));
        });
        checkbox(ui, &mut d.show_activity, tr("Show current activity"));
        checkbox(ui, &mut d.show_language, tr("Show language"));
        checkbox(ui, &mut d.show_project, tr("Show project name"));
        checkbox(ui, &mut d.show_elapsed, tr("Show session time"));
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(muted(tr(
                "Paths, file names, prompts and accounts are never sent. Only the local Discord app receives the status.",
            )))
            .wrap(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snapshot() -> Snapshot {
        Snapshot {
            scene: Scene::Editing,
            language: Some("Rust".into()),
            language_asset: Some("rust".into()),
            project: None,
            theme: "Obsidian",
            open_files: 3,
            lateral_slots: (0, 6),
            started: Some(1_700_000_000),
            show_activity: true,
            show_language: true,
            style: RpcStyle::LumaAscii,
            animate: true,
        }
    }

    #[test]
    fn styles_animate_and_respect_privacy_and_zero_em_dash() {
        let snap = sample_snapshot();
        let a0 = render_activity(&snap, 0);
        let a1 = render_activity(&snap, 1);
        let a2 = render_activity(&snap, 2);
        assert_ne!(a0, a1);
        assert_ne!(a1, a2);
        assert!(a0.details.contains("Rust"));
        assert!(a0.large_text.contains(crate::brand::RELEASE));
        assert_eq!(a0.small_image.as_deref(), Some("rust"));
        assert!(!a0.details.contains('\u{2014}'));
        assert!(!a0.state.as_deref().unwrap_or("").contains('\u{2014}'));

        let mut dither = snap.clone();
        dither.style = RpcStyle::DitherWave;
        let d0 = render_activity(&dither, 0);
        let d1 = render_activity(&dither, 1);
        assert_ne!(d0, d1);
        assert!(d0.details.contains("Rust"));

        let mut minimal = snap.clone();
        minimal.style = RpcStyle::Minimal;
        assert_eq!(render_activity(&minimal, 0), render_activity(&minimal, 3));
        assert_eq!(render_activity(&minimal, 0).details, "Writing Rust");

        let mut private = snap.clone();
        private.show_activity = false;
        private.show_language = false;
        private.project = None;
        let p = render_activity(&private, 1);
        assert!(!p.details.contains("Rust"));
        assert!(p.details.contains("Native IDE"));
        assert!(p.small_image.is_none());
        assert!(p.small_text.is_none());
        assert!(!p.state.as_deref().unwrap_or("").contains("3 files"));
    }

    #[test]
    fn frames_and_payloads_follow_the_ipc_format_and_stay_private() {
        let activity = render_activity(&sample_snapshot(), 0);
        let payload = activity_payload(Some(&activity), 7);
        let bytes = frame(1, &payload);
        assert_eq!(u32::from_le_bytes(bytes[0..4].try_into().unwrap()), 1);
        assert_eq!(
            u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize,
            bytes.len() - 8
        );
        assert_eq!(
            payload["args"]["activity"]["assets"]["large_image"],
            "covalos"
        );
        assert_eq!(payload["args"]["activity"]["assets"]["small_image"], "rust");

        let no_lang = Activity {
            small_image: None,
            small_text: None,
            ..activity
        };
        let no_lang_payload = activity_payload(Some(&no_lang), 8);
        assert_eq!(
            no_lang_payload["args"]["activity"]["assets"]["large_image"],
            "covalos"
        );
        assert!(no_lang_payload["args"]["activity"]["assets"]["small_image"].is_null());

        let text = payload.to_string();
        assert!(text.contains("SET_ACTIVITY") && text.contains("Rust"));
        assert!(activity_payload(None, 9)["args"]["activity"].is_null());
        assert!(
            !COVALOS_APPLICATION_ID.is_empty()
                && COVALOS_APPLICATION_ID.chars().all(|c| c.is_ascii_digit())
        );

        let mut presence = Presence::default();
        presence.update(&DiscordPreferences::default(), sample_snapshot());
        assert_eq!(presence.status(), "Off");
        assert!(presence.sender.is_none());
    }

    #[test]
    fn legacy_preferences_deserialize_with_defaults() {
        let legacy: DiscordPreferences = serde_json::from_str(
            r#"{"enabled":true,"show_language":false,"show_project":true,"show_activity":true,"show_elapsed":false}"#,
        )
        .expect("legacy preferences deserialize");
        assert!(legacy.enabled);
        assert!(!legacy.show_language);
        assert!(legacy.show_project);
        assert_eq!(legacy.style, RpcStyle::LumaAscii);
        assert!(legacy.animate);
    }
}
