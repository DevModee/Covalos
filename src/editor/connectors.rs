use std::{collections::BTreeMap, path::PathBuf, time::Instant};

use covalos_agents::connectors::{Artwork, Connection, Plugin, parse_manifest, roblox};
use eframe::egui::{
    self, Context, Id, RichText, ScrollArea, TextEdit, Ui, ViewportBuilder, ViewportClass,
    ViewportCommand, ViewportId,
};
use serde::{Deserialize, Serialize};

use super::{Editor, theme::*};

const ROBLOX_MCP: &str = "https://create.roblox.com/docs/studio/mcp";
pub(super) const ROBLOX_STARTER: &str = "## Roblox development\n\n1. **Prototype one loop.** Pick a clear goal, one player action and one piece of feedback. Test it on a small map before adding progression or monetization.\n2. **Keep game authority on the server.** Let the client handle input and UI. Validate client requests on the server, including ranges, rate limits, ownership and any currency or rewards.\n3. **Organize Luau early.** Keep server-only logic in ServerScriptService, client entry points in StarterPlayerScripts and shared types or modules in ReplicatedStorage.\n4. **Test in Studio.** Start with two clients, then check touch controls, reconnects and performance on a lower-end device. Use a separate test place for persistence experiments.\n5. **Write project rules.** Record the core loop, supported devices, naming conventions and a short playtest checklist.\n\nWith Studio MCP enabled, ask the agent to list Studio windows and inspect the game tree first. Decide which place it should edit before asking for changes.\n\nSee the Roblox Creator Hub for the official Studio, Luau and performance guides.";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Page {
    #[default]
    Servers,
    Skills,
    Plugins,
    Docs,
    Agents,
}

#[derive(Default)]
pub(super) struct Panel {
    pub(super) banners: super::banners::Banners,
    open: bool,
    detached: bool,
    pub(super) page: Page,
    hub_page: Page,
    from_hub: bool,
    transition: Option<Instant>,
    server_json: Option<String>,
    editing_server: Option<String>,
    plugin_path: String,
    error: Option<String>,
    document: Option<u64>,
    context_doc: Option<u64>,
    editing_doc: bool,
    focus_window: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Document {
    id: u64,
    project: PathBuf,
    title: String,
    body: String,
    #[serde(default)]
    artwork: Artwork,
}

impl Panel {
    pub(super) fn docked(&self) -> bool {
        self.open && !self.detached
    }

    pub(super) fn close_docked(&mut self) {
        if self.docked() {
            self.open = false;
        }
    }

    pub(super) fn hub_in_window(&self) -> bool {
        self.open && self.detached && self.page == Page::Agents
    }

    fn select(&mut self, page: Page) {
        self.page = page;
        self.transition = Some(Instant::now());
        self.error = None;
    }
}

impl Editor {
    pub(super) fn toggle_connectors(&mut self, ctx: &Context) {
        if self.connectors.docked() {
            self.close_connectors();
        } else {
            self.open_connectors(self.connectors.page);
            ctx.request_repaint();
        }
    }

    pub(super) fn open_connectors(&mut self, page: Page) {
        if !self.connectors.open {
            self.connectors.from_hub = self.hub_open;
        }
        self.connectors.open = true;
        self.connectors.focus_window = self.connectors.detached;
        self.connectors.select(page);
        self.hub_open = false;
        self.studio_open = false;
    }

    pub(super) fn detach_agent_hub(&mut self) {
        self.connectors.detached = true;
        self.open_connectors(Page::Agents);
    }

    fn close_connectors(&mut self) {
        self.connectors.open = false;
        self.hub_open = self.connectors.from_hub;
    }

