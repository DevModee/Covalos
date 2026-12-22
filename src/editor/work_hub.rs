//! Morning Work Hub: briefing hero, local tool availability, installed Aeros
//! skills and `_brain` project notes inside Agent Hub.

use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Write},
    ops::Range,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use covalos_acp::{
    adapter::{LaunchSpec, resolve_executable},
    handoff::pack_handoff,
};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Frame, Margin, Pos2, Rect, RichText, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2, vec2,
};

use super::{
    Editor, Pending,
    agent_hub::{badge, card, label, small, support},
    motion,
    theme::*,
};

const RECENT: &str = "Últimas 3 cosas";
const RECENT_HEADINGS: &[&str] = &[RECENT, "Ãšltimas 3 cosas"];
const NEXT_HEADINGS: &[&str] = &["Próximos pasos", "PrÃ³ximos pasos"];
const RECENT_LIMIT: usize = 3;
const REFRESH_INTERVAL: Duration = Duration::from_secs(30);
const KAIRN_SITE: &str = "https://kairn.covalos.com/";
const ACADEMY_SITE: &str = "https://academy.covalos.com/";
const KAIRN_INDEX: usize = 5;
const SLUG_LIMIT: usize = 36;

#[derive(Clone, Copy)]
enum ServiceGlyph {
    Branch,
    Octocat,
    Stack,
    HexMark,
    Prompt,
    Gem,
    Cap,
}

const SERVICES: [(&str, ServiceGlyph); 6] = [
    ("Git", ServiceGlyph::Branch),
    ("GitHub gh", ServiceGlyph::Octocat),
    ("Docker", ServiceGlyph::Stack),
    ("Devin ACP", ServiceGlyph::HexMark),
    ("Codex CLI", ServiceGlyph::Prompt),
    ("Kairn Desktop", ServiceGlyph::Gem),
];

#[derive(Default)]
pub(super) struct WorkHub {
    refreshed: Option<Instant>,
    refreshing: bool,
    pending_refresh: Option<std::sync::mpsc::Receiver<RefreshResult>>,
    brain: Option<PathBuf>,
    projects: Vec<Project>,
    scan_error: Option<String>,
    edits: BTreeMap<PathBuf, NoteEdit>,
    services: [Option<PathBuf>; 6],
    selected_service: Option<usize>,
    academy: Option<PathBuf>,
    launch_error: Option<String>,
    skills: Vec<AerosSkill>,
    selected_skill: Option<usize>,
    query: String,
    filter: NoteFilter,
}

struct RefreshResult {
    brain: Option<PathBuf>,
    projects: Vec<Project>,
    scan_error: Option<String>,
    services: [Option<PathBuf>; 6],
    academy: Option<PathBuf>,
    skills: Vec<AerosSkill>,
}

#[derive(Default)]
struct NoteEdit {
    draft: String,
    task: String,
    feedback: Option<Result<String, String>>,
}

struct Project {
    path: PathBuf,
    name: String,
    recent: Vec<String>,
    next: Vec<String>,
    workspace: Option<PathBuf>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum NoteFilter {
    #[default]
    All,
    WithNextSteps,
}

struct AerosSkill {
    dir: PathBuf,
    name: String,
    description: String,
}

struct Briefing {
    projects: usize,
    open_steps: usize,
    slots_active: usize,
    slots_total: usize,
    tools: usize,
    tools_total: usize,
}

enum CardAction {
    Dispatch,
    OpenNote,
    OpenWorkspace,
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
        let workspace = resolve_workspace(markdown);
        Self {
            path,
            name,
            recent,
            next,
            workspace,
        }
    }

    /// Matches the filter pill and a case-insensitive search across the note
    /// name, recent entries, next steps and the detected workspace path.
    fn matches(&self, filter: NoteFilter, query: &str) -> bool {
        if filter == NoteFilter::WithNextSteps && self.next.is_empty() {
            return false;
        }
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return true;
        }
        let found = |text: &str| text.to_lowercase().contains(&needle);
        found(&self.name)
            || self.recent.iter().any(|item| found(item))
            || self.next.iter().any(|item| found(item))
            || self
                .workspace
                .as_ref()
                .is_some_and(|dir| found(&dir.display().to_string()))
    }
}

/// Local drive-letter paths (`E:\Dev\...`) mentioned in a project note, in order
/// of appearance. Fenced code blocks are skipped so examples never resolve.
fn workspace_candidates(markdown: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut fence = None;
    for line in markdown.lines() {
        if fenced_line(&mut fence, line) {
            continue;
        }
        let bytes = line.as_bytes();
        for (index, _) in line.match_indices(':') {
            if index < 1
                || index + 2 > bytes.len()
                || !bytes[index - 1].is_ascii_alphabetic()
                || !matches!(bytes[index + 1], b'\\' | b'/')
            {
                continue;
            }
            // The drive letter must open a new token, not sit inside a word.
            if index >= 2 && !bytes[index - 2].is_ascii_whitespace() {
                let boundary = bytes[index - 2];
                if !matches!(boundary, b'(' | b'[' | b'{' | b'"' | b'\'' | b'`' | b'<') {
                    continue;
                }
            }
            let rest = &line[index - 1..];
            let end = rest
                .find(|ch: char| {
                    ch.is_whitespace() || matches!(ch, '"' | '\'' | '<' | '>' | '|' | '*' | '`')
                })
                .unwrap_or(rest.len());
            let candidate = rest[..end].trim_end_matches(|ch| {
                matches!(ch, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}')
            });
            if !candidate.is_empty() {
                found.push(PathBuf::from(candidate));
            }
        }
    }
    found
}

/// First local directory referenced by the note that exists on this machine.
fn resolve_workspace(markdown: &str) -> Option<PathBuf> {
    workspace_candidates(markdown)
        .into_iter()
        .find(|path| path.is_dir())
}

/// ACP handoff brief for a dispatched lateral: project name, the task line and
/// the open next steps packed into the 48 KB handoff envelope.
fn dispatch_brief(name: &str, task: &str, next: &[String]) -> String {
    let mut brief = format!("Project: {name}\n");
    if task.is_empty() {
        brief.push_str("Task: continue the open next steps.\n");
    } else {
        brief.push_str(&format!("Task: {task}\n"));
    }
    if !next.is_empty() {
        brief.push_str("Open next steps:\n");
        for step in next.iter().take(6) {
            brief.push_str(&format!("- {step}\n"));
        }
    }
    pack_handoff(&brief, &[])
}

