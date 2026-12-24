#[cfg(all(test, windows))]
mod evidence;
#[cfg(all(test, windows))]
mod visual_tests;

mod agent_chat;
mod agent_hub;
mod assets;
mod banners;
mod brands;
mod caret;
mod clean;
mod cloud_sync;
mod cloud_ui;
mod companion;
mod connectors;
mod discord;
mod dither;
mod dot_loader;
mod editing;
mod file_drop;
mod files;
mod ghost;
mod git_gutter;
mod hub;
mod i18n;
mod icons;
mod identity;
mod ligatures;
mod live;
mod lsp;
mod luma_ui;
mod mascot;
mod motion;
mod navigation;
mod panels;
mod preferences;
mod preview;
mod pty;
mod sessions;
mod shell;
mod skills;
mod syntax;
mod terminal;
mod theme;
mod tools;
mod tray;
mod ui_icons;
mod update_ui;
mod vde;
mod windows;
mod work_hub;

use i18n::tr;
use preferences::Preferences;
pub(crate) use theme::TITLE;

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
};

use eframe::egui;

use crate::{
    assistant,
    workspace::{self, Document, Entry, SearchHit},
};

#[derive(Clone, Copy, Default, PartialEq)]
enum Sidebar {
    #[default]
    Files,
    Search,
    Git,
    Chats,
}

enum Pending {
    OpenWorkspace(PathBuf),
    CloseWorkspace,
    CloseTab(usize),
    Exit,
}

enum DirectoryLoad {
    Pending(Receiver<Result<Vec<Entry>, String>>),
    Ready(Result<Vec<Entry>, String>),
}

struct SearchJob {
    hits: Receiver<SearchHit>,
    cancelled: Arc<AtomicBool>,
}

impl Drop for SearchJob {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

pub struct Editor {
    root: Option<PathBuf>,
    directories: HashMap<PathBuf, DirectoryLoad>,
    directory_mtimes: HashMap<PathBuf, Option<std::time::SystemTime>>,
    documents: Vec<Document>,
    active: Option<usize>,
    focus_editor: bool,
    cursor: usize,
    selection: Option<(usize, usize)>,
    sidebar: Sidebar,
    workspace_query: String,
    search_focus: bool,
    search_hits: Vec<SearchHit>,
    search_job: Option<SearchJob>,
    find_open: bool,
    find_focus: bool,
    find_query: String,
    find_match: Option<(usize, usize)>,
    find_empty: bool,
    preferences: Preferences,
    saved_preferences: Preferences,
    preferences_path: Option<PathBuf>,
    settings_open: bool,
    about_open: bool,
    hub_open: bool,
    connectors: connectors::Panel,
    companion: companion::Companion,
    identity: identity::Identity,
    tools: tools::Tools,
    terminals: terminal::Terminals,
    lsp: lsp::Lsp,
    /// Inline ghost-text completion in the code editor.
    ghost: ghost::Ghost,
    /// Added, modified and deleted line markers against `HEAD`.
    git_gutter: git_gutter::GitGutter,
    preview: preview::Preview,
    palette: Option<shell::Palette>,
    chat: hub::Chat,
    chat_saved_revision: u64,
    chat_observed_revision: u64,
    chat_save_due: Option<std::time::Instant>,
    conversation_writable: bool,
    conversation_exit_warning: bool,
    hub: hub::Hub,
    skills: skills::Skills,
    include_active_file: bool,
    include_project_note: bool,
    notice: Option<(bool, String)>,
    pending: Option<Pending>,
    force_close: bool,
    entry_draft: Option<files::EntryDraft>,
    file_drop: file_drop::FileDrop,
    live: live::Live,
    pending_delete: Option<PathBuf>,
    syntax: egui_extras::syntax_highlighting::CodeTheme,
    clean: clean::Clean,
    nav: navigation::Navigation,
    /// Side panel opened from the activity bar while no project is open.
    sidebar_requested: bool,
    /// User toggle for collapsing or expanding the sidebar (Ctrl+B).
    sidebar_open: bool,
    /// Live filename filter for the Explorer tree.
    explorer_filter: String,
    /// Release checks, download and restart for auto-update.
    updater: update_ui::Updater,
    /// Tray icon while the window is hidden, and the native window it restores.
    tray: Option<tray::Tray>,
    main_window: Option<isize>,
    notifications: Vec<shell::Notification>,
    notifications_open: bool,
    notifications_query: String,
    notifications_filter: shell::NotificationFilter,
    discord: discord::Presence,
    /// COVALOS account, Cloud Config Sync and the phone bridge.
    cloud: cloud_ui::Cloud,
    session_started: u64,
    splash_started: Option<std::time::Instant>,
    explorer_rect: Option<egui::Rect>,
    /// Bottom edge of the top bar as laid out this frame; the Notch fillets join it.
    chrome_bottom: Option<f32>,
    disk_checked: Option<std::time::Instant>,
    /// Open files changed on disk while they had unsaved edits.
    disk_conflicts: Vec<PathBuf>,
    /// VDE control plane, lateral agent worktrees and ACP handoff state.
    vde: vde::VdeState,
    work_hub: work_hub::WorkHub,
    #[cfg(test)]
    mood_override: Option<identity::Mood>,
}

impl Editor {
    pub fn from_preferences(ctx: &egui::Context, root: Option<PathBuf>) -> Self {
        let path = Preferences::path();
        let loaded = path.as_deref().map(Preferences::load).transpose();
        let (preferences, error) = match loaded {
            Ok(value) => (value.unwrap_or_default(), None),
            Err(error) => (Preferences::default(), Some(error)),
        };
        let mut editor = Self::new(ctx, root, preferences);
        editor.preferences_path = path;
        editor.restore_conversation();
        editor.companion.start(ctx);
        if let Some(error) = error {
            editor.error(format!("Could not read settings. {error}"));
        }
        editor
    }

