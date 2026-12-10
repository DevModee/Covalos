//! Project notes and local tool availability in Agent Hub.

use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Write},
    ops::Range,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use covalos_acp::adapter::{LaunchSpec, resolve_executable};
use eframe::egui::{self, RichText, Ui};

use super::{
    Editor,
    agent_hub::{badge, card, small},
    theme::colors,
};

const RECENT: &str = "Últimas 3 cosas";
const RECENT_HEADINGS: &[&str] = &[RECENT, "Ãšltimas 3 cosas"];
const NEXT_HEADINGS: &[&str] = &["Próximos pasos", "PrÃ³ximos pasos"];
const RECENT_LIMIT: usize = 3;
const REFRESH_INTERVAL: Duration = Duration::from_secs(3);
const KAIRN_SITE: &str = "https://kairn.covalos.com/";

#[derive(Default)]
pub(super) struct WorkHub {
    refreshed: Option<Instant>,
    brain: Option<PathBuf>,
    projects: Vec<Project>,
    scan_error: Option<String>,
    edits: BTreeMap<PathBuf, NoteEdit>,
    services: [Option<PathBuf>; 5],
    selected_service: Option<usize>,
    kairn_error: Option<String>,
}

#[derive(Default)]
struct NoteEdit {
    draft: String,
    feedback: Option<Result<String, String>>,
}

struct Project {
    path: PathBuf,
    name: String,
    recent: Vec<String>,
    next: Vec<String>,
}

fn brain_dir() -> Option<PathBuf> {
    if let Some(path) = env::var_os("COVALOS_BRAIN_DIR").filter(|path| !path.is_empty()) {
        return Some(path.into());
    }
    let fallback = PathBuf::from(r"E:\Dev\_brain");
    fallback.is_dir().then_some(fallback)
}

fn fenced_line(fence: &mut Option<(char, usize)>, line: &str) -> bool {
    let line = line.trim_start();
    let marker = if line.starts_with('~') {
        '~'
    } else {
        char::from(96)
    };
    let count = line
        .bytes()
        .take_while(|byte| *byte == marker as u8)
        .count();
    if let Some((active, length)) = *fence {
        if marker == active && count >= length && line[count..].trim().is_empty() {
            *fence = None;
        }
        true
    } else {
        if count >= 3 {
            *fence = Some((marker, count));
        }
        count >= 3
    }
}

fn markdown_section(markdown: &str, headings: &[&str]) -> Option<Range<usize>> {
    let mut offset = 0;
    let mut start = None;
    let mut fence = None;
    for line in markdown.split_inclusive('\n') {
        let line_start = offset;
        offset += line.len();
        if fenced_line(&mut fence, line) {
            continue;
        }
        let heading = line.trim_end().trim_start_matches('\u{feff}');
        if let Some(start) = start
            && (matches!(heading, "#" | "##")
                || heading.starts_with("# ")
                || heading.starts_with("## "))
        {
            return Some(start..line_start);
        }
        if heading
            .strip_prefix("## ")
            .is_some_and(|title| headings.contains(&title.trim_end_matches('#').trim()))
        {
            start = Some(offset);
        }
    }
    start.map(|start| start..markdown.len())
}

struct Item {
    bytes: Range<usize>,
    marker: String,
    indent: usize,
    text: String,
}

fn list_items(markdown: &str) -> Vec<Item> {
    let mut items = Vec::<Item>::new();
    let mut offset = 0;
    let mut in_item = false;
    let mut fence = None;
    for line in markdown.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let content = line.trim_start();
        let fenced = fenced_line(&mut fence, line);
        if content.is_empty() {
            continue;
        }
        let indent = line.len() - content.len();
        if in_item
            && let Some(item) = items.last_mut()
            && indent >= item.indent
        {
            item.bytes.end = offset;
            item.text.push('\n');
            item.text.push_str(content.trim_end());
            continue;
        }
        in_item = false;
        if fenced {
            continue;
        }
        let content = content.trim_end();
        let (marker, text) = content.split_once([' ', '\t']).unwrap_or((content, ""));
        let ordered = marker.strip_suffix(['.', ')']).is_some_and(|digits| {
            !digits.is_empty() && digits.len() <= 9 && digits.bytes().all(|b| b.is_ascii_digit())
        });
        if indent <= 3 && (matches!(marker, "-" | "+" | "*") || ordered) {
            let text = text.trim();
            items.push(Item {
                bytes: start..offset,
                marker: marker.to_owned(),
                indent: indent + marker.len() + 1,
                text: text.to_owned(),
            });
            in_item = true;
        }
    }
    items
}