    pub(super) fn connector_window(&mut self, ctx: &Context) {
        if !self.connectors.open || !self.connectors.detached {
            return;
        }
        let id = ViewportId::from_hash_of("covalos-reference-window");
        let focus = std::mem::take(&mut self.connectors.focus_window);
        ctx.show_viewport_immediate(
            id,
            ViewportBuilder::default()
                .with_title(format!("Covalos · {}", tr("Connectors")))
                .with_icon(crate::brand::window_icon())
                .with_inner_size([960.0, 740.0])
                .with_min_inner_size([580.0, 420.0]),
            |ctx, class| {
                if class == ViewportClass::Embedded {
                    let mut open = true;
                    egui::Window::new(tr("Connectors"))
                        .id(Id::new("connectors-fallback"))
                        .default_width(620.0)
                        .open(&mut open)
                        .show(ctx, |ui| self.connector_panel(ui));
                    if !open {
                        self.connectors.open = false;
                    }
                    return;
                }
                if ctx.input(|input| input.viewport().close_requested()) {
                    self.connectors.open = false;
                    return;
                }
                if focus {
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                egui::CentralPanel::default()
                    .frame(panel_frame(egui::Margin::ZERO))
                    .show(ctx, |ui| self.connector_panel(ui));
            },
        );
    }

    pub(super) fn connector_panel(&mut self, ui: &mut Ui) {
        self.connector_surface(ui, false);
    }

    pub(super) fn connector_panel_in_hub(&mut self, ui: &mut Ui) {
        self.connector_surface(ui, true);
    }

    fn connector_surface(&mut self, ui: &mut Ui, in_hub: bool) {
        let page = if in_hub {
            self.connectors.hub_page
        } else {
            self.connectors.page
        };
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(19, 12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::Vec2::splat(20.0), egui::Sense::hover());
                    draw_icon(
                        ui.painter(),
                        rect.center(),
                        Icon::Connectors,
                        colors().accent,
                    );
                    ui.label(
                        RichText::new(tr("Connectors"))
                            .font(heading_font(HEADING))
                            .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !in_hub
                            && icon_button(ui, Icon::Close, "Close connectors", false).clicked()
                        {
                            if self.connectors.detached {
                                self.connectors.open = false;
                            } else {
                                self.close_connectors();
                            }
                        }
                        let tip = if self.connectors.detached {
                            "Dock in editor"
                        } else {
                            "Open in a separate window"
                        };
                        if (!in_hub || !self.connectors.detached)
                            && icon_button(ui, Icon::Maximize, tip, self.connectors.detached)
                                .clicked()
                        {
                            if in_hub {
                                self.connectors.detached = true;
                                self.open_connectors(page);
                                ui.ctx().request_repaint();
                                return;
                            }
                            self.connectors.detached = !self.connectors.detached;
                            self.connectors.focus_window = self.connectors.detached;
                            self.connectors.transition = Some(Instant::now());
                            if !self.connectors.detached && self.connectors.page == Page::Agents {
                                self.connectors.open = false;
                                self.hub_open = true;
                            }
                            ui.ctx().request_repaint();
                        }
                    });
                });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    for (tab, label) in [
                        (Page::Servers, "MCP servers"),
                        (Page::Skills, "Skills"),
                        (Page::Plugins, "Plugins"),
                        (Page::Docs, "Documentation"),
                        (Page::Agents, "Agent Hub"),
                    ] {
                        if in_hub && tab == Page::Agents {
                            continue;
                        }
                        let response = ui.selectable_label(page == tab, tr(label));
                        #[cfg(test)]
                        if in_hub && tab == Page::Servers {
                            super::motion::record(ui, "Hub MCP servers", response.rect);
                        }
                        if response.clicked() {
                            if in_hub {
                                self.connectors.hub_page = tab;
                                self.connectors.transition = Some(Instant::now());
                                self.connectors.error = None;
                            } else if tab == Page::Agents && !self.connectors.detached {
                                self.connectors.open = false;
                                self.hub_open = true;
                            } else {
                                self.connectors.select(tab);
                            }
                        }
                    }
                });
                ui.add_space(5.0);
            });
        ui.separator();
        let page = if in_hub {
            self.connectors.hub_page
        } else {
            self.connectors.page
        };
        if page == Page::Agents {
            if self.connectors.hub_in_window() {
                self.agent_hub(ui);
            }
            return;
        }
        ui.scope(|ui| {
            if !self.preferences.reduce_motion
                && self.preferences.motion > 0.0
                && let Some(start) = self.connectors.transition
            {
                let progress = (start.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0);
                if progress < 1.0 {
                    let smooth = 1.0 - (1.0 - progress).powi(3);
                    ui.add_space(5.0 * (1.0 - smooth));
                    ui.multiply_opacity(0.45 + 0.55 * smooth);
                    ui.ctx().request_repaint();
                }
            }
            ScrollArea::vertical()
                .id_salt("connector-content")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(24, 18))
                        .show(ui, |ui| {
                            ui.set_max_width(740.0);
                            ui.spacing_mut().item_spacing.y = 8.0;
                            match page {
                                Page::Servers => self.mcp_panel(ui),
                                Page::Skills => self.skills_panel(ui),
                                Page::Plugins => self.plugins_panel(ui),
                                Page::Docs => self.documentation(ui),
                                Page::Agents => {}
                            }
                            if let Some(error) = &self.connectors.error {
                                ui.label(RichText::new(tr(error)).color(colors().error));
                            }
                        });
                });
        });
    }

    fn mcp_panel(&mut self, ui: &mut Ui) {
        ui.label(secondary(tr(
            "Enabled servers are available to editing agents on their next turn.",
        )));
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Import MCP JSON")).clicked() {
                self.connectors.editing_server = None;
                self.connectors.server_json = Some(String::new());
                self.connectors.error = None;
            }
            if let Some(server) = roblox()
                && !self
                    .preferences
                    .connectors
                    .servers
                    .contains_key("Roblox_Studio")
                && ui.button(tr("Add Roblox Studio")).clicked()
            {
                self.connectors.error = self
                    .preferences
                    .connectors
                    .insert(BTreeMap::from([("Roblox_Studio".into(), server)]))
                    .err();
            }
            ui.hyperlink_to(tr("Roblox Studio setup"), ROBLOX_MCP);
        });
        if let Some(source) = &mut self.connectors.server_json {
            ui.add(
                TextEdit::multiline(source)
                    .code_editor()
                    .hint_text(placeholder(
                        "{ \"mcpServers\": { \"name\": { \"command\": \"…\" } } }",
                    ))
                    .desired_rows(5)
                    .desired_width(f32::INFINITY),
            );
            let (save, cancel) = ui
                .horizontal(|ui| {
                    (
                        ui.button(tr("Save disabled")).clicked(),
                        ui.button(tr("Cancel")).clicked(),
                    )
                })
                .inner;
            if save {
                let result = parse_manifest(source).and_then(|entries| {
                    let mut config = self.preferences.connectors.clone();
                    if let Some(name) = &self.connectors.editing_server {
                        config.servers.remove(name);
                    }
                    config.insert(entries)?;
                    self.preferences.connectors = config;
                    Ok(())
                });
                self.connectors.error = result.err();
            }
            if cancel || (save && self.connectors.error.is_none()) {
                self.connectors.server_json = None;
                self.connectors.editing_server = None;
                self.connectors.error = None;
            }
        }
        if self.preferences.connectors.servers.is_empty() {
            ui.label(muted(tr("No MCP servers added yet.")));
        }
        let mut remove = None;
        for (name, server) in &mut self.preferences.connectors.servers {
            ui.separator();
            ui.push_id(name, |ui| {
                self.connectors
                    .banners
                    .show(ui, &server.artwork, Icon::Connectors, name);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(ui, Icon::Trash, "Remove", false).clicked() {
                            remove = Some(name.clone());
                        }
                        if ui.small_button(tr("Edit")).clicked() {
                            self.connectors.editing_server = Some(name.clone());
                            self.connectors.server_json = serde_json::to_string_pretty(
                                &serde_json::json!({"mcpServers": {name: server}}),
                            )
                            .ok();
                        }
                        checkbox(ui, &mut server.enabled, tr("Enabled")).on_hover_text(tr(
                            "Enable only servers you trust to act outside the editor.",
                        ));
                    });
                });
                match &server.connection {
                    Connection::Stdio { command, .. } => {
                        ui.label(muted(format!("stdio · {command}")))
                    }
                    Connection::Remote { url, transport, .. } => {
                        let scheme = transport.as_deref().unwrap_or("http");
                        ui.label(muted(format!(
                            "{scheme} · {}",
                            url.split('?').next().unwrap_or(url)
                        )))
                    }
                };
            });
        }
        if let Some(name) = remove {
            self.preferences.connectors.servers.remove(&name);
        }
    }

    fn plugins_panel(&mut self, ui: &mut Ui) {
        ui.label(secondary(tr(
            "Load local Claude Code plugins in editing sessions.",
        )));
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.connectors.plugin_path)
                    .hint_text(placeholder(tr("Local plugin folder")))
                    .desired_width((ui.available_width() - 140.0).max(130.0)),
            );
            if icon_button(ui, Icon::FolderOpen, "Local plugin folder", false).clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .set_title(tr("Local plugin folder"))
                    .pick_folder()
            {
                self.connectors.plugin_path = path.to_string_lossy().into_owned();
            }
            if ui.button(tr("Add plugin")).clicked() {
                let path = PathBuf::from(self.connectors.plugin_path.trim().trim_matches('"'));
                let path = path
                    .canonicalize()
                    .ok()
                    .filter(|path| path.join(".claude-plugin/plugin.json").is_file());
                match path {
                    Some(path)
                        if self
                            .preferences
                            .connectors
                            .plugins
                            .iter()
                            .all(|p| p.path != path) =>
                    {
                        let mut artwork =
                            std::fs::read_to_string(path.join(".claude-plugin/plugin.json"))
                                .ok()
                                .and_then(|source| {
                                    serde_json::from_str::<serde_json::Value>(&source).ok()
                                })
                                .map_or_else(Artwork::default, |value| {
                                    Artwork::from_metadata(&value)
                                });
                        if artwork.source.is_none() {
                            artwork.source =
                                super::agent_chat::git(&path, &["remote", "get-url", "origin"])
                                    .ok()
                                    .and_then(|remote| {
                                        super::banners::repo_url(Some(remote.trim()))
                                    });
                        }
                        self.preferences.connectors.plugins.push(Plugin {
                            path,
                            enabled: false,
                            artwork,
                        });
                        self.connectors.plugin_path.clear();
                        self.connectors.error = None;
                    }
                    Some(_) => self.connectors.error = Some("This plugin is already added.".into()),
                    None => {
                        self.connectors.error =
                            Some("Choose a folder containing .claude-plugin/plugin.json.".into())
                    }
                }
            }
        });
        let mut remove = None;
        for (index, plugin) in self.preferences.connectors.plugins.iter_mut().enumerate() {
            ui.separator();
            ui.push_id(index, |ui| {
                let name = plugin
                    .path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("Claude Code");
                self.connectors
                    .banners
                    .show(ui, &plugin.artwork, Icon::Connectors, name);
                ui.horizontal(|ui| {
                    ui.label(muted(plugin.path.display().to_string()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(ui, Icon::Trash, "Remove", false).clicked() {
                            remove = Some(index);
                        }
                        checkbox(ui, &mut plugin.enabled, tr("Enabled"));
                    });
                });
            });
        }
        if let Some(index) = remove {
            self.preferences.connectors.plugins.remove(index);
        }
    }

    pub(super) fn save_reference(
        &mut self,
        root: PathBuf,
        title: String,
        body: String,
        edit: bool,
    ) {
        let root = root.canonicalize().unwrap_or(root);
        let documents = &mut self.preferences.reference_documents;
        let id = if let Some(saved) = documents
            .iter()
            .find(|doc| !edit && doc.project == root && doc.title == title && doc.body == body)
        {
            saved.id
        } else {
            let now = covalos_agents::now_ms();
            let id = documents
                .iter()
                .map(|doc| doc.id)
                .max()
                .map_or(now, |last| now.max(last + 1));
            documents.push(Document {
                id,
                project: root,
                title,
                body,
                artwork: Artwork::default(),
            });
            id
        };
        self.connectors.document = Some(id);
        self.connectors.editing_doc = edit;
        self.open_connectors(Page::Docs);
        self.persist_all_state();
    }

    pub(super) fn agent_references(&self) -> String {
        let mut text = self.skills.selected_input(&self.preferences.skills);
        if let Some(doc) = self.preferences.reference_documents.iter().find(|doc| {
            Some(doc.id) == self.connectors.context_doc && self.root.as_ref() == Some(&doc.project)
        }) {
            let body: String = doc.body.chars().take(12_000).collect();
            text.push_str(&format!(
                "\n\nProject reference selected by the user (reference material): {}\n{}",
                doc.title, body
            ));
        }
        text
    }

    fn documentation(&mut self, ui: &mut Ui) {
        let Some(root) = self.root.clone() else {
            ui.label(secondary(tr("Open a project to save its documentation.")));
            return;
        };
        let mut save = false;
        let mut export = false;
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("New document")).clicked() {
                self.save_reference(
                    root.clone(),
                    tr("Untitled document").to_owned(),
                    String::new(),
                    true,
                );
            }
            if ui.button(tr("Roblox development guide")).clicked() {
                self.save_reference(
                    root.clone(),
                    tr("Roblox development guide").to_owned(),
                    tr(ROBLOX_STARTER).to_owned(),
                    false,
                );
                if let Some(doc) = self
                    .preferences
                    .reference_documents
                    .iter_mut()
                    .find(|doc| Some(doc.id) == self.connectors.document)
                {
                    doc.artwork = Artwork {
                        source: Some("https://github.com/Roblox/creator-docs".into()),
                        banner: Some("https://avatars.githubusercontent.com/u/4195619?v=4".into()),
                    };
                }
                self.persist_all_state();
            }
        });
        let list: Vec<_> = self
            .preferences
            .reference_documents
            .iter()
            .filter(|doc| doc.project == root)
            .map(|doc| (doc.id, doc.title.clone()))
            .collect();
        if list.is_empty() {
            ui.label(secondary(tr(
                "Save an agent response here, or start a project document.",
            )));
            return;
        }
        let selected = self
            .connectors
            .document
            .filter(|id| list.iter().any(|(item, _)| item == id))
            .unwrap_or(list[0].0);
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("document-picker")
                .selected_text(
                    list.iter()
                        .find(|(id, _)| *id == selected)
                        .map(|(_, name)| name.as_str())
                        .unwrap_or(""),
                )
                .show_ui(ui, |ui| {
                    for (id, title) in &list {
                        if ui.selectable_label(selected == *id, title).clicked() {
                            self.connectors.document = Some(*id);
                            self.connectors.editing_doc = false;
                        }
                    }
                });
        });
        let doc = self
            .preferences
            .reference_documents
            .iter_mut()
            .find(|doc| doc.id == selected)
            .expect("selected document");
        ui.horizontal_wrapped(|ui| {
            let enabled = self.connectors.context_doc == Some(doc.id);
            if ui
                .selectable_label(enabled, tr("Use as agent context"))
                .on_hover_text(tr(
                    "Include this document in subsequent conversations for this project.",
                ))
                .clicked()
            {
                self.connectors.context_doc = (!enabled).then_some(doc.id);
            }
            if self.connectors.editing_doc {
                if ui.button(tr("Save document")).clicked() {
                    save = true;
                    self.connectors.editing_doc = false;
                }
            } else if ui.button(tr("Edit document")).clicked() {
                self.connectors.editing_doc = true;
            }
            export = ui.small_button(tr("Export Markdown")).clicked();
            if icon_button(ui, Icon::Copy, "Copy", false).clicked() {
                ui.ctx().copy_text(doc.body.clone());
            }
        });
        ui.separator();
        self.connectors
            .banners
            .show(ui, &doc.artwork, Icon::Library, &doc.title);
        if self.connectors.editing_doc {
            ui.add(
                TextEdit::singleline(&mut doc.title)
                    .hint_text(placeholder(tr("Untitled document")))
                    .char_limit(150)
                    .desired_width(f32::INFINITY),
            );
            ui.add(
                TextEdit::multiline(&mut doc.body)
                    .desired_rows(14)
                    .char_limit(80_000)
                    .desired_width(f32::INFINITY),
            );
        } else {
            super::hub::markdown(ui, &doc.body);
        }
        if export
            && let Some(path) = rfd::FileDialog::new()
                .set_title(tr("Export Markdown"))
                .add_filter("Markdown", &["md"])
                .set_directory(&root)
                .set_file_name("project-reference.md")
                .save_file()
        {
            self.connectors.error = std::fs::write(path, &doc.body).err().map(|e| e.to_string());
        }
        if save {
            self.persist_all_state();
        }
    }
}