    fn new(ctx: &egui::Context, root: Option<PathBuf>, preferences: Preferences) -> Self {
        theme::install_fonts(ctx, preferences.ubuntu_interface, preferences.hack_editor);
        // Ctrl +/- must zoom the panel under the pointer, not the whole interface.
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        theme::set_brightness(preferences.brightness);
        theme::install(
            ctx,
            preferences.font_size,
            preferences.high_contrast,
            preferences.theme,
        );
        let mut editor = Self {
            root: None,
            directories: HashMap::new(),
            directory_mtimes: HashMap::new(),
            documents: Vec::new(),
            active: None,
            focus_editor: false,
            cursor: 0,
            selection: None,
            sidebar: Sidebar::Files,
            workspace_query: String::new(),
            search_focus: false,
            search_hits: Vec::new(),
            search_job: None,
            find_open: false,
            find_focus: false,
            find_query: String::new(),
            find_match: None,
            find_empty: false,
            saved_preferences: preferences.clone(),
            preferences,
            preferences_path: None,
            settings_open: false,
            about_open: false,
            hub_open: false,
            connectors: connectors::Panel::default(),
            companion: companion::Companion::default(),
            identity: identity::Identity::default(),
            tools: tools::Tools::default(),
            terminals: terminal::Terminals::default(),
            lsp: lsp::Lsp::default(),
            ghost: ghost::Ghost::default(),
            git_gutter: git_gutter::GitGutter::default(),
            preview: preview::Preview::default(),
            palette: None,
            chat: hub::Chat::default(),
            chat_saved_revision: 0,
            chat_observed_revision: 0,
            chat_save_due: None,
            conversation_writable: true,
            conversation_exit_warning: false,
            hub: hub::Hub::default(),
            skills: skills::Skills::default(),
            include_active_file: false,
            include_project_note: false,
            notice: None,
            pending: None,
            force_close: false,
            entry_draft: None,
            file_drop: Default::default(),
            live: Default::default(),
            pending_delete: None,
            clean: clean::Clean::default(),
            nav: navigation::Navigation::default(),
            sidebar_requested: false,
            sidebar_open: true,
            explorer_filter: String::new(),
            updater: Default::default(),
            tray: None,
            main_window: None,
            notifications: Vec::new(),
            notifications_open: false,
            notifications_query: String::new(),
            notifications_filter: shell::NotificationFilter::All,
            discord: discord::Presence::default(),
            cloud: cloud_ui::Cloud::default(),
            session_started: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
            splash_started: if cfg!(test) {
                None
            } else {
                Some(std::time::Instant::now())
            },
            explorer_rect: None,
            chrome_bottom: None,
            disk_checked: None,
            disk_conflicts: Vec::new(),
            vde: vde::VdeState::default(),
            work_hub: work_hub::WorkHub::default(),
            #[cfg(test)]
            mood_override: None,
            syntax: egui_extras::syntax_highlighting::CodeTheme::dark(
                egui::TextStyle::Monospace.resolve(&ctx.style()).size,
            ),
        };
        let startup_root = root.or_else(|| {
            editor
                .preferences
                .last_workspace
                .clone()
                .filter(|p| p.is_dir())
        });
        if let Some(root) = startup_root {
            editor.open_workspace(root);
        }
        editor
    }

    fn pick_workspace(&mut self, ctx: &egui::Context) {
        let mut dialog = rfd::FileDialog::new().set_title("Open workspace");
        if let Some(root) = &self.root {
            dialog = dialog.set_directory(root);
        }
        if let Some(path) = dialog.pick_folder() {
            self.request(Pending::OpenWorkspace(path), ctx);
        }
    }

    fn open_workspace(&mut self, path: PathBuf) {
        let root = match path.canonicalize() {
            Ok(root) if root.is_dir() => root,
            Ok(_) => return self.error(tr("Choose a directory to open as a workspace.")),
            Err(error) => return self.error(format!("Could not open workspace. {error}")),
        };
        if self.root.as_ref() == Some(&root) {
            return;
        }
        if !self.save_conversation() {
            return;
        }
        self.snapshot_workspace_state();
        self.preferences.remember(&root);
        self.reset_chat();
        self.hub.change_workspace(
            self.preferences.note(&root).to_owned(),
            self.preferences.tasks(&root),
        );
        self.include_project_note = false;
        self.entry_draft = None;
        self.file_drop = Default::default();
        self.live = Default::default();
        self.root = Some(root.clone());
        self.vde.reset_pool();
        self.hub_open = false;
        self.tools.workspace_changed();
        self.terminals.workspace_changed(self.root.as_deref());
        self.directories.clear();
        self.documents.clear();
        self.active = None;
        self.sidebar = Sidebar::Files;
        self.sidebar_open = true;
        self.explorer_filter.clear();
        self.workspace_query.clear();
        self.search_hits.clear();
        self.search_job = None;
        self.find_open = false;
        self.notice = None;
        self.restore_conversation();
        // Restore previously open tabs and active file for this workspace.
        if let Some(saved) = self.preferences.workspace_files(&root).cloned() {
            for file in &saved.files {
                if file.is_file() {
                    self.open_file(file.clone());
                }
            }
            if let Some(active_path) = saved.active
                && let Some(idx) = self.documents.iter().position(|d| d.path == active_path)
            {
                self.activate(idx);
            }
        }
    }

    /// Leaves the current project and returns to Home with no workspace. Open tabs
    /// are remembered for the project, as when switching to another one.
    fn close_workspace(&mut self) {
        if self.root.is_none() || !self.save_conversation() {
            return;
        }
        self.snapshot_workspace_state();
        self.reset_chat();
        self.hub.change_workspace(String::new(), Vec::new());
        self.include_project_note = false;
        self.entry_draft = None;
        self.file_drop = Default::default();
        self.live = Default::default();
        self.root = None;
        self.vde.reset_pool();
        self.hub_open = false;
        self.tools.workspace_changed();
        self.terminals.workspace_changed(None);
        self.directories.clear();
        self.documents.clear();
        self.clean = clean::Clean::default();
        self.active = None;
        self.cursor = 0;
        self.selection = None;
        self.sidebar = Sidebar::Files;
        self.sidebar_requested = false;
        self.explorer_filter.clear();
        self.workspace_query.clear();
        self.search_hits.clear();
        self.search_job = None;
        self.find_open = false;
        self.notice = None;
    }

    fn snapshot_workspace_state(&mut self) {
        if let Some(root) = self.root.clone() {
            let files: Vec<PathBuf> = self.documents.iter().map(|d| d.path.clone()).collect();
            let active = self
                .active
                .and_then(|i| self.documents.get(i))
                .map(|d| d.path.clone());
            self.preferences
                .remember_workspace_files(&root, files, active);
        }
        self.preferences.agent_model = self.hub.agents.chat.model.clone();
        self.preferences.agent_effort = self.hub.agents.chat.effort.clone().unwrap_or_default();
        self.preferences.agent_session = self.hub.agents.chat.dock.clone();
        self.preferences.agent_detached = self.hub.agents.chat.detached.clone();
    }

    fn persist_all_state(&mut self) {
        self.snapshot_workspace_state();
        if let Some(rt) = self.hub.agents.runtime.as_mut() {
            rt.save_sessions();
        }
        if let Some(path) = &self.preferences_path {
            self.saved_preferences = self.preferences.clone();
            let _ = self.preferences.save(path);
        }
    }

    fn pick_file(&mut self) {
        if let Some(path) = self.pick_file_path() {
            self.open_file(path);
        }
    }