fn section_items(markdown: &str, headings: &[&str]) -> Vec<Item> {
    markdown_section(markdown, headings)
        .map(|range| list_items(&markdown[range]))
        .unwrap_or_default()
}

impl Project {
    fn parse(path: PathBuf, markdown: &str) -> Self {
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let recent = section_items(markdown, RECENT_HEADINGS)
            .into_iter()
            .take(RECENT_LIMIT)
            .map(|item| item.text)
            .collect();
        let next = section_items(markdown, NEXT_HEADINGS)
            .into_iter()
            .map(|item| item.text)
            .collect();
        Self {
            path,
            name,
            recent,
            next,
        }
    }
}

fn scan_projects(dir: &Path) -> io::Result<(Vec<Project>, Option<String>)> {
    let mut projects = Vec::new();
    let mut errors = 0;
    for entry in fs::read_dir(dir)? {
        let Ok(entry) = entry else {
            errors += 1;
            continue;
        };
        let name = entry.file_name();
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
            || ["reglas.md", "prompts.md"]
                .iter()
                .any(|ignored| name.eq_ignore_ascii_case(ignored))
        {
            continue;
        }
        match entry.file_type() {
            Ok(kind) if kind.is_file() => match fs::read_to_string(&path) {
                Ok(markdown) => projects.push(Project::parse(path, &markdown)),
                Err(_) => errors += 1,
            },
            Ok(_) => {}
            Err(_) => errors += 1,
        }
    }
    projects.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.name.cmp(&b.name))
    });
    Ok((
        projects,
        (errors > 0).then(|| format!("Could not read {errors} project notes.")),
    ))
}

fn append_brain_item(path: &Path, item: &str) -> io::Result<()> {
    let item = item.trim();
    if item.is_empty() || item.contains(['\r', '\n']) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Enter one line of text",
        ));
    }

    let original = fs::read_to_string(path)?;
    let mut markdown = original.clone();
    let newline = if markdown.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    if let Some(section) = markdown_section(&markdown, RECENT_HEADINGS) {
        let items = list_items(&markdown[section.clone()]);
        let (offset, marker) = items.last().map_or_else(
            || (section.start, "-".to_owned()),
            |last| (section.start + last.bytes.end, next_marker(&last.marker)),
        );
        let prefix = if markdown[..offset].ends_with('\n') {
            ""
        } else {
            newline
        };
        markdown.insert_str(offset, &format!("{prefix}{marker} {item}{newline}"));
        let discard = (items.len() + 1).saturating_sub(RECENT_LIMIT);
        for old in items[..discard].iter().rev() {
            markdown.replace_range(
                section.start + old.bytes.start..section.start + old.bytes.end,
                "",
            );
        }
    } else {
        if !markdown.is_empty() {
            if !markdown.ends_with('\n') {
                markdown.push_str(newline);
            }
            markdown.push_str(newline);
        }
        markdown.push_str(&format!("## {RECENT}{newline}- {item}{newline}"));
    }

    let parent = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.as_file()
        .set_permissions(fs::metadata(path)?.permissions())?;
    temp.write_all(markdown.as_bytes())?;
    temp.as_file().sync_all()?;
    if fs::read_to_string(path)? != original {
        return Err(io::Error::other(
            "The project note changed. Retry to save the latest version.",
        ));
    }
    temp.persist(path)?;
    Ok(())
}

fn next_marker(marker: &str) -> String {
    if let Some(digits) = marker.strip_suffix(['.', ')']) {
        let number = digits.parse::<u32>().unwrap_or_default() + 1;
        let delimiter = &marker[digits.len()..];
        format!("{}{delimiter}", number % 1_000_000_000)
    } else {
        marker.to_owned()
    }
}

fn detect_kairn() -> Option<PathBuf> {
    resolve_executable("kairn").ok().or_else(|| {
        let root = Path::new(r"E:\Dev\AEROS\kairn");
        if !root.is_dir() {
            return None;
        }
        ["", "bin", "target/release", "target/debug"]
            .into_iter()
            .flat_map(|dir| ["kairn.exe", "kairn"].map(move |name| root.join(dir).join(name)))
            .find_map(|path| resolve_executable(path).ok())
    })
}