/// Lowercase ASCII slug for a worktree branch: alnum runs joined by dashes.
fn slugify(text: &str) -> String {
    let mut slug = String::with_capacity(SLUG_LIMIT);
    for ch in text.trim().chars() {
        let ch = if ch.is_ascii_alphanumeric() {
            ch.to_ascii_lowercase()
        } else {
            '-'
        };
        if ch == '-' && (slug.is_empty() || slug.ends_with('-')) {
            continue;
        }
        if slug.len() >= SLUG_LIMIT {
            break;
        }
        slug.push(ch);
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    slug
}

/// Worktree slug for a quick dispatch: the task text when given, otherwise the
/// project name; `None` when both produce nothing usable.
fn task_slug(task: &str, fallback: &str) -> Option<String> {
    let base = if task.trim().is_empty() {
        fallback
    } else {
        task
    };
    let slug = slugify(base);
    (!slug.is_empty()).then_some(slug)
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
        let keep = RECENT_LIMIT.saturating_sub(1);
        for old in items.iter().skip(keep).rev() {
            markdown.replace_range(
                section.start + old.bytes.start..section.start + old.bytes.end,
                "",
            );
        }
        let kept = &items[..items.len().min(keep)];
        let ordered_delimiter = kept.first().and_then(|first| {
            first
                .marker
                .strip_suffix(['.', ')'])
                .map(|digits| &first.marker[digits.len()..])
        });
        if let Some(delimiter) = ordered_delimiter {
            for (index, kept_item) in kept.iter().enumerate().rev() {
                let line_start = section.start + kept_item.bytes.start;
                let ws = markdown[line_start..]
                    .bytes()
                    .take_while(|byte| *byte == b' ' || *byte == b'\t')
                    .count();
                let marker_start = line_start + ws;
                let digits_len = kept_item.marker.len().saturating_sub(delimiter.len());
                markdown.replace_range(
                    marker_start..marker_start + digits_len,
                    &(index + 2).to_string(),
                );
            }
        }
        let (offset, marker) = kept.first().map_or_else(
            || (section.start, "-".to_owned()),
            |first| {
                let marker = ordered_delimiter
                    .map_or_else(|| first.marker.clone(), |delim| format!("1{delim}"));
                (section.start + first.bytes.start, marker)
            },
        );
        let prefix = if markdown[..offset].ends_with('\n') {
            ""
        } else {
            newline
        };
        markdown.insert_str(offset, &format!("{prefix}{marker} {item}{newline}"));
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

fn home_dir() -> Option<PathBuf> {
    env::var_os("USERPROFILE")
        .or_else(|| env::var_os("HOME"))
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
}

fn skills_dir() -> Option<PathBuf> {
    Some(home_dir()?.join(".gemini").join("config").join("skills"))
}

/// Reads `name:` and `description:` from the YAML frontmatter of a SKILL.md.
fn skill_frontmatter(markdown: &str) -> (Option<String>, Option<String>) {
    let mut lines = markdown.lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return (None, None);
    }
    let (mut name, mut description) = (None, None);
    for line in lines.by_ref() {
        if matches!(line.trim(), "---" | "...") {
            break;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim().trim_matches(['"', '\'']);
        match key.trim() {
            "name" if !value.is_empty() => name = Some(value.to_owned()),
            "description" if !value.is_empty() => description = Some(value.to_owned()),
            _ => {}
        }
    }
    (name, description)
}

/// Lists `aeros-*` directories under the skills root that contain a SKILL.md.
fn scan_skills(dir: &Path) -> Vec<AerosSkill> {
    let mut skills = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return skills;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let file_name = entry.file_name();
        let Some(dir_name) = file_name.to_str() else {
            continue;
        };
        if !dir_name.starts_with("aeros-") {
            continue;
        }
        let Ok(markdown) = fs::read_to_string(path.join("SKILL.md")) else {
            continue;
        };
        let (name, description) = skill_frontmatter(&markdown);
        skills.push(AerosSkill {
            dir: path,
            name: name.unwrap_or_else(|| dir_name.to_owned()),
            description: description.unwrap_or_default(),
        });
    }
    skills.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.name.cmp(&b.name))
    });
    skills
}