    fn pick_file_path(&self) -> Option<PathBuf> {
        let mut dialog = rfd::FileDialog::new().set_title(tr("Open file"));
        if let Some(root) = &self.root {
            dialog = dialog.set_directory(root);
        }
        dialog.pick_file()
    }

    fn pick_new_project(&mut self, ctx: &egui::Context) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Choose a name and location for the project")
            .save_file()
        else {
            return;
        };
        match std::fs::create_dir(&path) {
            Ok(()) => self.request(Pending::OpenWorkspace(path), ctx),
            Err(error) => self.error(format!("Could not create project folder. {error}")),
        }
    }

    fn open_file(&mut self, path: PathBuf) {
        if let Some(index) = self.load_file(path) {
            self.activate(index);
        }
    }

    fn load_file(&mut self, path: PathBuf) -> Option<usize> {
        let result = (|| {
            let path = path.canonicalize()?;
            if let Some(index) = self.documents.iter().position(|doc| doc.path == path) {
                return Ok(index);
            }
            self.documents.push(Document::open(path)?);
            self.notice = None;
            Ok::<_, std::io::Error>(self.documents.len() - 1)
        })();
        match result {
            Ok(index) => Some(index),
            Err(error) => {
                self.error(format!("Could not open file. {error}"));
                None
            }
        }
    }

    fn activate(&mut self, index: usize) {
        if let Some(path) = self.documents.get(index).map(|d| d.path.clone())
            && self.raise_floating(&path)
        {
            return;
        }
        if self.active != Some(index) {
            self.active = Some(index);
            self.include_active_file = false;
            self.cursor = 0;
            self.selection = None;
            self.find_match = None;
            self.find_empty = false;
        }
        self.focus_editor = true;
    }

    fn save_active(&mut self) {
        // A focused floating editor saves its own document.
        let floating = self
            .clean
            .focused
            .as_ref()
            .and_then(|path| self.documents.iter().position(|d| &d.path == path));
        if let Some(index) = floating.or(self.active) {
            self.save_document(index);
        }
    }

    fn save_document(&mut self, index: usize) {
        let Some(document) = self.documents.get_mut(index) else {
            return;
        };
        match document.save() {
            Ok(()) => {
                self.notice = Some((
                    false,
                    format!("Saved {}", workspace::filename(&document.path)),
                ))
            }
            Err(error) => self.error(format!("Could not save file. {error}")),
        }
    }

    fn save_all(&mut self) -> bool {
        for document in &mut self.documents {
            if let Err(error) = document.save() {
                let name = workspace::filename(&document.path);
                self.error(format!("Could not save {name}. {error}"));
                return false;
            }
        }
        true
    }

    fn request(&mut self, action: Pending, ctx: &egui::Context) {
        let dirty = match &action {
            Pending::CloseTab(index) => self.documents[*index].dirty,
            Pending::OpenWorkspace(path) => {
                if path.canonicalize().ok().as_ref() == self.root.as_ref() && self.root.is_some() {
                    return;
                }
                self.documents.iter().any(|doc| doc.dirty)
            }
            Pending::CloseWorkspace => {
                if self.root.is_none() {
                    return;
                }
                self.documents.iter().any(|doc| doc.dirty)
            }
            Pending::Exit => self.documents.iter().any(|doc| doc.dirty),
        };
        if dirty {
            self.pending = Some(action);
        } else {
            self.perform(action, ctx);
        }
    }