fn open_kairn(path: &Path) -> io::Result<()> {
    let mut child = Command::new(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

impl WorkHub {
    fn refresh(&mut self) {
        self.refreshed = Some(Instant::now());
        self.brain = brain_dir();
        (self.projects, self.scan_error) = match self.brain.as_deref().map(scan_projects) {
            Some(Ok(result)) => result,
            Some(Err(error)) => (Vec::new(), Some(format!("Could not scan _brain: {error}"))),
            None => (Vec::new(), None),
        };
        self.services = [
            resolve_executable("git").ok(),
            resolve_executable("gh").ok(),
            resolve_executable("docker").ok(),
            LaunchSpec::devin().ok().map(|spec| spec.program),
            detect_kairn(),
        ];
    }

    fn services_strip(&mut self, ui: &mut Ui) {
        card(ui, |ui| {
            ui.label(RichText::new("Connected Services").strong());
            ui.horizontal_wrapped(|ui| {
                for (index, (name, path)) in ["Git", "GitHub gh", "Docker", "Devin ACP", "Kairn"]
                    .into_iter()
                    .zip(&self.services)
                    .enumerate()
                {
                    let selected = self.selected_service == Some(index);
                    let (dot, color) = if path.is_some() {
                        ("●", colors().success)
                    } else {
                        ("○", colors().muted)
                    };
                    let text = RichText::new(format!("{dot} {name}")).small().color(color);
                    let status = if path.is_some() {
                        "Executable found"
                    } else {
                        "Executable missing"
                    };
                    if ui
                        .selectable_label(selected, text)
                        .on_hover_text(status)
                        .clicked()
                    {
                        self.selected_service = (!selected).then_some(index);
                    }
                }
            });
            if let Some(index) = self.selected_service {
                let detail = self.services[index].as_ref().map_or_else(
                    || "Executable missing".into(),
                    |path| path.display().to_string(),
                );
                ui.label(small(detail));
            }
        });

        card(ui, |ui| {
            ui.label(RichText::new("Kairn Suite").strong());
            if let Some(path) = &self.services[4] {
                if ui.button("Open Kairn").clicked() {
                    self.kairn_error = open_kairn(path).err().map(|error| error.to_string());
                }
            } else if ui.button("Install Kairn (kairn.covalos.com)").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(KAIRN_SITE));
            }
            if let Some(error) = &self.kairn_error {
                ui.colored_label(colors().error, error);
            }
        });
    }
}

impl Editor {
    pub(super) fn work_hub_panel(&mut self, ui: &mut Ui) {
        let hub = &mut self.work_hub;
        if hub
            .refreshed
            .is_none_or(|time| time.elapsed() >= REFRESH_INTERVAL)
        {
            hub.refresh();
        }
        ui.ctx().request_repaint_after(REFRESH_INTERVAL);
        hub.services_strip(ui);

        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Project notes").strong());
            if ui.small_button("Refresh").clicked() {
                hub.refresh();
            }
        });
        if let Some(dir) = &hub.brain {
            ui.label(small(dir.display().to_string()));
        }
        if let Some(error) = &hub.scan_error {
            ui.colored_label(colors().warning, error);
        } else if hub.projects.is_empty() {
            ui.label(small(if hub.brain.is_some() {
                "No project Markdown files found."
            } else {
                "Set COVALOS_BRAIN_DIR to your project notes folder."
            }));
        }

        let mut dispatch = None;
        for project in &mut hub.projects {
            let edit = hub.edits.entry(project.path.clone()).or_default();
            if project_card(
                ui,
                project,
                edit,
                self.root.as_deref(),
                self.preferences.reduce_motion,
            ) {
                dispatch = Some((project.path.clone(), project.name.clone()));
            }
        }
        if let Some((path, name)) = dispatch {
            let slug: String = name
                .bytes()
                .take(40)
                .map(|byte| match byte.to_ascii_lowercase() {
                    byte @ (b'a'..=b'z' | b'0'..=b'9') => char::from(byte),
                    _ => '-',
                })
                .collect();
            let slug = format!("brain-{slug}-{}", covalos_agents::now_ms());
            let result = self
                .assign_lateral(&slug)
                .map(|id| format!("Assigned lateral slot #{id}."));
            self.work_hub.edits.entry(path).or_default().feedback = Some(result);
        }
    }
}