/// First `name` (or `name.exe`) found inside any of the given directories.
fn detect_in_dirs(name: &str, dirs: &[&Path]) -> Option<PathBuf> {
    for dir in dirs {
        for file in [format!("{name}.exe"), name.to_owned()] {
            let path = dir.join(&file);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}

fn detect_kairn() -> Option<PathBuf> {
    detect_in_dirs(
        "kairn",
        &[
            Path::new(r"E:\Dev\AEROS\kairn\bin"),
            Path::new(r"E:\Dev\AEROS\kairn\target\release"),
            Path::new(r"E:\Dev\AEROS\kairn\target\debug"),
            Path::new(r"E:\Dev\AEROS\kairn"),
        ],
    )
    .or_else(|| resolve_executable("kairn").ok())
}

fn detect_academy() -> Option<PathBuf> {
    detect_in_dirs(
        "covalos-academy",
        &[
            Path::new(r"F:\Dev\covalos-wt\target-academy-desktop\release"),
            Path::new(r"E:\Dev\AEROS\CovalosAcademy\bin"),
        ],
    )
    .or_else(|| resolve_executable("covalos-academy").ok())
}

fn launch_detached(path: &Path) -> io::Result<()> {
    let mut command = Command::new(path);
    crate::process::configure(&mut command);
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn today_caption() -> String {
    const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    time::OffsetDateTime::now_local().map_or_else(
        |_| "Today".to_owned(),
        |date| {
            format!(
                "{}, {} {}",
                WEEKDAYS[date.weekday().number_days_from_sunday() as usize],
                MONTHS[u8::from(date.month()) as usize - 1],
                date.day()
            )
        },
    )
}

/// Brand emblem: layered rings with a diamond core, drawn by the painter.
fn paint_emblem(painter: &egui::Painter, rect: Rect) {
    let palette = colors();
    let center = rect.center();
    let radius = rect.width().min(rect.height()) * 0.5;
    painter.circle_filled(center, radius, palette.accent.gamma_multiply(0.10));
    painter.circle_stroke(center, radius * 0.88, Stroke::new(1.5_f32, palette.accent));
    painter.circle_stroke(
        center,
        radius * 0.6,
        Stroke::new(1.0_f32, palette.accent.gamma_multiply(0.45)),
    );
    let d = radius * 0.44;
    painter.add(Shape::convex_polygon(
        vec![
            center + vec2(0.0, -d),
            center + vec2(d, 0.0),
            center + vec2(0.0, d),
            center + vec2(-d, 0.0),
        ],
        palette.accent,
        Stroke::NONE,
    ));
    painter.circle_filled(center, radius * 0.12, palette.canvas);
}

/// Pulsing status dot with an expanding halo. Fully static under Reduced Motion.
fn status_pulse(ui: &mut Ui, color: Color32, reduce_motion: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
    let painter = ui.painter_at(rect);
    let mut radius = 3.4;
    let mut alpha = 0.9;
    if !reduce_motion {
        let time = ui.input(|input| input.time);
        let wave = ((time * 2.2).sin() as f32 + 1.0) * 0.5;
        radius += wave * 1.3;
        alpha = 0.6 + wave * 0.4;
        let ring = ((time * 2.2).cos() as f32 + 1.0) * 0.5;
        painter.circle_stroke(
            rect.center(),
            3.6 + ring * 4.4,
            Stroke::new(1.0_f32, color.gamma_multiply(0.5 * (1.0 - ring))),
        );
        ui.ctx().request_repaint_after(Duration::from_millis(60));
    }
    painter.circle_filled(rect.center(), radius, color.gamma_multiply(alpha));
}

/// Vertical accent stripe along a card's left edge, painted post-layout.
fn accent_stripe(ui: &mut Ui, rect: Rect, color: Color32) {
    let stripe = Rect::from_min_max(
        egui::pos2(rect.left() + 1.5, rect.top() + 10.0),
        egui::pos2(rect.left() + 4.5, rect.bottom() - 10.0),
    );
    ui.painter_at(rect).rect_filled(stripe, 2, color);
}

fn paint_gem(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32) {
    let top = center + vec2(0.0, -radius);
    let right = center + vec2(radius, 0.0);
    let bottom = center + vec2(0.0, radius);
    let left = center + vec2(-radius, 0.0);
    painter.add(Shape::convex_polygon(
        vec![top, right, bottom, left],
        color.gamma_multiply(0.18),
        Stroke::new(1.2_f32, color),
    ));
    painter.line_segment(
        [left, right],
        Stroke::new(0.8_f32, color.gamma_multiply(0.7)),
    );
}

/// Per-service vector badge drawn by the painter, no text glyphs involved.
fn paint_service_glyph(painter: &egui::Painter, rect: Rect, glyph: ServiceGlyph, color: Color32) {
    let center = rect.center();
    let s = rect.width().min(rect.height()) * 0.5;
    let stroke = Stroke::new(1.3_f32, color);
    match glyph {
        ServiceGlyph::Branch => {
            let top = center + vec2(-s * 0.35, -s * 0.72);
            let bottom = center + vec2(-s * 0.35, s * 0.72);
            let fork = center + vec2(s * 0.55, -s * 0.25);
            let join = center + vec2(-s * 0.35, s * 0.08);
            painter.line_segment([top, bottom], stroke);
            painter.line_segment([fork, join], stroke);
            for node in [top, bottom, fork] {
                painter.circle_filled(node, s * 0.22, color);
            }
        }
        ServiceGlyph::Octocat => {
            let head = center + vec2(0.0, s * 0.12);
            let r = s * 0.6;
            for side in [-1.0_f32, 1.0] {
                let tip = head + vec2(side * r * 0.72, -r * 1.05);
                let inner = head + vec2(side * r * 0.28, -r * 0.42);
                let outer = head + vec2(side * r * 1.0, -r * 0.34);
                painter.add(Shape::convex_polygon(
                    vec![tip, inner, outer],
                    color,
                    Stroke::NONE,
                ));
            }
            painter.circle_filled(head, r, color);
        }
        ServiceGlyph::Stack => {
            let box_size = s * 0.4;
            let gap = s * 0.14;
            for (col, row) in [(0, 0), (1, 0), (2, 0), (0, 1), (1, 1)] {
                let x = center.x - s * 0.74 + col as f32 * (box_size + gap);
                let y = center.y - s * 0.7 + row as f32 * (box_size + gap);
                painter.rect_filled(
                    Rect::from_min_size(egui::pos2(x, y), Vec2::splat(box_size)),
                    1,
                    color,
                );
            }
            painter.add(Shape::line(
                vec![
                    center + vec2(-s * 0.82, s * 0.28),
                    center + vec2(-s * 0.52, s * 0.72),
                    center + vec2(s * 0.52, s * 0.72),
                    center + vec2(s * 0.82, s * 0.28),
                ],
                stroke,
            ));
        }
        ServiceGlyph::HexMark => {
            let points: Vec<Pos2> = (0..6)
                .map(|index| {
                    let angle =
                        std::f32::consts::FRAC_PI_6 + index as f32 * std::f32::consts::FRAC_PI_3;
                    center + vec2(angle.cos(), angle.sin()) * s * 0.78
                })
                .collect();
            painter.add(Shape::convex_polygon(
                points,
                color.gamma_multiply(0.12),
                stroke,
            ));
            painter.circle_filled(center, s * 0.16, color);
        }
        ServiceGlyph::Prompt => {
            let window = Rect::from_center_size(center, vec2(s * 1.5, s * 1.16));
            painter.rect_stroke(window, 2, stroke, StrokeKind::Inside);
            let chevron = s * 0.16;
            painter.add(Shape::line(
                vec![
                    window.min + vec2(window.width() * 0.2, window.height() * 0.28),
                    window.min + vec2(window.width() * 0.2 + chevron, window.height() * 0.5),
                    window.min + vec2(window.width() * 0.2, window.height() * 0.72),
                ],
                stroke,
            ));
            painter.line_segment(
                [
                    window.min + vec2(window.width() * 0.56, window.height() * 0.7),
                    window.min + vec2(window.width() * 0.84, window.height() * 0.7),
                ],
                stroke,
            );
        }
        ServiceGlyph::Gem => paint_gem(painter, center, s * 0.72, color),
        ServiceGlyph::Cap => {
            let top = center + vec2(0.0, -s * 0.55);
            let right = center + vec2(s * 0.9, -s * 0.12);
            let bottom = center + vec2(0.0, s * 0.3);
            let left = center + vec2(-s * 0.9, -s * 0.12);
            painter.add(Shape::convex_polygon(
                vec![top, right, bottom, left],
                color.gamma_multiply(0.16),
                stroke,
            ));
            painter.add(Shape::line(
                vec![
                    center + vec2(-s * 0.4, s * 0.32),
                    center + vec2(-s * 0.4, s * 0.62),
                    center + vec2(s * 0.4, s * 0.62),
                    center + vec2(s * 0.4, s * 0.32),
                ],
                stroke,
            ));
            let tassel = right + vec2(0.0, s * 0.55);
            painter.line_segment([right, tassel], stroke);
            painter.circle_filled(tassel, s * 0.1, color);
        }
    }
}

/// Clickable service tile: painted tile chrome, vector glyph and two text rows.
fn service_tile(
    ui: &mut Ui,
    name: &str,
    glyph: ServiceGlyph,
    ready: bool,
    selected: bool,
) -> egui::Response {
    let palette = colors();
    let (rect, response) = ui.allocate_exact_size(vec2(96.0, 66.0), Sense::click());
    let accent = if ready {
        palette.success
    } else {
        palette.muted
    };
    let hover = motion::state(
        ui,
        response.id.with("tile-hover"),
        response.hovered(),
        motion::HOVER,
    );
    let lift = hover.max(if selected { 1.0 } else { 0.0 });
    let painter = ui.painter_at(rect);
    let tile = rect.shrink(1.5);
    painter.rect_filled(
        tile,
        10,
        motion::blend(
            palette.elevated.gamma_multiply(0.45),
            accent.gamma_multiply(0.14),
            lift,
        ),
    );
    painter.rect_stroke(
        tile,
        10,
        Stroke::new(
            1.0_f32,
            motion::blend(palette.border, accent, 0.15 + 0.55 * lift),
        ),
        StrokeKind::Inside,
    );
    paint_service_glyph(
        &painter,
        Rect::from_center_size(
            egui::pos2(tile.center().x, tile.top() + 17.0),
            vec2(21.0, 21.0),
        ),
        glyph,
        accent,
    );
    painter.text(
        egui::pos2(tile.center().x, tile.bottom() - 21.0),
        Align2::CENTER_CENTER,
        name,
        FontId::proportional(10.5),
        motion::blend(palette.secondary, palette.text, lift * 0.6),
    );
    painter.text(
        egui::pos2(tile.center().x, tile.bottom() - 8.5),
        Align2::CENTER_CENTER,
        if ready { "READY" } else { "MISSING" },
        FontId::proportional(8.5),
        accent.gamma_multiply(0.9),
    );
    response
        .on_hover_text(if ready {
            "Click to inspect the executable"
        } else {
            "Executable not found"
        })
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// Wide ecosystem tile: vector glyph, app name and a launch-or-get affordance.
fn ecosystem_tile(
    ui: &mut Ui,
    name: &str,
    glyph: ServiceGlyph,
    detected: Option<&Path>,
    site: &str,
) -> egui::Response {
    let palette = colors();
    let (rect, response) = ui.allocate_exact_size(vec2(196.0, 62.0), Sense::click());
    let ready = detected.is_some();
    let accent = if ready {
        palette.success
    } else {
        palette.muted
    };
    let hover = motion::state(
        ui,
        response.id.with("eco-hover"),
        response.hovered(),
        motion::HOVER,
    );
    let painter = ui.painter_at(rect);
    let tile = rect.shrink(1.5);
    painter.rect_filled(
        tile,
        10,
        motion::blend(
            palette.elevated.gamma_multiply(0.45),
            accent.gamma_multiply(0.14),
            hover,
        ),
    );
    painter.rect_stroke(
        tile,
        10,
        Stroke::new(
            1.0_f32,
            motion::blend(palette.border, accent, 0.15 + 0.55 * hover),
        ),
        StrokeKind::Inside,
    );
    paint_service_glyph(
        &painter,
        Rect::from_center_size(
            egui::pos2(tile.left() + 26.0, tile.center().y),
            vec2(24.0, 24.0),
        ),
        glyph,
        accent,
    );
    painter.text(
        egui::pos2(tile.left() + 46.0, tile.top() + 21.0),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(11.5),
        motion::blend(palette.secondary, palette.text, 0.4 + 0.6 * hover),
    );
    painter.text(
        egui::pos2(tile.left() + 46.0, tile.bottom() - 20.0),
        Align2::LEFT_CENTER,
        if ready {
            "INSTALLED · LAUNCH"
        } else {
            "MISSING · GET IT"
        },
        FontId::proportional(8.5),
        accent.gamma_multiply(0.9),
    );
    response
        .on_hover_text(match detected {
            Some(path) => format!("Launch {name} from {}", path.display()),
            None => format!("{name} was not found on this machine. Open {site}"),
        })
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// KPI badge: big value over an uppercase caption inside a soft tile.
fn kpi_badge(ui: &mut Ui, value: String, caption: &str, color: Color32) {
    Frame::new()
        .fill(colors().inset)
        .stroke(Stroke::new(1.0_f32, colors().border))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(12, 7))
        .show(ui, |ui| {
            ui.label(
                RichText::new(value)
                    .font(heading_font(19.0))
                    .strong()
                    .color(color),
            );
            ui.label(
                RichText::new(caption)
                    .size(9.5)
                    .strong()
                    .extra_letter_spacing(0.7)
                    .color(colors().muted),
            );
        });
}

/// Small rounded pill for the note filter, painted by hand for hover lift.
fn filter_pill(ui: &mut Ui, text: &str, selected: bool) -> egui::Response {
    let palette = colors();
    let font = FontId::proportional(11.0);
    let width = ui.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(text.to_owned(), font.clone(), palette.text)
            .size()
            .x
    });
    let (rect, response) = ui.allocate_exact_size(vec2(width + 22.0, 22.0), Sense::click());
    let hover = motion::state(
        ui,
        response.id.with("pill-hover"),
        response.hovered(),
        motion::HOVER,
    );
    let lift = hover.max(if selected { 1.0 } else { 0.0 });
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        rect,
        11,
        motion::blend(
            palette.inset.gamma_multiply(0.55),
            palette.accent.gamma_multiply(0.16),
            lift,
        ),
    );
    painter.rect_stroke(
        rect,
        11,
        Stroke::new(
            1.0_f32,
            motion::blend(
                palette.control_border.gamma_multiply(0.7),
                palette.accent,
                0.2 + 0.5 * lift,
            ),
        ),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        font,
        motion::blend(palette.secondary, palette.accent, lift),
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Color-coded skill chip with a gem glyph; clicking previews the description.
fn skill_chip(ui: &mut Ui, skill: &AerosSkill, color: Color32, selected: bool) -> egui::Response {
    let palette = colors();
    let font = FontId::proportional(11.0);
    let width = ui.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(skill.name.clone(), font.clone(), palette.text)
            .size()
            .x
    });
    let (rect, response) = ui.allocate_exact_size(vec2(width + 30.0, 22.0), Sense::click());
    let hover = motion::state(
        ui,
        response.id.with("chip-hover"),
        response.hovered(),
        motion::HOVER,
    );
    let lift = hover.max(if selected { 1.0 } else { 0.0 });
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        rect,
        11,
        motion::blend(color.gamma_multiply(0.10), color.gamma_multiply(0.22), lift),
    );
    painter.rect_stroke(
        rect,
        11,
        Stroke::new(1.0_f32, color.gamma_multiply(0.3 + 0.4 * lift)),
        StrokeKind::Inside,
    );
    paint_gem(
        &painter,
        egui::pos2(rect.left() + 11.0, rect.center().y),
        3.6,
        color,
    );
    painter.text(
        egui::pos2(rect.left() + 19.0, rect.center().y),
        Align2::LEFT_CENTER,
        &skill.name,
        font,
        motion::blend(palette.text, color, 0.25),
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn briefing_hero(ui: &mut Ui, stats: &Briefing, healthy: bool, reduce_motion: bool) {
    let palette = colors();
    let status_color = if healthy {
        palette.success
    } else {
        palette.warning
    };
    let inner = Frame::new()
        .fill(motion::blend(palette.surface, palette.elevated, 0.55))
        .stroke(Stroke::new(1.0_f32, palette.border))
        .corner_radius(14)
        .inner_margin(Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (emblem, _) = ui.allocate_exact_size(vec2(46.0, 46.0), Sense::hover());
                paint_emblem(ui.painter(), emblem);
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.add_space(3.0);
                    ui.label(
                        RichText::new(tr(super::shell::time_of_day_greeting()))
                            .font(heading_font(22.0))
                            .strong()
                            .color(palette.text),
                    );
                    ui.add_space(2.0);
                    ui.label(small(format!(
                        "COVALOS Morning Work Hub \u{00b7} {}",
                        today_caption()
                    )));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    status_pulse(ui, status_color, reduce_motion);
                    ui.label(
                        RichText::new(if healthy { "Live" } else { "Attention" })
                            .size(10.0)
                            .strong()
                            .extra_letter_spacing(0.8)
                            .color(status_color),
                    );
                });
            });
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                kpi_badge(ui, stats.projects.to_string(), "Projects", palette.accent);
                kpi_badge(
                    ui,
                    stats.open_steps.to_string(),
                    "Open Steps",
                    palette.warning,
                );
                kpi_badge(
                    ui,
                    format!("{}/{}", stats.slots_active, stats.slots_total),
                    "Lateral Slots",
                    palette.secondary,
                );
                kpi_badge(
                    ui,
                    format!("{}/{}", stats.tools, stats.tools_total),
                    "Connected Tools",
                    palette.success,
                );
            });
        });
    accent_stripe(ui, inner.response.rect, palette.accent);
    ui.add_space(6.0);
}