    fn perform(&mut self, action: Pending, ctx: &egui::Context) {
        match action {
            Pending::OpenWorkspace(path) => self.open_workspace(path),
            Pending::CloseWorkspace => self.close_workspace(),
            Pending::CloseTab(index) => {
                if self.active == Some(index) {
                    self.include_active_file = false;
                }
                self.documents.remove(index);
                self.active = self.active.and_then(|active| match active.cmp(&index) {
                    std::cmp::Ordering::Less => Some(active),
                    std::cmp::Ordering::Equal if self.documents.is_empty() => None,
                    std::cmp::Ordering::Equal => Some(active.min(self.documents.len() - 1)),
                    std::cmp::Ordering::Greater => Some(active - 1),
                });
                if let Some(active) = self.active
                    && self.clean.is_floating(&self.documents[active].path)
                {
                    self.active = self.next_docked(active);
                }
                self.cursor = 0;
                self.selection = None;
                self.find_match = None;
                self.find_empty = false;
                self.focus_editor = self.active.is_some();
            }
            Pending::Exit => {
                if !self.save_conversation() {
                    self.conversation_exit_warning = true;
                    return;
                }
                self.persist_all_state();
                self.force_close = true;
                self.chat.run.take();
                self.hub.general_chat.run.take();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    #[cfg(test)]
    fn create_file(&mut self, name: &str) -> bool {
        let Some(root) = &self.root else { return false };
        match workspace::create_file(root, name) {
            Ok(path) => {
                if let Some(parent) = path.parent() {
                    self.directories.remove(parent);
                }
                self.open_file(path);
                true
            }
            Err(error) => {
                self.error(format!("Could not create file. {error}"));
                false
            }
        }
    }

    fn error(&mut self, message: impl Into<String>) {
        let message = message.into();
        self.editor_log(&message);
        self.notify(shell::NotificationSource::Covalos, message.clone(), true);
        self.notice = Some((true, message));
    }

    fn notify(
        &mut self,
        source: shell::NotificationSource,
        message: impl Into<String>,
        is_error: bool,
    ) {
        const MAX_NOTIFICATIONS: usize = 64;
        let message = message.into();
        if self.notifications.len() >= MAX_NOTIFICATIONS {
            self.notifications.remove(0);
        }
        self.notifications.push(shell::Notification {
            source,
            message,
            is_error,
            unread: !self.notifications_open,
        });
    }

    fn show_find(&mut self) {
        if self.active.is_some() {
            self.find_open = true;
            self.find_focus = true;
        }
    }

    fn find(&mut self, reverse: bool) {
        self.find_empty = false;
        let Some(doc) = self.active.and_then(|index| self.documents.get(index)) else {
            return;
        };
        if self.find_query.is_empty() {
            self.find_match = None;
            return;
        }
        let anchor = self.find_match.map_or(
            self.cursor,
            |(start, end)| if reverse { start } else { end },
        );
        let anchor = doc
            .text
            .char_indices()
            .nth(anchor)
            .map_or(doc.text.len(), |(index, _)| index);
        let matcher = workspace::literal_query(&self.find_query);
        let found = if reverse {
            matcher
                .find_iter(&doc.text[..anchor])
                .last()
                .or_else(|| matcher.find_iter(&doc.text).last())
        } else {
            matcher
                .find_at(&doc.text, anchor)
                .or_else(|| matcher.find(&doc.text))
        };
        self.find_match = found.map(|m| {
            let start = doc.text[..m.start()].chars().count();
            (start, start + m.as_str().chars().count())
        });
        self.find_empty = found.is_none();
        if self.find_match.is_some() {
            self.selection = self.find_match;
        }
    }

    fn start_search(&mut self, ctx: &egui::Context) {
        self.search_hits.clear();
        self.search_job = None;
        let Some(root) = self.root.clone() else {
            return;
        };
        if self.workspace_query.is_empty() {
            return;
        }
        let query = self.workspace_query.clone();
        let (sender, hits) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = cancelled.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            workspace::search(&root, &query, worker_cancelled, |hit| {
                let received = sender.send(hit).is_ok();
                ctx.request_repaint();
                received
            });
            drop(sender);
            ctx.request_repaint();
        });
        self.search_job = Some(SearchJob { hits, cancelled });
    }

    fn select_hit(&mut self, index: usize) {
        let hit = &self.search_hits[index];
        let (path, line, column) = (hit.path.clone(), hit.line, hit.column);
        self.open_file(path.clone());
        let Some(doc) = self.active.map(|index| &self.documents[index]) else {
            return;
        };
        if doc.path != path {
            return;
        }
        let row_start = doc
            .text
            .split_inclusive('\n')
            .take(line - 1)
            .map(|row| row.chars().count())
            .sum::<usize>();
        let row_length = doc
            .text
            .split('\n')
            .nth(line - 1)
            .map_or(0, |row| row.chars().count());
        let index = row_start + column.min(row_length);
        self.selection = Some((index, index));
    }

    fn conversation_close_modal(&mut self, ctx: &egui::Context) {
        if !self.conversation_exit_warning {
            return;
        }
        egui::Window::new(tr("Conversation could not be saved"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(tr("Your latest chat changes are still in memory."));
                ui.horizontal(|ui| {
                    if ui.button(tr("Retry save and close")).clicked() {
                        self.conversation_exit_warning = false;
                        self.perform(Pending::Exit, ctx);
                    }
                    if ui.button(tr("Close without saving chat")).clicked() {
                        self.conversation_exit_warning = false;
                        self.chat_saved_revision = self.chat.revision;
                        self.perform(Pending::Exit, ctx);
                    }
                    if ui.button(tr("Keep editing")).clicked() {
                        self.conversation_exit_warning = false;
                    }
                });
            });
    }

    fn restore_conversation(&mut self) {
        self.chat_saved_revision = 0;
        self.chat_observed_revision = 0;
        self.chat_save_due = None;
        self.conversation_writable = true;
        let Some((config, root)) = self.preferences_path.as_deref().zip(self.root.as_deref())
        else {
            return;
        };
        match sessions::Conversation::load(config, root) {
            Ok(Some(value)) => self.chat = hub::Chat::restore(value),
            Ok(None) => {}
            Err(error) => {
                self.conversation_writable = false;
                self.chat_saved_revision = self.chat.revision;
                self.error(format!("Could not restore the conversation. Its stored file has been preserved. {error}"));
            }
        }
    }

    fn save_conversation(&mut self) -> bool {
        self.chat_save_due = None;
        if self.chat_saved_revision == self.chat.revision {
            return true;
        }
        let Some((config, root)) = self.preferences_path.as_deref().zip(self.root.as_deref())
        else {
            return true;
        };
        let result = if self.conversation_writable {
            self.chat.snapshot(root).save(config)
        } else {
            Err(std::io::Error::other(
                "Repair or move the unreadable conversation file before saving this workspace's chat.",
            ))
        };
        match result {
            Ok(()) => {
                self.chat_saved_revision = self.chat.revision;
                true
            }
            Err(error) => {
                self.error(format!("Could not save the conversation. {error}"));
                false
            }
        }
    }

    fn autosave_conversation(&mut self, ctx: &egui::Context) {
        if self.preferences_path.is_none() || self.root.is_none() {
            return;
        }
        if self.chat_observed_revision != self.chat.revision {
            self.chat_observed_revision = self.chat.revision;
            self.chat_save_due =
                Some(std::time::Instant::now() + std::time::Duration::from_millis(750));
        }
        if let Some(due) = self.chat_save_due {
            let remaining = due.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                self.save_conversation();
            } else {
                ctx.request_repaint_after(remaining);
            }
        }
    }

    fn reset_chat(&mut self) {
        let revision = self.chat.revision.wrapping_add(1);
        self.chat = hub::Chat::default();
        self.chat.revision = revision;
        self.hub.discard_workflow();
        self.save_task_history();
        self.include_active_file = false;
    }

    fn send_prompt(&mut self, ctx: &egui::Context) {
        let prompt = self.chat.prompt.trim();
        let Some(root) = self.root.clone() else {
            return;
        };
        if prompt.is_empty() || self.chat.run.is_some() || self.hub.workflow.is_some() {
            return;
        }
        let mut message = prompt.to_owned();
        let include = std::mem::take(&mut self.include_active_file);
        let input = if let Some(document) = self.active.map(|index| &self.documents[index])
            && let Ok(path) = document.path.strip_prefix(&root)
        {
            if include {
                message.push_str(&format!("\n\nAttached: {}", path.display()));
            }
            assistant::with_file_context(prompt, path, include.then_some(&document.text))
        } else {
            prompt.to_owned()
        };
        self.chat.push("You", message);
        self.chat.prompt.clear();
        self.tools.log_agent("Codex request started");
        self.chat
            .start(assistant::Scope::Workspace, root, input, ctx);
    }