fn project_card(
    ui: &mut Ui,
    project: &mut Project,
    edit: &mut NoteEdit,
    workspace: Option<&Path>,
    reduce_motion: bool,
) -> bool {
    let mut dispatch = false;
    ui.push_id(egui::Id::new(&project.path), |ui| {
        let frame = egui::Frame::new()
            .fill(colors().elevated)
            .stroke(egui::Stroke::new(1.0_f32, colors().border))
            .corner_radius(8)
            .inner_margin(egui::Margin::same(8));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            let heading = egui::CollapsingHeader::new(RichText::new(&project.name).strong())
                .id_salt("project-note");
            let open = heading.show(ui, |ui| {
                project_items(ui, RECENT, &project.recent);
                project_items(ui, NEXT_HEADINGS[0], &project.next);
                ui.add(
                    egui::TextEdit::singleline(&mut edit.draft)
                        .hint_text("Add a quick note")
                        .desired_width(f32::INFINITY),
                );
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            !edit.draft.trim().is_empty(),
                            egui::Button::new("Save note").small(),
                        )
                        .clicked()
                    {
                        edit.feedback = Some(match append_brain_item(&project.path, &edit.draft) {
                            Ok(()) => {
                                edit.draft.clear();
                                if let Ok(markdown) = fs::read_to_string(&project.path) {
                                    *project = Project::parse(project.path.clone(), &markdown);
                                }
                                Ok("Note added.".into())
                            }
                            Err(error) => Err(format!("Could not save note: {error}")),
                        });
                    }
                    let tooltip = workspace.map_or_else(
                        || "Open a Git workspace to assign a lateral slot.".into(),
                        |path| format!("Create a worktree from HEAD in {}", path.display()),
                    );
                    dispatch = ui
                        .add_enabled(
                            workspace.is_some(),
                            egui::Button::new("Dispatch Lateral").small(),
                        )
                        .on_hover_text(tooltip.as_str())
                        .on_disabled_hover_text(tooltip)
                        .clicked();
                });
                if let Some(result) = &edit.feedback {
                    match result {
                        Ok(text) => ui.colored_label(colors().success, text),
                        Err(text) => ui.colored_label(colors().error, text),
                    };
                }
            });
            let (status, color) = if project.next.is_empty() {
                ("No next steps", colors().muted)
            } else {
                ("Next steps", colors().accent)
            };
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 14.0), egui::Sense::hover());
                if ui.is_rect_visible(dot) {
                    let mut radius = 2.3;
                    if !reduce_motion && !project.next.is_empty() {
                        let time = ui.input(|i| i.time);
                        radius += ((time * 3.0).sin() as f32 + 1.0) * 0.5;
                        ui.ctx().request_repaint_after(Duration::from_millis(100));
                    }
                    ui.painter().circle_filled(dot.center(), radius, color);
                }
                badge(ui, status, color);
            });
            open.header_response
                .on_hover_text(project.path.display().to_string());
        });
        ui.add_space(5.0);
    });
    dispatch
}

fn project_items(ui: &mut Ui, title: &str, items: &[String]) {
    if !items.is_empty() {
        ui.label(RichText::new(title).small().strong());
        for item in items {
            ui.label(format!("• {item}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_project_notes_and_excludes_other_sections() {
        let markdown = "# Project\n\n## Decisions\n- Ignore this\n\
                        ~~~markdown\n## Últimas 3 cosas\n- Ignore the example\n~~~\n\
                        ## Ãšltimas 3 cosas\n1. One\n   Continuation\n2. Two\n3. Three\n4. Four\n\
                        ## PrÃ³ximos pasos\n- Plan\n* Review\n## Other\n- Ignore this too\n";
        let project = Project::parse(PathBuf::from("my-project.md"), markdown);
        assert_eq!(project.name, "my-project");
        assert_eq!(project.recent, ["One\nContinuation", "Two", "Three"]);
        assert_eq!(project.next, ["Plan", "Review"]);
    }

    #[test]
    fn append_caps_recent_items_and_preserves_the_next_section() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("project.md");
        let next =
            "\r\n## Próximos pasos\r\n- Keep this task\r\n\r\n## Details\r\nKeep this too.\r\n";
        fs::write(
            &path,
            format!(
                "# Project\r\n\r\n## Últimas 3 cosas\r\n1. Oldest\r\n   - Old subtask\r\n2. Older\r\n3. Previous\r\n4. Latest{next}"
            ),
        )?;
        append_brain_item(&path, "New note")?;
        append_brain_item(&path, "Another new note")?;

        let markdown = fs::read_to_string(&path)?;
        assert_eq!(
            markdown,
            format!(
                "# Project\r\n\r\n## Últimas 3 cosas\r\n4. Latest\r\n5. New note\r\n6. Another new note\r\n{}",
                next.trim_start_matches("\r\n")
            ),
        );
        let project = Project::parse(path, &markdown);
        assert_eq!(project.recent, ["Latest", "New note", "Another new note"]);
        assert_eq!(project.next, ["Keep this task"]);
        Ok(())
    }
}