fn collect_refresh() -> RefreshResult {
    let brain = brain_dir();
    let (projects, scan_error) = match brain.as_deref().map(scan_projects) {
        Some(Ok(result)) => result,
        Some(Err(error)) => (Vec::new(), Some(format!("Could not scan _brain: {error}"))),
        None => (Vec::new(), None),
    };
    let services = [
        resolve_executable("git").ok(),
        resolve_executable("gh").ok(),
        resolve_executable("docker").ok(),
        LaunchSpec::devin().ok().map(|spec| spec.program),
        resolve_executable("codex").ok(),
        detect_kairn(),
    ];
    let academy = detect_academy();
    let skills = skills_dir().map_or_else(Vec::new, |dir| scan_skills(&dir));
    RefreshResult {
        brain,
        projects,
        scan_error,
        services,
        academy,
        skills,
    }
}

impl WorkHub {
    fn poll_refresh(&mut self) {
        let Some(rx) = &self.pending_refresh else {
            return;
        };
        if let Ok(result) = rx.try_recv() {
            self.brain = result.brain;
            self.projects = result.projects;
            self.scan_error = result.scan_error;
            self.services = result.services;
            self.academy = result.academy;
            self.skills = result.skills;
            if self
                .selected_skill
                .is_some_and(|index| index >= self.skills.len())
            {
                self.selected_skill = None;
            }
            self.refreshed = Some(Instant::now());
            self.refreshing = false;
            self.pending_refresh = None;
        }
    }