    /// Picks up files that agents, git or other tools changed on disk.
    fn check_disk(&mut self, ctx: &egui::Context) {
        if self
            .disk_checked
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(900))
        {
            return;
        }
        self.disk_checked = Some(std::time::Instant::now());
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
        let mut log = Vec::new();
        for doc in &mut self.documents {
            let prior = if self.live.follow && doc.path.starts_with(&self.live.dir) {
                Some(doc.text.as_str())
            } else {
                None
            };
            let prev = prior.filter(|_| doc.has_disk_changes()).map(str::to_owned);
            match doc.sync_from_disk() {
                workspace::DiskState::Reloaded => {
                    if let Some(before) = prev {
                        let index = before
                            .chars()
                            .zip(doc.text.chars())
                            .take_while(|(a, b)| a == b)
                            .count();
                        self.live.marker =
                            Some((doc.path.clone(), index, std::time::Instant::now()));
                    }
                    log.push(format!("Reloaded {} (changed on disk)", doc.path.display()));
                }
                workspace::DiskState::Conflict => {
                    if !self.disk_conflicts.contains(&doc.path) {
                        self.disk_conflicts.push(doc.path.clone());
                    }
                }
                workspace::DiskState::Same => {}
            }
        }
        for line in log {
            self.editor_log(&line);
        }
        let open: Vec<PathBuf> = self.documents.iter().map(|d| d.path.clone()).collect();
        self.disk_conflicts.retain(|p| open.contains(p));
        self.refresh_changed_directories();
    }

    /// Invalidates cached explorer folders whose directory mtime changed on disk.
    fn refresh_changed_directories(&mut self) {
        self.directory_mtimes
            .retain(|path, _| self.directories.contains_key(path));
        let mut stale = Vec::new();
        for (path, load) in &self.directories {
            if !matches!(load, DirectoryLoad::Ready(_)) {
                continue;
            }
            let current = std::fs::metadata(path).and_then(|m| m.modified()).ok();
            if let Some(prev) = self.directory_mtimes.get(path) {
                if *prev != current {
                    stale.push(path.clone());
                }
            } else {
                self.directory_mtimes.insert(path.clone(), current);
            }
        }
        for path in stale {
            self.directories.remove(&path);
            self.directory_mtimes.remove(&path);
        }
    }

    fn poll(&mut self) {
        if let Some(job) = &self.search_job {
            loop {
                match job.hits.try_recv() {
                    Ok(hit) => self.search_hits.push(hit),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        self.search_job = None;
                        break;
                    }
                }
            }
        }
    }
}

impl Editor {
    fn agent_mood(&self, focused: bool) -> identity::Mood {
        #[cfg(test)]
        if let Some(mood) = self.mood_override {
            return mood;
        }
        if !focused {
            return identity::Mood::Sleeping;
        }
        if self.hub.approval_pending() || self.companion.counts().1 > 0 {
            return identity::Mood::Approval;
        }
        if self.search_job.is_some() {
            return identity::Mood::Searching;
        }
        let mood = self.hub.mood(&self.chat);
        if mood == identity::Mood::Idle {
            self.companion.reported_mood()
        } else {
            mood
        }
    }

    fn render(&mut self, ctx: &egui::Context) {
        i18n::set(self.preferences.language);
        syntax::set_style(self.preferences.syntax);
        motion::set_intensity(if self.preferences.reduce_motion {
            0.0
        } else {
            self.preferences.motion
        });
        let focused = ctx.input(|input| input.focused);
        ctx.style_mut(|style| {
            style.animation_time = if focused && !self.preferences.reduce_motion {
                theme::HOVER_SECONDS
            } else {
                0.0
            };
            style.spacing.interact_size.y = if self.preferences.compact { 24.0 } else { 28.0 };
        });
        self.poll();
        self.poll_chats(ctx);
        self.poll_agent_runtime(ctx);
        self.cloud_tick(ctx);
        self.tools.poll();
        self.terminals.poll();
        self.live_tick(ctx);
        self.check_disk(ctx);
        self.lsp_sync(ctx);
        if self.terminals.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        let snapshots = self.hub.snapshots(&self.chat, self.root.as_deref());
        self.companion.sync(
            snapshots,
            ctx,
            self.preferences.quiet_notifications,
            self.preferences.notification_interval,
        );
        let mood = self.agent_mood(focused);
        self.identity.begin(
            ctx,
            &self.preferences.identity,
            self.preferences.reduce_motion,
            // The background only runs where it can be seen: Home (also when every
            // file floats in Clean Code), the Agents area, or behind code
            // if enabled.
            self.hub_open
                || self.documents.is_empty()
                || self.active.is_none()
                || self.preferences.identity.behind_code,
            mood,
        );
        if (ctx.zoom_factor() - self.preferences.ui_scale).abs() > 0.001 {
            ctx.set_zoom_factor(self.preferences.ui_scale);
        }
        self.update_presence(mood);
        self.tick_updater(ctx);
        self.tick_tray(ctx);
        self.poll_vde_control();
        if ctx.input(|input| input.viewport().close_requested()) && !self.force_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.close_window(ctx);
        }