    fn trigger_refresh(&mut self, ctx: &egui::Context) {
        if self.refreshing {
            return;
        }
        self.refreshing = true;
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending_refresh = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = collect_refresh();
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    fn services_grid(&mut self, ui: &mut Ui) {
        card(ui, |ui| {
            let connected = self.services.iter().flatten().count();
            ui.horizontal(|ui| {
                ui.label(label("Connected Services"));
                badge(
                    ui,
                    &format!("{connected}/{}", self.services.len()),
                    if connected == self.services.len() {
                        colors().success
                    } else {
                        colors().muted
                    },
                );
            });
            ui.horizontal_wrapped(|ui| {
                for (index, ((name, glyph), path)) in
                    SERVICES.iter().zip(&self.services).enumerate()
                {
                    let selected = self.selected_service == Some(index);
                    if service_tile(ui, name, *glyph, path.is_some(), selected).clicked() {
                        self.selected_service = (!selected).then_some(index);
                    }
                }
            });
            if let Some(index) = self.selected_service
                && let Some(path) = self.services.get(index)
            {
                let (name, _) = SERVICES[index];
                ui.horizontal_wrapped(|ui| match path {
                    Some(path) => {
                        badge(ui, "READY", colors().success);
                        ui.label(small(path.display().to_string()));
                        if ui.small_button("Copy path").clicked() {
                            ui.ctx().copy_text(path.display().to_string());
                        }
                    }
                    None => {
                        badge(ui, "MISSING", colors().muted);
                        ui.label(small(format!("{name} is not on PATH.")));
                    }
                });
            }
        });
    }

    fn ecosystem_strip(&mut self, ui: &mut Ui) {
        card(ui, |ui| {
            let ready = usize::from(self.services[KAIRN_INDEX].is_some())
                + usize::from(self.academy.is_some());
            ui.horizontal(|ui| {
                ui.label(label("COVALOS Ecosystem"));
                badge(
                    ui,
                    &format!("{ready}/2"),
                    if ready == 2 {
                        colors().success
                    } else {
                        colors().muted
                    },
                );
            });
            ui.label(support(
                "Desktop companions for the COVALOS suite, detected on this machine.",
            ));
            let mut launch: Option<Result<PathBuf, &'static str>> = None;
            ui.horizontal_wrapped(|ui| {
                if ecosystem_tile(
                    ui,
                    "Kairn Desktop",
                    ServiceGlyph::Gem,
                    self.services[KAIRN_INDEX].as_deref(),
                    KAIRN_SITE,
                )
                .clicked()
                {
                    launch = Some(self.services[KAIRN_INDEX].clone().ok_or(KAIRN_SITE));
                }
                if ecosystem_tile(
                    ui,
                    "Covalos Academy",
                    ServiceGlyph::Cap,
                    self.academy.as_deref(),
                    ACADEMY_SITE,
                )
                .clicked()
                {
                    launch = Some(self.academy.clone().ok_or(ACADEMY_SITE));
                }
            });
            match launch {
                Some(Ok(path)) => {
                    self.launch_error = launch_detached(&path).err().map(|error| error.to_string());
                }
                Some(Err(site)) => ui.ctx().open_url(egui::OpenUrl::new_tab(site)),
                None => {}
            }
            if let Some(error) = &self.launch_error {
                ui.colored_label(colors().error, error);
            }
        });
    }

    fn skills_strip(&mut self, ui: &mut Ui) {
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(label("Installed Aeros Skills"));
                badge(ui, &self.skills.len().to_string(), colors().accent);
            });
            if self.skills.is_empty() {
                ui.label(small("No aeros-* skills in ~/.gemini/config/skills/."));
                return;
            }
            let palette = colors();
            ui.horizontal_wrapped(|ui| {
                for (index, skill) in self.skills.iter().enumerate() {
                    let color = [
                        palette.accent,
                        palette.success,
                        palette.warning,
                        palette.secondary,
                    ][index % 4];
                    let selected = self.selected_skill == Some(index);
                    if skill_chip(ui, skill, color, selected).clicked() {
                        self.selected_skill = (!selected).then_some(index);
                    }
                }
            });
            if let Some(index) = self.selected_skill
                && let Some(skill) = self.skills.get(index)
            {
                ui.add_space(2.0);
                ui.label(RichText::new(&skill.name).strong());
                if skill.description.is_empty() {
                    ui.label(small("No description in SKILL.md frontmatter."));
                } else {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&skill.description)
                                .size(SMALL)
                                .color(colors().secondary),
                        )
                        .wrap(),
                    );
                }
                ui.label(small(skill.dir.display().to_string()));
            }
        });
    }

    fn filter_bar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Project notes").strong());
            text_field(
                ui,
                "work-hub-query",
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text(placeholder("Filter notes"))
                    .desired_width(170.0)
                    .char_limit(120),
            );
            for (value, name) in [
                (NoteFilter::All, "All"),
                (NoteFilter::WithNextSteps, "With next steps"),
            ] {
                if filter_pill(ui, name, self.filter == value).clicked() {
                    self.filter = value;
                }
            }
            if ui.small_button("Refresh").clicked() {
                self.trigger_refresh(ui.ctx());
            }
        });
    }
}

impl Editor {
    /// Dedicated Morning Work Hub page inside Agent Hub: full body height with a
    /// single comfortable scroll instead of the cramped embedded preview.
    pub(super) fn work_hub_page(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical()
            .id_salt("work-hub-page")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(860.0));
                self.work_hub_panel(ui);
                ui.add_space(8.0);
                self.lateral_agents_panel(ui);
            });
    }

    pub(super) fn work_hub_panel(&mut self, ui: &mut Ui) {
        let reduce_motion = self.preferences.reduce_motion;
        self.work_hub.poll_refresh();
        if self
            .work_hub
            .refreshed
            .is_none_or(|time| time.elapsed() >= REFRESH_INTERVAL)
        {
            self.work_hub.trigger_refresh(ui.ctx());
        }
        ui.ctx().request_repaint_after(REFRESH_INTERVAL);

        let (slots_active, slots_total) = self.lateral_slot_summary();
        let hub = &mut self.work_hub;
        briefing_hero(
            ui,
            &Briefing {
                projects: hub.projects.len(),
                open_steps: hub.projects.iter().map(|project| project.next.len()).sum(),
                slots_active,
                slots_total,
                tools: hub.services.iter().flatten().count(),
                tools_total: hub.services.len(),
            },
            hub.scan_error.is_none(),
            reduce_motion,
        );
        hub.services_grid(ui);
        hub.ecosystem_strip(ui);
        hub.skills_strip(ui);
        hub.filter_bar(ui);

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

        let filter = hub.filter;
        let query = hub.query.clone();
        let mut shown = 0;
        let mut card_action = None;
        for project in &mut hub.projects {
            if !project.matches(filter, &query) {
                continue;
            }
            shown += 1;
            let edit = hub.edits.entry(project.path.clone()).or_default();
            if let Some(action) =
                project_card(ui, project, edit, self.root.as_deref(), reduce_motion)
            {
                card_action = Some((
                    action,
                    project.path.clone(),
                    project.name.clone(),
                    project.workspace.clone(),
                ));
            }
        }
        if shown < hub.projects.len() {
            ui.label(small(format!(
                "Showing {shown} of {} project notes.",
                hub.projects.len()
            )));
        }
        if let Some((action, path, name, workspace)) = card_action {
            match action {
                CardAction::OpenNote => {
                    self.hub_open = false;
                    self.open_file(path);
                }
                CardAction::OpenWorkspace => {
                    self.hub_open = false;
                    if let Some(dir) = workspace {
                        self.request(Pending::OpenWorkspace(dir), ui.ctx());
                    }
                }
                CardAction::Dispatch => {
                    let task = self
                        .work_hub
                        .edits
                        .get(&path)
                        .map(|edit| edit.task.trim().to_owned())
                        .unwrap_or_default();
                    let base = task_slug(&task, &name).unwrap_or_else(|| "project".to_owned());
                    let slug = format!("brain-{base}-{}", covalos_agents::now_ms());
                    let result = self.assign_lateral(&slug).map(|id| {
                        let next = self
                            .work_hub
                            .projects
                            .iter()
                            .find(|project| project.path == path)
                            .map_or(&[][..], |project| project.next.as_slice());
                        let brief = dispatch_brief(&name, &task, next);
                        let bytes = brief.len();
                        ui.ctx().copy_text(brief);
                        format!("Assigned lateral slot #{id} · ACP brief copied ({bytes} bytes).")
                    });
                    self.work_hub.edits.entry(path).or_default().feedback = Some(result);
                }
            }
        }
    }
}