        if self.pending.is_none()
            && self.palette.is_none()
            && self.pending_delete.is_none()
            && !self.conversation_exit_warning
        {
            self.shortcuts(ctx);
        }
        self.begin_navigation(ctx);
        // The chrome color also fills the spacing between rounded panels in OLED Dark.
        ctx.layer_painter(egui::LayerId::background()).rect_filled(
            ctx.content_rect(),
            0,
            theme::colors().canvas,
        );
        self.top_bar(ctx);
        self.status_bar(ctx);
        let chrome = theme::panel_frame(egui::Margin::ZERO);
        let oled = self.preferences.theme.uses_oled_layout();
        let workspace = if oled {
            theme::editor_frame().fill(theme::colors().canvas)
        } else {
            chrome
        };
        if self.connectors.docked() {
            self.activity_rail(ctx);
            egui::CentralPanel::default()
                .frame(workspace)
                .show(ctx, |ui| self.connector_panel(ui));
        } else if self.hub_open {
            egui::CentralPanel::default()
                .frame(workspace)
                .show(ctx, |ui| self.agent_hub(ui));
        } else {
            let focus = self.clean.focus;
            if !focus {
                self.tools_panel(ctx);
            }
            self.activity_rail(ctx);
            if !focus {
                // Without a project the welcome view takes the whole work area;
                // the panel returns when a folder opens or the user asks for it.
                if self.sidebar_visible() {
                    self.sidebar(ctx);
                }
                self.assistant_panel(ctx);
            }
            self.preview_panel(ctx);
            let frame = if oled
                || self.active.is_some()
                || (self.sidebar == Sidebar::Git && self.tools.showing_diff())
            {
                theme::editor_frame()
            } else {
                chrome
            };
            egui::CentralPanel::default()
                .frame(frame)
                .show(ctx, |ui| self.editor_panel(ui));
        }
        self.floating_editors(ctx);
        self.floating_terminals(ctx);
        self.floating_agents(ctx);
        self.tunnel_modal(ctx);
        self.settings_window(ctx);
        self.about_window(ctx);
        self.notifications_modal(ctx);
        self.palette_modal(ctx);
        self.modals(ctx);
        self.agent_usage_modal(ctx);
        self.conversation_close_modal(ctx);
        self.file_dialogs(ctx);
        self.companion_surface(ctx);
        self.startup_splash(ctx);
        self.end_navigation(ctx);
        theme::pointer_cursor(ctx);
        self.connector_window(ctx);
    }

    /// Brief atmospheric ASCII 'C' loading splash on launch, fading smoothly into the editor.
    fn startup_splash(&mut self, ctx: &egui::Context) {
        let Some(started) = self.splash_started else {
            return;
        };
        if self.preferences.reduce_motion
            || ctx.input(|i| i.pointer.any_pressed() || !i.keys_down.is_empty())
        {
            self.splash_started = None;
            return;
        }
        const HOLD: f32 = 1.45;
        const FADE: f32 = 0.55;
        const TOTAL: f32 = HOLD + FADE;
        let elapsed = started.elapsed().as_secs_f32();
        if elapsed >= TOTAL {
            self.splash_started = None;
            return;
        }
        let fade = if elapsed <= HOLD {
            1.0
        } else {
            1.0 - egui::emath::easing::cubic_out(((elapsed - HOLD) / FADE).clamp(0.0, 1.0))
        };
        let load_t = (elapsed / HOLD).clamp(0.0, 1.0);
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::new("covalos-startup-splash"))
            .order(egui::Order::Tooltip)
            .fixed_pos(screen.min)
            .interactable(false)
            .show(ctx, |ui| {
                let painter = ui.painter();
                painter.rect_filled(
                    screen,
                    0,
                    egui::Color32::from_rgba_unmultiplied(8, 7, 12, (255.0 * fade) as u8),
                );
                const LOGO: &[&str] = &[
                    "      ░▒▓███████▓▒░      ",
                    "    ░▓█████████████▓░    ",
                    "   ▓█████▓▒░░░▒▓█████░   ",
                    "  ▓████▒         ░▒▓▒░   ",
                    "  ████▓                  ",
                    "  ████▓                  ",
                    "  ▓████▒         ░▒▓▒░   ",
                    "   ▓█████▓▒░░░▒▓█████░   ",
                    "    ░▓█████████████▓░    ",
                    "      ░▒▓███████▓▒░      ",
                ];
                let accent = theme::colors().accent;
                let text_col = theme::colors().text;
                let line_h = 18.0_f32;
                let total_h = LOGO.len() as f32 * line_h;
                let top_y = screen.center().y - total_h * 0.5;
                for (idx, row) in LOGO.iter().enumerate() {
                    let row_t = ((load_t * (LOGO.len() as f32 + 2.5)) - idx as f32).clamp(0.0, 1.0);
                    if row_t <= 0.01 {
                        continue;
                    }
                    let shimmer = (1.0 - (idx as f32 / LOGO.len() as f32 - load_t).abs() * 2.8)
                        .clamp(0.0, 1.0);
                    let col = motion::blend(accent.gamma_multiply(0.75), text_col, shimmer * 0.85)
                        .gamma_multiply(row_t * fade);
                    painter.text(
                        egui::pos2(screen.center().x, top_y + idx as f32 * line_h),
                        egui::Align2::CENTER_CENTER,
                        *row,
                        egui::FontId::monospace(15.0),
                        col,
                    );
                }
            });
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }
}
impl Editor {
    fn discord_snapshot(&self, mood: identity::Mood) -> discord::Snapshot {
        let prefs = &self.preferences.discord;
        let running_agents = self.hub.agents.runtime.as_ref().map_or(0, |runtime| {
            runtime
                .sessions
                .iter()
                .filter(|session| session.running())
                .count()
        }) + usize::from(self.chat.run.is_some());
        let scene = if mood == identity::Mood::Approval {
            discord::Scene::Approval
        } else if running_agents > 0 {
            discord::Scene::Agents {
                count: running_agents,
            }
        } else if mood == identity::Mood::Sleeping {
            discord::Scene::Resting
        } else if self.hub_open && self.hub.work_hub_active() {
            discord::Scene::WorkHub
        } else if self.hub_open {
            discord::Scene::Agents { count: 0 }
        } else if self.sidebar == Sidebar::Git && self.tools.showing_diff() {
            discord::Scene::Reviewing
        } else if self.terminals.busy() {
            discord::Scene::Terminal
        } else if self.active.is_some() {
            discord::Scene::Editing
        } else if self.root.is_some() {
            discord::Scene::Workspace
        } else {
            discord::Scene::Idle
        };
        let raw_language = self
            .active
            .and_then(|i| self.documents.get(i))
            .and_then(|d| d.path.extension())
            .and_then(|e| e.to_str())
            .and_then(language_name);
        let language = raw_language
            .filter(|_| prefs.show_language)
            .map(str::to_owned);
        let language_asset = raw_language
            .filter(|_| prefs.show_language)
            .and_then(language_asset_key);
        let theme_name = self.preferences.theme.name();
        let theme = theme_name.strip_prefix("Covalos ").unwrap_or(theme_name);
        discord::Snapshot {
            scene,
            language,
            language_asset,
            project: self
                .root
                .as_deref()
                .filter(|_| prefs.show_project)
                .map(workspace::filename),
            theme,
            open_files: self.documents.len(),
            lateral_slots: self.lateral_slot_summary(),
            started: prefs.show_elapsed.then_some(self.session_started),
            show_activity: prefs.show_activity,
            show_language: prefs.show_language,
            style: prefs.style,
            animate: prefs.animate && !self.preferences.reduce_motion,
        }
    }

    /// Coarse, privacy-safe activity for Discord Rich Presence. Paths and file names are
    /// never sent; the project name only with explicit opt-in.
    fn update_presence(&mut self, mood: identity::Mood) {
        let snapshot = self.discord_snapshot(mood);
        self.discord.update(&self.preferences.discord, snapshot);
    }
}

fn language_name(extension: &str) -> Option<&'static str> {
    match extension.to_ascii_lowercase().as_str() {
        "rs" => Some("Rust"),
        "ts" | "tsx" | "mts" | "cts" => Some("TypeScript"),
        "js" | "jsx" | "mjs" | "cjs" => Some("JavaScript"),
        "py" => Some("Python"),
        "go" => Some("Go"),
        "java" => Some("Java"),
        "kt" | "kts" => Some("Kotlin"),
        "cs" => Some("C#"),
        "c" | "h" => Some("C"),
        "cpp" | "cc" | "hpp" => Some("C++"),
        "swift" => Some("Swift"),
        "rb" => Some("Ruby"),
        "php" => Some("PHP"),
        "html" | "htm" => Some("HTML"),
        "css" | "scss" => Some("CSS"),
        "md" => Some("Markdown"),
        "json" => Some("JSON"),
        "toml" => Some("TOML"),
        "yaml" | "yml" => Some("YAML"),
        "luau" => Some("Luau"),
        "lua" => Some("Lua"),
        "sql" => Some("SQL"),
        "sh" | "bash" | "zsh" => Some("Shell"),
        "ps1" => Some("PowerShell"),
        "wgsl" | "glsl" => Some("Shader"),
        "vue" => Some("Vue"),
        "svelte" => Some("Svelte"),
        "zig" => Some("Zig"),
        _ => None,
    }
}