fn project_card(
    ui: &mut Ui,
    project: &mut Project,
    edit: &mut NoteEdit,
    workspace: Option<&Path>,
    reduce_motion: bool,
) -> Option<CardAction> {
    let mut action = None;
    ui.push_id(egui::Id::new(&project.path), |ui| {
        let (status, color) = if project.next.is_empty() {
            ("No next steps", colors().muted)
        } else {
            ("Next steps", colors().accent)
        };
        let bar = if project.recent.is_empty() && project.next.is_empty() {
            colors().warning
        } else {
            color
        };
        let inner = Frame::new()
            .fill(colors().elevated)
            .stroke(Stroke::new(1.0_f32, colors().border))
            .corner_radius(10)
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let heading = egui::CollapsingHeader::new(RichText::new(&project.name).strong())
                    .id_salt("project-note");
                let open = heading.show(ui, |ui| {
                    project_items(ui, RECENT, &project.recent, colors().secondary, false);
                    project_items(ui, NEXT_HEADINGS[0], &project.next, colors().accent, true);
                    ui.add_space(3.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut edit.draft)
                            .hint_text(placeholder("Add a quick note"))
                            .desired_width(f32::INFINITY),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut edit.task)
                            .hint_text(placeholder("Optional task for the lateral agent"))
                            .desired_width(f32::INFINITY)
                            .char_limit(160),
                    );
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                !edit.draft.trim().is_empty(),
                                egui::Button::new("Save note").small(),
                            )
                            .clicked()
                        {
                            edit.feedback =
                                Some(match append_brain_item(&project.path, &edit.draft) {
                                    Ok(()) => {
                                        edit.draft.clear();
                                        if let Ok(markdown) = fs::read_to_string(&project.path) {
                                            *project =
                                                Project::parse(project.path.clone(), &markdown);
                                        }
                                        Ok("Note added.".into())
                                    }
                                    Err(error) => Err(format!("Could not save note: {error}")),
                                });
                        }
                        if ui
                            .add(egui::Button::new("Open Note").small())
                            .on_hover_text("Open this note in the editor")
                            .clicked()
                        {
                            action = Some(CardAction::OpenNote);
                        }
                        if let Some(dir) = &project.workspace
                            && ui
                                .add(egui::Button::new("Open Workspace").small())
                                .on_hover_text(format!("Switch the workspace to {}", dir.display()))
                                .clicked()
                        {
                            action = Some(CardAction::OpenWorkspace);
                        }
                        let matching = workspace.zip(project.workspace.as_deref()).is_some_and(
                            |(active, target)| {
                                crate::agents_runtime::plain(active)
                                    == crate::agents_runtime::plain(target)
                            },
                        );
                        let tooltip = if matching {
                            format!(
                                "Prepare a worktree from HEAD in {}",
                                workspace.unwrap().display()
                            )
                        } else {
                            "Open the project workspace first to prepare its worktree.".to_owned()
                        };
                        if ui
                            .add_enabled(matching, egui::Button::new("Prepare worktree").small())
                            .on_hover_text(tooltip.as_str())
                            .on_disabled_hover_text(tooltip)
                            .clicked()
                        {
                            action = Some(CardAction::Dispatch);
                        }
                    });
                    if let Some(result) = &edit.feedback {
                        match result {
                            Ok(text) => ui.colored_label(colors().success, text),
                            Err(text) => ui.colored_label(colors().error, text),
                        };
                    }
                });
                ui.horizontal(|ui| {
                    let (dot, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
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
                    if !project.next.is_empty() {
                        ui.label(small(format!("{} open", project.next.len())));
                    }
                    if let Some(dir) = &project.workspace {
                        ui.add(egui::Label::new(small(dir.display().to_string())).truncate())
                            .on_hover_text("Workspace detected in this note");
                    }
                });
                open.header_response
                    .on_hover_text(project.path.display().to_string());
            });
        accent_stripe(ui, inner.response.rect, bar);
        ui.add_space(5.0);
    });
    action
}

fn project_items(ui: &mut Ui, title: &str, items: &[String], color: Color32, squares: bool) {
    if items.is_empty() {
        return;
    }
    ui.label(
        RichText::new(title)
            .size(10.5)
            .strong()
            .extra_letter_spacing(0.8)
            .color(colors().muted),
    );
    for item in items {
        ui.horizontal_top(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(12.0, 14.0), Sense::hover());
            let painter = ui.painter_at(rect);
            if squares {
                painter.rect_stroke(
                    Rect::from_center_size(rect.center(), Vec2::splat(5.5)),
                    1,
                    Stroke::new(1.0_f32, color),
                    StrokeKind::Inside,
                );
            } else {
                painter.circle_filled(rect.center(), 1.8, color);
            }
            ui.add(
                egui::Label::new(RichText::new(item).size(SMALL).color(colors().secondary)).wrap(),
            );
        });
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
                "# Project\r\n\r\n## Últimas 3 cosas\r\n1. Latest\r\n   - Subtask\r\n2. Previous\r\n3. Older\r\n4. Oldest{next}"
            ),
        )?;
        append_brain_item(&path, "New note")?;
        append_brain_item(&path, "Newest note")?;

        let markdown = fs::read_to_string(&path)?;
        assert_eq!(
            markdown,
            format!(
                "# Project\r\n\r\n## Últimas 3 cosas\r\n1. Newest note\r\n2. New note\r\n3. Latest\r\n   - Subtask\r\n{}",
                next.trim_start_matches("\r\n")
            ),
        );
        let project = Project::parse(path, &markdown);
        assert_eq!(
            project.recent,
            ["Newest note", "New note", "Latest\n- Subtask"]
        );
        assert_eq!(project.next, ["Keep this task"]);
        Ok(())
    }

    #[test]
    fn append_creates_the_recent_section_and_rejects_multiline() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("fresh.md");
        fs::write(&path, "# Fresh\n")?;
        append_brain_item(&path, "First note")?;
        assert_eq!(
            fs::read_to_string(&path)?,
            "# Fresh\n\n## Últimas 3 cosas\n- First note\n"
        );
        assert!(append_brain_item(&path, "one\ntwo").is_err());
        assert!(append_brain_item(&path, "   ").is_err());
        Ok(())
    }

    #[test]
    fn project_filter_matches_query_and_next_steps() {
        let markdown = "## Últimas 3 cosas\n- Shipped tabs\n## Próximos pasos\n- Polish hero\n";
        let project = Project::parse(PathBuf::from("Hub.md"), markdown);
        assert!(project.matches(NoteFilter::All, ""));
        assert!(project.matches(NoteFilter::All, "polish"));
        assert!(project.matches(NoteFilter::All, "HUB"));
        assert!(project.matches(NoteFilter::All, "shipped"));
        assert!(!project.matches(NoteFilter::All, "missing"));
        assert!(project.matches(NoteFilter::WithNextSteps, ""));

        let done = Project::parse(PathBuf::from("done.md"), "## Últimas 3 cosas\n- Done\n");
        assert!(done.matches(NoteFilter::All, ""));
        assert!(!done.matches(NoteFilter::WithNextSteps, ""));
    }

    #[test]
    fn skill_frontmatter_reads_name_and_description() {
        let (name, description) = skill_frontmatter(
            "---\nname: aeros-video\ndescription: \"Video pipelines\"\nextra: ignore\n---\nbody",
        );
        assert_eq!(name.as_deref(), Some("aeros-video"));
        assert_eq!(description.as_deref(), Some("Video pipelines"));
        assert_eq!(skill_frontmatter("# no frontmatter"), (None, None));
        let (name, _) = skill_frontmatter("---\nname: aeros-x\n");
        assert_eq!(name.as_deref(), Some("aeros-x"));
    }

    #[test]
    fn scan_skills_finds_aeros_dirs_with_skill_md() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("skills");
        fs::create_dir_all(root.join("aeros-audio"))?;
        fs::create_dir_all(root.join("aeros-motion"))?;
        fs::create_dir_all(root.join("aeros-empty"))?;
        fs::create_dir_all(root.join("other-skill"))?;
        fs::write(
            root.join("aeros-audio").join("SKILL.md"),
            "---\nname: aeros-audio\ndescription: Spatial audio.\n---\n# Body\n",
        )?;
        fs::write(
            root.join("aeros-motion").join("SKILL.md"),
            "---\ndescription: Motion tools.\n---\n",
        )?;
        fs::write(
            root.join("other-skill").join("SKILL.md"),
            "---\nname: x\n---\n",
        )?;
        fs::write(root.join("aeros-loose.md"), "---\nname: no\n---\n")?;

        let skills = scan_skills(&root);
        assert_eq!(skills.len(), 2);
        assert_eq!(skills[0].name, "aeros-audio");
        assert_eq!(skills[0].description, "Spatial audio.");
        assert_eq!(skills[1].name, "aeros-motion");
        assert_eq!(skills[1].description, "Motion tools.");
        Ok(())
    }

    #[test]
    fn workspace_candidates_extract_drive_paths_and_skip_fences() {
        let markdown = "## Notes\n- Editor lives at E:\\Dev\\AEROS\\Editor.\n\
                        - Kairn at (E:/Dev/AEROS/kairn)\n\
                        - Web at `E:\\Dev\\AEROS\\Covalos-web`\n\
                        ~~~\nE:\\Dev\\fenced\\ignored\n~~~\n\
                        - mirrors https://mirror.invalid/x:y\n";
        let found = workspace_candidates(markdown);
        assert_eq!(
            found,
            [
                PathBuf::from(r"E:\Dev\AEROS\Editor"),
                PathBuf::from(r"E:/Dev/AEROS/kairn"),
                PathBuf::from(r"E:\Dev\AEROS\Covalos-web"),
            ]
        );
        assert!(workspace_candidates("no paths here").is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn resolve_workspace_picks_the_first_existing_directory() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let nested = dir.path().join("nested");
        fs::create_dir(&nested)?;
        let missing = dir.path().join("missing");
        let markdown = format!(
            "## Notes\n- Work in {} first.\n- Also {}",
            missing.display(),
            nested.display()
        );
        assert_eq!(resolve_workspace(&markdown), Some(nested));
        assert_eq!(resolve_workspace("- E:\\definitely\\missing\\path"), None);
        Ok(())
    }

    #[test]
    fn task_slug_prefers_the_task_and_falls_back_to_the_project() {
        assert_eq!(
            task_slug("Polish the Work Hub!", "editor"),
            Some("polish-the-work-hub".to_owned())
        );
        assert_eq!(
            task_slug("   ", "Covalos Editor"),
            Some("covalos-editor".to_owned())
        );
        assert_eq!(task_slug("", "  "), None);
        assert_eq!(task_slug("---", "---"), None);
        let long = task_slug(&"x".repeat(200), "b");
        assert!(long.is_some_and(|slug| slug.len() <= 48));
    }

    #[test]
    fn slugify_collapses_separators_and_trims() {
        assert_eq!(slugify("Fix  --  theme!!"), "fix-theme");
        assert_eq!(slugify("  Kairn  "), "kairn");
        assert_eq!(slugify("a/b\\c:d"), "a-b-c-d");
    }

    #[test]
    fn detect_in_dirs_finds_named_executables() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let bin = dir.path().join("bin");
        fs::create_dir(&bin)?;
        fs::write(bin.join("kairn.exe"), b"stub")?;
        assert_eq!(
            detect_in_dirs("kairn", &[bin.as_path()]),
            Some(bin.join("kairn.exe"))
        );
        assert_eq!(detect_in_dirs("missing", &[bin.as_path()]), None);
        let other = dir.path().join("other");
        fs::create_dir(&other)?;
        fs::write(other.join("plain"), b"stub")?;
        assert_eq!(
            detect_in_dirs("plain", &[bin.as_path(), other.as_path()]),
            Some(other.join("plain"))
        );
        Ok(())
    }

    #[test]
    fn dispatch_brief_packs_the_task_and_next_steps() {
        let brief = dispatch_brief(
            "editor",
            "Polish hero",
            &["Review palette".to_owned(), "Ship".to_owned()],
        );
        assert!(brief.contains("Project: editor"));
        assert!(brief.contains("Task: Polish hero"));
        assert!(brief.contains("- Review palette"));
        assert!(brief.len() <= covalos_acp::handoff::MAX_HANDOFF_BYTES);
        let fallback = dispatch_brief("editor", "", &[]);
        assert!(fallback.contains("Task: continue the open next steps."));
    }
}