fn language_asset_key(language: &str) -> Option<String> {
    match language {
        "Rust" | "TypeScript" | "JavaScript" | "Python" | "Go" | "Java" | "Kotlin" | "C#" | "C"
        | "C++" | "Swift" | "Ruby" | "PHP" | "HTML" | "CSS" | "Markdown" | "JSON" | "TOML"
        | "YAML" => Some(
            language
                .to_ascii_lowercase()
                .replace('#', "sharp")
                .replace("++", "pp"),
        ),
        _ => None,
    }
}

impl eframe::App for Editor {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.main_window = tray::window_of(frame);
        self.render(ctx);
        self.sync_preview(ctx, frame);
        self.autosave_conversation(ctx);
        self.snapshot_workspace_state();
        if self.preferences != self.saved_preferences
            && !ctx.input(|input| input.pointer.any_down())
        {
            self.saved_preferences = self.preferences.clone();
            if let Some(path) = &self.preferences_path
                && let Err(error) = self.preferences.save(path)
            {
                self.error(format!("Could not save editor settings. {error}"));
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let _ = self.save_conversation();
        self.persist_all_state();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unreadable_history_is_preserved_and_failed_exit_can_be_cancelled() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        let config = dir.path().join("settings/editor.json");
        let ctx = egui::Context::default();
        sessions::Conversation::new(
            &root,
            assistant::Provider::Codex,
            None,
            "",
            std::iter::empty(),
            false,
        )
        .save(&config)?;
        let file = std::fs::read_dir(config.parent().unwrap().join("conversations"))?
            .next()
            .unwrap()?
            .path();
        std::fs::write(&file, "{corrupted history")?;
        let mut editor = Editor::new(&ctx, Some(root), Preferences::default());
        editor.preferences_path = Some(config);
        editor.restore_conversation();
        assert!(!editor.conversation_writable);
        assert!(editor.notice.as_ref().is_some_and(|(error, _)| *error));
        editor.chat.push("You", "New message".into());
        editor.perform(Pending::Exit, &ctx);
        assert!(editor.conversation_exit_warning);
        assert!(!editor.force_close);
        assert_eq!(std::fs::read_to_string(file)?, "{corrupted history");
        Ok(())
    }

    #[test]
    fn conversations_survive_restart_switching_and_new_chat() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let a = dir.path().join("project-a");
        let b = dir.path().join("project-b");
        std::fs::create_dir_all(&a)?;
        std::fs::create_dir_all(&b)?;
        let config = dir.path().join("settings/editor.json");
        let ctx = egui::Context::default();
        let mut first = Editor::new(&ctx, Some(a.clone()), Preferences::default());
        first.preferences_path = Some(config.clone());
        first.chat.push("You", "¿Dónde quedamos?".into());
        first.chat.session = Some("session-recovery-test".into());
        first.chat.prompt = "Continuar mañana".into();
        first.open_workspace(b);
        assert!(first.chat.messages.is_empty());
        first.chat.push("You", "Independent project".into());
        first.open_workspace(a.clone());
        assert_eq!(first.chat.messages[0].text, "¿Dónde quedamos?");
        assert_eq!(first.chat.prompt, "Continuar mañana");
        assert!(first.save_conversation());
        drop(first);
        let mut second = Editor::new(&ctx, Some(a.clone()), Preferences::default());
        second.preferences_path = Some(config.clone());
        second.restore_conversation();
        assert_eq!(
            second.chat.session.as_deref(),
            Some("session-recovery-test")
        );
        assert_eq!(second.chat.prompt, "Continuar mañana");
        assert!(second.chat.run.is_none());
        assert!(second.hub.workflow.is_none());
        assert!(!second.hub.approval_pending());
        second.reset_chat();
        assert!(second.save_conversation());
        drop(second);
        let mut third = Editor::new(&ctx, Some(a), Preferences::default());
        third.preferences_path = Some(config);
        third.restore_conversation();
        assert!(third.chat.messages.is_empty());
        assert!(third.chat.session.is_none());
        Ok(())
    }

    #[test]
    fn workspace_editing_and_find_render_in_the_normal_view() -> std::io::Result<()> {
        let folder = tempfile::tempdir()?;
        let ctx = egui::Context::default();
        let mut editor = Editor::new(&ctx, Some(folder.path().to_owned()), Preferences::default());
        assert!(editor.create_file("example.rs"));
        let document = &mut editor.documents[0];
        document.text.push_str("fn main() { }\n// Unicode: café\n");
        document.update_dirty();
        editor.save_active();
        assert!(!editor.documents[0].dirty);
        editor.show_find();
        editor.find_query = "CAFÉ".into();
        editor.find(false);
        assert!(editor.find_match.is_some());

        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1390.0, 860.0),
                )),
                ..Default::default()
            },
            |ctx| editor.render(ctx),
        );
        assert!(!output.shapes.is_empty());
        assert_eq!(
            std::fs::read_to_string(folder.path().join("example.rs"))?,
            "fn main() { }\n// Unicode: café\n"
        );
        Ok(())
    }

    #[test]
    fn typing_in_the_editor_closes_pairs_and_indents() {
        let folder = tempfile::tempdir().expect("temp dir");
        let ctx = egui::Context::default();
        let mut editor = Editor::new(&ctx, Some(folder.path().to_owned()), Preferences::default());
        assert!(editor.create_file("main.rs"));
        editor.documents[0].text = "fn main() ".into();
        editor.focus_editor = true;
        let screen = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1390.0, 860.0),
        ));
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        for events in [
            vec![],
            vec![egui::Event::Text("{".into())],
            vec![key(egui::Key::Enter)],
            vec![egui::Event::Text("x".into())],
        ] {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: screen,
                    events,
                    ..Default::default()
                },
                |ctx| editor.render(ctx),
            );
        }
        assert_eq!(editor.documents[0].text, "fn main() {\n    x\n}");
        assert!(editor.documents[0].dirty);
    }

    #[test]
    fn ghost_text_completes_a_line_with_tab() {
        let folder = tempfile::tempdir().expect("temp dir");
        let ctx = egui::Context::default();
        let mut editor = Editor::new(&ctx, Some(folder.path().to_owned()), Preferences::default());
        assert!(editor.create_file("main.rs"));
        editor.documents[0].text = "let total = items.len();\nlet tota".into();
        editor.focus_editor = true;
        let screen = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1390.0, 860.0),
        ));
        let mut frame = |events: Vec<egui::Event>| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: screen,
                    events,
                    ..Default::default()
                },
                |ctx| editor.render(ctx),
            );
        };
        frame(vec![]);
        frame(vec![egui::Event::Text("l".into())]);
        std::thread::sleep(std::time::Duration::from_millis(220));
        frame(vec![]);
        frame(vec![egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        frame(vec![]);
        assert_eq!(
            editor.documents[0].text,
            "let total = items.len();\nlet total = items.len();"
        );
    }

    #[test]
    #[ignore = "opens a native Windows test window and captures its own rendered frames"]
    #[cfg(windows)]
    fn capture_native_smoke_frames() -> Result<(), Box<dyn std::error::Error>> {
        use eframe::egui::{Event, UserData, ViewportBuilder, ViewportCommand};
        use winit::platform::windows::EventLoopBuilderExtWindows;

        struct Smoke {
            editor: Editor,
            fixture: PathBuf,
            output: PathBuf,
            sent: bool,
            frame: usize,
            deadline: std::time::Instant,
        }

        impl eframe::App for Smoke {
            fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
                use std::time::Duration;

                if self.frame >= 3 {
                    return;
                }
                assert!(
                    std::time::Instant::now() < self.deadline,
                    "native render did not report a screenshot"
                );
                let screenshot = ctx.input(|input| {
                    input.events.iter().find_map(|event| {
                        if let Event::Screenshot { image, .. } = event {
                            Some(image.clone())
                        } else {
                            None
                        }
                    })
                });
                if let Some(pixels) = screenshot {
                    let bytes = pixels
                        .pixels
                        .iter()
                        .flat_map(|pixel| pixel.to_array())
                        .collect::<Vec<_>>();
                    image::save_buffer(
                        self.output.join(format!("frame-{}.png", self.frame)),
                        &bytes,
                        pixels.size[0] as u32,
                        pixels.size[1] as u32,
                        image::ColorType::Rgba8,
                    )
                    .expect("save rendered frame");
                    self.frame += 1;
                    self.sent = false;
                    match self.frame {
                        1 => self.editor.open_file(self.fixture.join("src/main.rs")),
                        2 => self.editor.hub_open = true,
                        _ => {
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                            return;
                        }
                    }
                }
                self.editor.render(ctx);
                if !self.sent {
                    self.sent = true;
                    ctx.send_viewport_cmd(ViewportCommand::Screenshot(UserData::default()));
                }
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }

        let output = std::env::var_os("COVALOS_SMOKE_DIR")
            .or_else(|| std::env::var_os("AEROS_SMOKE_DIR"))
            .map(PathBuf::from)
            .ok_or("set COVALOS_SMOKE_DIR")?;
        std::fs::create_dir_all(&output)?;
        let fixture = tempfile::tempdir()?;
        std::fs::create_dir(fixture.path().join("src"))?;
        std::fs::write(
            fixture.path().join("src/main.rs"),
            "fn main() {\n    println!(\"Hello from COVALOS\");\n}\n",
        )?;
        std::fs::write(
            fixture.path().join("Cargo.toml"),
            "[package]\nname = \"sample-workspace\"\n",
        )?;
        let root = fixture.path().to_owned();
        let options = eframe::NativeOptions {
            viewport: ViewportBuilder::default()
                .with_inner_size([1040.0, 690.0])
                .with_title("COVALOS render test"),
            event_loop_builder: Some(Box::new(|builder| {
                builder.with_any_thread(true);
            })),
            ..Default::default()
        };
        eframe::run_native(
            "COVALOS render test",
            options,
            Box::new(move |cc| {
                let editor = Editor::new(&cc.egui_ctx, Some(root.clone()), Preferences::default());
                Ok(Box::new(Smoke {
                    editor,
                    fixture: root,
                    output,
                    sent: false,
                    frame: 0,
                    deadline: std::time::Instant::now() + std::time::Duration::from_secs(12),
                }))
            }),
        )?;
        Ok(())
    }

    #[test]
    fn close_project_asks_to_save_then_returns_home() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let ctx = egui::Context::default();
        let mut editor = Editor::new(&ctx, Some(dir.path().to_owned()), Preferences::default());
        assert!(editor.create_file("main.rs"));
        editor.documents[0].text = "fn main() {}".into();
        editor.documents[0].update_dirty();
        editor.request(Pending::CloseWorkspace, &ctx);
        assert!(editor.pending.is_some(), "unsaved edits ask first");
        assert!(editor.root.is_some());
        editor.pending = None;
        editor.save_all();
        editor.request(Pending::CloseWorkspace, &ctx);
        assert!(editor.pending.is_none());
        assert!(editor.root.is_none());
        assert!(editor.documents.is_empty() && editor.active.is_none());
        // Closing again with no project does nothing.
        editor.request(Pending::CloseWorkspace, &ctx);
        assert!(editor.pending.is_none());
        Ok(())
    }

    #[test]
    fn compact_views_dirty_close_and_workspace_switch_preserve_edits() -> std::io::Result<()> {
        let first = tempfile::tempdir()?;
        let second = tempfile::tempdir()?;
        let ctx = egui::Context::default();
        let mut editor = Editor::new(&ctx, Some(first.path().to_owned()), Preferences::default());
        assert!(editor.create_file("first.rs"));
        assert!(editor.create_file("second.rs"));
        editor.documents[0].text = "let n = 1;".into();
        editor.documents[0].update_dirty();
        editor.request(Pending::CloseTab(0), &ctx);
        assert!(editor.pending.is_some());
        assert_eq!(editor.documents.len(), 2);
        editor.pending = None;
        editor.request(Pending::OpenWorkspace(second.path().to_owned()), &ctx);
        assert!(editor.pending.is_some());
        assert!(
            editor
                .root
                .as_ref()
                .is_some_and(|root| root == &first.path().canonicalize().unwrap())
        );
        editor.pending = None;
        editor.save_all();
        editor.request(Pending::CloseTab(0), &ctx);
        assert_eq!(editor.active, Some(0));
        assert_eq!(workspace::filename(&editor.documents[0].path), "second.rs");

        for (size, scale) in [
            ([920.0, 600.0], 1.0),
            ([1390.0, 860.0], 1.25),
            ([1920.0, 1080.0], 1.5),
        ] {
            ctx.set_pixels_per_point(scale);
            for hub in [false, true] {
                editor.hub_open = hub;
                editor.preferences.tools_open = true;
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(size[0], size[1]),
                        )),
                        ..Default::default()
                    },
                    |ctx| editor.render(ctx),
                );
                assert!(!output.shapes.is_empty());
                assert!(
                    output
                        .shapes
                        .iter()
                        .all(|shape| shape.clip_rect.is_finite())
                );
            }
        }
        editor.open_palette(&ctx);
        let output = ctx.run(egui::RawInput::default(), |ctx| editor.render(ctx));
        assert!(!output.shapes.is_empty());
        Ok(())
    }
}
