//! Flowcharts the tutor draws to explain a condition, a loop or how calls connect.
//! The tutor writes a small Mermaid style block (```covalos-flow, or ```mermaid with
//! `flowchart TD` / `LR`). This module parses it tolerantly, lays it out in ranks and
//! paints it with the active palette. A block that does not parse becomes plain text,
//! so a half-written or malformed diagram never shows raw syntax.
use crate::editor::i18n::tr;
use crate::editor::theme::{BODY, SMALL, colors};
use eframe::egui::{
    self, Align, Color32, FontId, Galley, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2,
    WidgetInfo, WidgetType, pos2, vec2,
};
use std::sync::Arc;

/// More nodes than this is not a teaching diagram; it falls back to text.
const MAX_NODES: usize = 16;
const MAX_LABEL: usize = 80;
const FLOW_TAGS: [&str; 4] = ["covalos-flow", "mermaid", "flowchart", "flow"];

const RANK_GAP: f32 = 52.0;
const NODE_GAP: f32 = 28.0;
const LANE_GAP: f32 = 18.0;
const LABEL_PAD: Vec2 = vec2(10.0, 4.0);
const ARROW: f32 = 8.0;
const PAD: f32 = 4.0;
const MAX_HEIGHT: f32 = 440.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NodeShape {
    /// Start and end, drawn as a pill.
    Terminal,
    Step,
    /// A question with branches, drawn with pointed ends.
    Decision,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Direction {
    Down,
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Node {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) shape: NodeShape,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Edge {
    pub(super) from: usize,
    pub(super) to: usize,
    pub(super) label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Flowchart {
    pub(super) direction: Direction,
    pub(super) nodes: Vec<Node>,
    pub(super) edges: Vec<Edge>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Segment {
    Text(String),
    Flow(Flowchart),
}

/// Splits a tutor reply into markdown text and flowcharts, in order.
pub(super) fn split(reply: &str) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut in_code = false;
    let mut lines = reply.split_inclusive('\n');
    while let Some(line) = lines.next() {
        let Some(tag) = line.trim().strip_prefix("```") else {
            text.push_str(line);
            continue;
        };
        if in_code {
            in_code = false;
            text.push_str(line);
            continue;
        }
        let tag = tag.trim().to_ascii_lowercase();
        if !FLOW_TAGS.contains(&tag.as_str()) {
            in_code = true;
            text.push_str(line);
            continue;
        }
        let mut body = String::new();
        for inner in lines.by_ref() {
            if inner.trim_start().starts_with("```") {
                break;
            }
            body.push_str(inner);
        }
        if tag == "mermaid" && !starts_as_flowchart(&body) {
            // Another kind of Mermaid diagram: keep it as a code block.
            text.push_str(line);
            text.push_str(&body);
            if !body.is_empty() && !body.ends_with('\n') {
                text.push('\n');
            }
            text.push_str("```\n");
            continue;
        }
        match parse(&body) {
            Some(chart) => {
                flush_text(&mut out, &mut text);
                out.push(Segment::Flow(chart));
            }
            None => text.push_str(&fallback_text(&body)),
        }
    }
    flush_text(&mut out, &mut text);
    out
}

fn flush_text(out: &mut Vec<Segment>, text: &mut String) {
    if text.trim().is_empty() {
        text.clear();
    } else {
        out.push(Segment::Text(std::mem::take(text)));
    }
}

fn meaningful(body: &str) -> impl Iterator<Item = &str> {
    body.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("%%"))
}

fn starts_as_flowchart(body: &str) -> bool {
    meaningful(body).next().is_some_and(|l| header(l).is_some())
}

fn header(line: &str) -> Option<Direction> {
    let mut words = line.split_whitespace();
    let first = words.next()?.to_ascii_lowercase();
    if first != "flowchart" && first != "graph" {
        return None;
    }
    let dir = words
        .next()
        .unwrap_or("TD")
        .trim_end_matches(';')
        .to_ascii_uppercase();
    Some(if dir == "LR" || dir == "RL" {
        Direction::Right
    } else {
        Direction::Down
    })
}

fn is_directive(line: &str) -> bool {
    let first = line.split_whitespace().next().unwrap_or_default();
    line == "end"
        || matches!(
            first,
            "subgraph" | "classDef" | "class" | "style" | "linkStyle" | "click" | "direction"
        )
        || first.starts_with("accTitle")
        || first.starts_with("accDescr")
}

/// Parses a flowchart body. Lines that do not parse are skipped, so a diagram cut off
/// mid-line still draws what came before. Returns `None` when too little is left to draw.
pub(super) fn parse(body: &str) -> Option<Flowchart> {
    let mut chart = Flowchart {
        direction: Direction::Down,
        nodes: Vec::new(),
        edges: Vec::new(),
    };
    for (i, mut line) in meaningful(body).enumerate() {
        if i == 0
            && let Some(direction) = header(line)
        {
            chart.direction = direction;
            // `graph LR; A --> B` keeps statements on the header line.
            match line.split_once(';') {
                Some((_, rest)) => line = rest,
                None => continue,
            }
        }
        if is_directive(line) {
            continue;
        }
        for stmt in statements(line) {
            statement(stmt, &mut chart);
        }
    }
    let ok = chart.nodes.len() >= 2 && chart.nodes.len() <= MAX_NODES && !chart.edges.is_empty();
    ok.then_some(chart)
}

/// Splits a line on `;` outside brackets and quotes.
fn statements(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut quoted = false;
    let mut start = 0;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '[' | '{' | '(' if !quoted => depth += 1,
            ']' | '}' | ')' if !quoted => depth -= 1,
            ';' if !quoted && depth <= 0 => {
                out.push(&line[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&line[start..]);
    out.retain(|s| !s.trim().is_empty());
    out
}

struct Spec {
    id: String,
    shape: Option<(String, NodeShape)>,
}

/// One statement such as `A[Read] -->|Yes| B{Done?} --> C`. Nothing is added unless the
/// whole statement parses.
fn statement(src: &str, chart: &mut Flowchart) {
    let Some((first, mut rest)) = group(src) else {
        return;
    };
    let mut chain = vec![(None, first)];
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }
        let Some((label, after)) = link(rest) else {
            return;
        };
        let Some((next, after)) = group(after) else {
            return;
        };
        chain.push((Some(label), next));
        rest = after;
    }
    let mut previous: Vec<usize> = Vec::new();
    for (label, specs) in chain {
        let ids: Vec<usize> = specs.into_iter().map(|s| upsert(chart, s)).collect();
        if let Some(label) = label {
            for &from in &previous {
                for &to in &ids {
                    chart.edges.push(Edge {
                        from,
                        to,
                        label: label.clone(),
                    });
                }
            }
        }
        previous = ids;
    }
}

fn upsert(chart: &mut Flowchart, spec: Spec) -> usize {
    if let Some(i) = chart.nodes.iter().position(|n| n.id == spec.id) {
        if let Some((label, shape)) = spec.shape {
            chart.nodes[i].label = label;
            chart.nodes[i].shape = shape;
        }
        return i;
    }
    let (label, shape) = spec.shape.unwrap_or_else(|| {
        let lower = spec.id.to_lowercase();
        let terminal = ["start", "end", "begin", "stop", "inicio", "fin"].contains(&lower.as_str());
        let shape = if terminal {
            NodeShape::Terminal
        } else {
            NodeShape::Step
        };
        (spec.id.clone(), shape)
    });
    chart.nodes.push(Node {
        id: spec.id,
        label,
        shape,
    });
    chart.nodes.len() - 1
}

/// Nodes joined by `&`.
fn group(src: &str) -> Option<(Vec<Spec>, &str)> {
    let (first, mut rest) = node(src)?;
    let mut specs = vec![first];
    while let Some(after) = rest.trim_start().strip_prefix('&') {
        let (spec, after) = node(after)?;
        specs.push(spec);
        rest = after;
    }
    Some((specs, rest))
}

const SHAPES: [(&str, &str, NodeShape); 11] = [
    ("([", "])", NodeShape::Terminal),
    ("((", "))", NodeShape::Terminal),
    ("[(", ")]", NodeShape::Step),
    ("[[", "]]", NodeShape::Step),
    ("[/", "/]", NodeShape::Step),
    ("[\\", "\\]", NodeShape::Step),
    ("{{", "}}", NodeShape::Decision),
    ("{", "}", NodeShape::Decision),
    ("(", ")", NodeShape::Terminal),
    ("[", "]", NodeShape::Step),
    (">", "]", NodeShape::Step),
];

fn node(src: &str) -> Option<(Spec, &str)> {
    let src = src.trim_start();
    let end = src
        .char_indices()
        .find(|(_, c)| !(c.is_alphanumeric() || *c == '_'))
        .map_or(src.len(), |(i, _)| i);
    if end == 0 {
        return None;
    }
    let id = src[..end].to_owned();
    let rest = &src[end..];
    for (open, close, shape) in SHAPES {
        if let Some(inner) = rest.strip_prefix(open) {
            let at = inner.find(close)?;
            let label = clean_label(&inner[..at]).unwrap_or_else(|| id.clone());
            let rest = &inner[at + close.len()..];
            return Some((
                Spec {
                    id,
                    shape: Some((label, shape)),
                },
                rest,
            ));
        }
    }
    Some((Spec { id, shape: None }, rest))
}

fn arrow_len(src: &str) -> usize {
    src.find(|c: char| !"-=.<>".contains(c))
        .unwrap_or(src.len())
}

/// A link such as `-->`, `---`, `-.->`, `==>`, `-->|Yes|` or `-- Yes -->`. Returns the
/// optional label and what follows.
fn link(src: &str) -> Option<(Option<String>, &str)> {
    let run = arrow_len(src);
    if run < 2 {
        return None;
    }
    let arrow = &src[..run];
    let mut rest = &src[run..];
    if matches!(arrow, "--" | "==" | "-.") {
        if let Some(after) = rest.strip_prefix(['o', 'x'])
            && after.starts_with(char::is_whitespace)
        {
            rest = after;
        } else if rest.starts_with(char::is_whitespace) {
            // `-- label -->`: the label runs until the closing arrow.
            let close = ["-->", "==>", ".->", "---", "==="]
                .iter()
                .filter_map(|c| rest.find(c))
                .min()?;
            let label = clean_label(&rest[..close]);
            let after = &rest[close..];
            return Some((label, &after[arrow_len(after)..]));
        }
    }
    let trimmed = rest.trim_start();
    if let Some(inner) = trimmed.strip_prefix('|') {
        let at = inner.find('|')?;
        return Some((clean_label(&inner[..at]), &inner[at + 1..]));
    }
    Some((None, rest))
}

fn clean_label(raw: &str) -> Option<String> {
    let mut label = raw.trim();
    if label.len() >= 2 && label.starts_with('"') && label.ends_with('"') {
        label = &label[1..label.len() - 1];
    }
    let label = label
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("<br>", "\n")
        .replace("&quot;", "\"")
        .replace("#quot;", "\"");
    let label = label.trim();
    if label.is_empty() {
        return None;
    }
    if label.chars().count() > MAX_LABEL {
        let cut: String = label.chars().take(MAX_LABEL - 1).collect();
        return Some(format!("{}…", cut.trim_end()));
    }
    Some(label.to_owned())
}

/// Readable lines for a block that could not be drawn: labels instead of node syntax and
/// `→` instead of link syntax.
pub(super) fn fallback_text(body: &str) -> String {
    let mut out = String::new();
    for (i, line) in meaningful(body).enumerate() {
        if (i == 0 && header(line).is_some()) || is_directive(line) {
            continue;
        }
        let readable = readable(line);
        if !readable.is_empty() {
            out.push_str("- ");
            out.push_str(&readable);
            out.push('\n');
        }
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

fn readable(line: &str) -> String {
    let mut out = String::new();
    let mut src = line;
    while let Some(c) = src.chars().next() {
        if (c.is_alphanumeric() || c == '_')
            && let Some((spec, rest)) = node(src)
        {
            let text = spec.shape.map_or(spec.id, |(label, _)| label);
            out.push_str(&text.replace('\n', " "));
            src = rest;
            continue;
        }
        if "-=.".contains(c)
            && let Some((label, rest)) = link(src)
        {
            out.push_str(" → ");
            if let Some(label) = label {
                out.push_str(&format!("({label}) "));
            }
            src = rest;
            continue;
        }
        if matches!(c, '[' | ']' | '{' | '}' | '(' | ')' | '|' | '"' | ';' | '&') {
            out.push(' ');
        } else {
            out.push(c);
        }
        src = &src[c.len_utf8()..];
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ----- Layout -----

#[derive(Clone, Debug, PartialEq)]
pub(super) struct EdgePath {
    pub(super) points: Vec<Pos2>,
    pub(super) label_at: Option<Pos2>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Layout {
    pub(super) boxes: Vec<Rect>,
    pub(super) edges: Vec<EdgePath>,
    pub(super) size: Vec2,
}

/// Outer size of a node whose label measures `text`.
pub(super) fn node_size(shape: NodeShape, text: Vec2) -> Vec2 {
    let size = match shape {
        NodeShape::Step => text + vec2(28.0, 18.0),
        NodeShape::Terminal => text + vec2(text.y + 24.0, 14.0),
        NodeShape::Decision => text + vec2(text.y + 36.0, 22.0),
    };
    vec2(size.x.max(72.0), size.y.max(34.0))
}

/// Rank of every node (longest path over forward links) and which links point back,
/// such as the return edge of a loop.
pub(super) fn ranks(chart: &Flowchart) -> (Vec<usize>, Vec<bool>) {
    let n = chart.nodes.len();
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut has_parent = vec![false; n];
    for (i, e) in chart.edges.iter().enumerate() {
        out[e.from].push(i);
        if e.from != e.to {
            has_parent[e.to] = true;
        }
    }
    let roots = (0..n).filter(|&v| !has_parent[v]).chain(0..n);
    let mut state = vec![0u8; n];
    let mut back = vec![false; chart.edges.len()];
    for root in roots {
        if state[root] != 0 {
            continue;
        }
        state[root] = 1;
        let mut stack = vec![(root, 0usize)];
        while let Some(top) = stack.last_mut() {
            let v = top.0;
            if let Some(&e) = out[v].get(top.1) {
                top.1 += 1;
                let t = chart.edges[e].to;
                match state[t] {
                    0 => {
                        state[t] = 1;
                        stack.push((t, 0));
                    }
                    1 => back[e] = true,
                    _ => {}
                }
            } else {
                state[v] = 2;
                stack.pop();
            }
        }
    }
    let mut indegree = vec![0usize; n];
    for (i, e) in chart.edges.iter().enumerate() {
        if !back[i] {
            indegree[e.to] += 1;
        }
    }
    let mut rank = vec![0usize; n];
    let mut ready: Vec<usize> = (0..n).rev().filter(|&v| indegree[v] == 0).collect();
    while let Some(v) = ready.pop() {
        for &e in &out[v] {
            if back[e] {
                continue;
            }
            let t = chart.edges[e].to;
            rank[t] = rank[t].max(rank[v] + 1);
            indegree[t] -= 1;
            if indegree[t] == 0 {
                ready.push(t);
            }
        }
    }
    (rank, back)
}

/// Places nodes in ranks (top to bottom, or left to right) and routes the links. Links
/// to the next rank bend once between ranks; loops and links that skip ranks run in a
/// lane beside the diagram. `text` is the measured label size per node and `labels` the
/// measured label size per edge (zero when it has none).
pub(super) fn layout(chart: &Flowchart, text: &[Vec2], labels: &[Vec2]) -> Layout {
    let right = chart.direction == Direction::Right;
    // Everything is computed as if the diagram ran downwards, then transposed.
    let flip = |v: Vec2| if right { vec2(v.y, v.x) } else { v };
    let sizes: Vec<Vec2> = chart
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| flip(node_size(n.shape, text.get(i).copied().unwrap_or_default())))
        .collect();
    let label_sizes: Vec<Vec2> = (0..chart.edges.len())
        .map(|i| {
            let s = labels.get(i).copied().unwrap_or_default();
            if s == Vec2::ZERO {
                s
            } else {
                flip(s + LABEL_PAD)
            }
        })
        .collect();
    let (rank, back) = ranks(chart);
    let rank_count = rank.iter().max().map_or(0, |r| r + 1);
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); rank_count];
    for (v, &r) in rank.iter().enumerate() {
        rows[r].push(v);
    }
    // Order each rank by where its parents sit, so branches do not cross.
    let mut slot = vec![0.0f32; chart.nodes.len()];
    for (r, row) in rows.iter_mut().enumerate() {
        if r > 0 {
            let mut keyed: Vec<(usize, f32)> = row
                .iter()
                .map(|&v| {
                    let parents: Vec<f32> = chart
                        .edges
                        .iter()
                        .enumerate()
                        .filter(|(i, e)| e.to == v && !back[*i] && rank[e.from] < r)
                        .map(|(_, e)| slot[e.from])
                        .collect();
                    let key = if parents.is_empty() {
                        slot[v]
                    } else {
                        parents.iter().sum::<f32>() / parents.len() as f32
                    };
                    (v, key)
                })
                .collect();
            keyed.sort_by(|a, b| a.1.total_cmp(&b.1));
            *row = keyed.into_iter().map(|(v, _)| v).collect();
        }
        let len = row.len() as f32;
        for (i, &v) in row.iter().enumerate() {
            slot[v] = (i as f32 + 0.5) / len;
        }
    }

    let tallest_label = label_sizes.iter().map(|s| s.y).fold(0.0, f32::max);
    let gap = RANK_GAP.max(tallest_label * 2.0 + 16.0);
    let row_width = |row: &[usize]| {
        row.iter().map(|&v| sizes[v].x).sum::<f32>() + NODE_GAP * row.len().saturating_sub(1) as f32
    };
    let content = rows.iter().map(|r| row_width(r)).fold(0.0, f32::max);
    let mut boxes = vec![Rect::NOTHING; chart.nodes.len()];
    let mut row_top = vec![0.0f32; rows.len()];
    let mut y = 0.0;
    for (r, row) in rows.iter().enumerate() {
        row_top[r] = y;
        let height = row.iter().map(|&v| sizes[v].y).fold(0.0, f32::max);
        let mut x = (content - row_width(row)) / 2.0;
        for &v in row {
            let s = sizes[v];
            boxes[v] = Rect::from_min_size(pos2(x, y + (height - s.y) / 2.0), s);
            x += s.x + NODE_GAP;
        }
        y += height + gap;
    }

    let mut lanes = [0usize; 2];
    let mut edges = Vec::with_capacity(chart.edges.len());
    for (i, e) in chart.edges.iter().enumerate() {
        let (a, b) = (boxes[e.from], boxes[e.to]);
        let has_label = label_sizes[i] != Vec2::ZERO;
        if !back[i] && rank[e.to] == rank[e.from] + 1 {
            let start = pos2(a.center().x, a.bottom());
            let end = pos2(b.center().x, b.top());
            let bend = row_top[rank[e.to]] - gap / 2.0;
            let mut points = vec![start];
            if (start.x - end.x).abs() > 0.5 {
                points.push(pos2(start.x, bend));
                points.push(pos2(end.x, bend));
            }
            points.push(end);
            let label_at = has_label.then(|| pos2(end.x, (bend + end.y) / 2.0));
            edges.push(EdgePath { points, label_at });
            continue;
        }
        let left = a.center().x < content / 2.0 - 0.5;
        let side = usize::from(!left);
        lanes[side] += 1;
        let offset = LANE_GAP * lanes[side] as f32;
        let lane = if left { -offset } else { content + offset };
        let edge_x = |r: Rect| if left { r.left() } else { r.right() };
        let nudge = if e.from == e.to { 8.0 } else { 0.0 };
        let start = pos2(edge_x(a), a.center().y - nudge);
        let end = pos2(edge_x(b), b.center().y + nudge);
        let points = vec![start, pos2(lane, start.y), pos2(lane, end.y), end];
        let label_at = has_label.then(|| pos2(lane, (start.y + end.y) / 2.0));
        edges.push(EdgePath { points, label_at });
    }

    if right {
        let flip_pos = |p: Pos2| pos2(p.y, p.x);
        for b in &mut boxes {
            *b = Rect::from_min_max(flip_pos(b.min), flip_pos(b.max));
        }
        for e in &mut edges {
            for p in &mut e.points {
                *p = flip_pos(*p);
            }
            e.label_at = e.label_at.map(flip_pos);
        }
    }
    // Shift everything so the diagram, its lanes and its labels start at the origin.
    let mut bounds = Rect::NOTHING;
    for b in &boxes {
        bounds = bounds.union(*b);
    }
    for (i, e) in edges.iter().enumerate() {
        for p in &e.points {
            bounds.extend_with(*p);
        }
        if let Some(at) = e.label_at {
            let size = labels.get(i).copied().unwrap_or_default() + LABEL_PAD;
            bounds = bounds.union(Rect::from_center_size(at, size));
        }
    }
    if !bounds.is_positive() {
        bounds = Rect::from_min_size(Pos2::ZERO, Vec2::ZERO);
    }
    let shift = Pos2::ZERO - bounds.min;
    for b in &mut boxes {
        *b = b.translate(shift);
    }
    for e in &mut edges {
        for p in &mut e.points {
            *p += shift;
        }
        e.label_at = e.label_at.map(|p| p + shift);
    }
    Layout {
        boxes,
        edges,
        size: bounds.size(),
    }
}

// ----- Painting -----

fn wrap_width(shape: NodeShape) -> f32 {
    match shape {
        NodeShape::Decision => 160.0,
        _ => 200.0,
    }
}

fn centered(ui: &Ui, text: &str, font: FontId, color: Color32, wrap: f32) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, wrap);
    job.halign = Align::Center;
    ui.painter().layout_job(job)
}

fn branch_color(label: &str) -> Color32 {
    match label.trim().to_lowercase().as_str() {
        "sí" | "si" | "yes" | "true" | "verdadero" => colors().success,
        "no" | "false" | "falso" => colors().error,
        _ => colors().secondary,
    }
}

/// Draws the chart in a card, scrolling when it is wider or taller than the column.
pub(super) fn show(ui: &mut Ui, id_salt: impl std::hash::Hash, chart: &Flowchart) {
    let font = FontId::proportional(BODY);
    let label_font = FontId::proportional(SMALL);
    let texts: Vec<Arc<Galley>> = chart
        .nodes
        .iter()
        .map(|n| {
            centered(
                ui,
                &n.label,
                font.clone(),
                colors().text,
                wrap_width(n.shape),
            )
        })
        .collect();
    let edge_labels: Vec<Option<Arc<Galley>>> = chart
        .edges
        .iter()
        .map(|e| {
            e.label
                .as_deref()
                .map(|l| centered(ui, l, label_font.clone(), branch_color(l), 140.0))
        })
        .collect();
    let text_sizes: Vec<Vec2> = texts.iter().map(|g| g.size()).collect();
    let label_sizes: Vec<Vec2> = edge_labels
        .iter()
        .map(|g| g.as_ref().map_or(Vec2::ZERO, |g| g.size()))
        .collect();
    let laid = layout(chart, &text_sizes, &label_sizes);
    let summary = format!(
        "{}: {}",
        tr("Flowchart"),
        chart
            .nodes
            .iter()
            .map(|n| n.label.replace('\n', " "))
            .collect::<Vec<_>>()
            .join(", ")
    );

    egui::Frame::new()
        .fill(colors().surface)
        .stroke(Stroke::new(1.0_f32, colors().border))
        .corner_radius(12)
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            egui::ScrollArea::both()
                .id_salt(id_salt)
                .max_height(MAX_HEIGHT)
                .auto_shrink([true, true])
                .show(ui, |ui| {
                    let (rect, response) =
                        ui.allocate_exact_size(laid.size + Vec2::splat(PAD * 2.0), Sense::hover());
                    response.widget_info(|| {
                        WidgetInfo::labeled(WidgetType::Image, true, summary.clone())
                    });
                    let origin = rect.min.to_vec2() + Vec2::splat(PAD);
                    let hover = response.hover_pos();
                    paint(ui, chart, &laid, origin, hover, &texts, &edge_labels);
                });
        });
}

fn paint(
    ui: &Ui,
    chart: &Flowchart,
    laid: &Layout,
    origin: Vec2,
    hover: Option<Pos2>,
    texts: &[Arc<Galley>],
    edge_labels: &[Option<Arc<Galley>>],
) {
    let painter = ui.painter();
    let line = Stroke::new(1.25_f32, colors().muted);
    for path in &laid.edges {
        let points: Vec<Pos2> = path.points.iter().map(|p| *p + origin).collect();
        let [.., before, tip] = points.as_slice() else {
            continue;
        };
        let dir = (*tip - *before).normalized();
        let base = *tip - dir * ARROW;
        let mut shaft = points.clone();
        if let Some(last) = shaft.last_mut() {
            *last = base;
        }
        painter.add(egui::Shape::line(shaft, line));
        let side = vec2(-dir.y, dir.x) * (ARROW * 0.5);
        painter.add(egui::Shape::convex_polygon(
            vec![*tip, base + side, base - side],
            colors().muted,
            Stroke::NONE,
        ));
    }
    for (i, node) in chart.nodes.iter().enumerate() {
        let rect = laid.boxes[i].translate(origin);
        let hovered = hover.is_some_and(|p| rect.contains(p));
        let (fill, border) = match node.shape {
            NodeShape::Terminal => (colors().accent_bg, colors().accent.gamma_multiply(0.7)),
            NodeShape::Decision => (colors().elevated, colors().warning.gamma_multiply(0.7)),
            NodeShape::Step => (colors().elevated, colors().border),
        };
        let stroke = if hovered {
            Stroke::new(1.5_f32, colors().accent_hover)
        } else {
            Stroke::new(1.0_f32, border)
        };
        match node.shape {
            NodeShape::Step => {
                painter.rect(rect, 8.0, fill, stroke, StrokeKind::Inside);
            }
            NodeShape::Terminal => {
                painter.rect(rect, rect.height() / 2.0, fill, stroke, StrokeKind::Inside);
            }
            NodeShape::Decision => {
                let inset = (rect.height() / 2.0).min(rect.width() / 4.0);
                let c = rect.center();
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        pos2(rect.left(), c.y),
                        pos2(rect.left() + inset, rect.top()),
                        pos2(rect.right() - inset, rect.top()),
                        pos2(rect.right(), c.y),
                        pos2(rect.right() - inset, rect.bottom()),
                        pos2(rect.left() + inset, rect.bottom()),
                    ],
                    fill,
                    stroke,
                ));
            }
        }
        let galley = &texts[i];
        let at = pos2(rect.center().x, rect.center().y - galley.size().y / 2.0);
        painter.galley(at, galley.clone(), colors().text);
    }
    for (path, galley) in laid.edges.iter().zip(edge_labels) {
        let (Some(at), Some(galley)) = (path.label_at, galley) else {
            continue;
        };
        let at = at + origin;
        let pill = Rect::from_center_size(at, galley.size() + LABEL_PAD);
        painter.rect_filled(pill, pill.height() / 2.0, colors().surface);
        painter.galley(
            pos2(at.x, at.y - galley.size().y / 2.0),
            galley.clone(),
            colors().secondary,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOP: &str = "flowchart TD\n\
        A([Inicio]) --> B[i = 0]\n\
        B --> C{i < 3?}\n\
        C -->|Sí| D[Mostrar i]\n\
        D --> E[i = i + 1]\n\
        E --> C\n\
        C -- No --> F([Fin])\n";

    fn chart(body: &str) -> Flowchart {
        parse(body).expect("flowchart parses")
    }

    fn label(c: &Flowchart, i: usize) -> &str {
        &c.nodes[i].label
    }

    fn laid(c: &Flowchart) -> Layout {
        let text: Vec<Vec2> = c
            .nodes
            .iter()
            .map(|n| vec2(n.label.chars().count() as f32 * 7.0, 16.0))
            .collect();
        let labels: Vec<Vec2> = c
            .edges
            .iter()
            .map(|e| {
                e.label
                    .as_ref()
                    .map_or(Vec2::ZERO, |l| vec2(l.chars().count() as f32 * 6.0, 14.0))
            })
            .collect();
        layout(c, &text, &labels)
    }

    #[test]
    fn parses_shapes_labels_and_both_label_syntaxes() {
        let c = chart(LOOP);
        assert_eq!(c.direction, Direction::Down);
        assert_eq!(c.nodes.len(), 6);
        assert_eq!(
            (label(&c, 0), c.nodes[0].shape),
            ("Inicio", NodeShape::Terminal)
        );
        assert_eq!(c.nodes[1].shape, NodeShape::Step);
        assert_eq!(
            (label(&c, 2), c.nodes[2].shape),
            ("i < 3?", NodeShape::Decision)
        );
        assert_eq!(c.edges.len(), 6);
        let yes = c.edges.iter().find(|e| e.to == 3).unwrap();
        assert_eq!((yes.from, yes.label.as_deref()), (2, Some("Sí")));
        let no = c.edges.iter().find(|e| e.to == 5).unwrap();
        assert_eq!((no.from, no.label.as_deref()), (2, Some("No")));
    }

    #[test]
    fn parses_chains_groups_semicolons_and_quotes() {
        let c = chart("graph LR; a[\"Read <br> input\"] --> b & c ==> d; d -.-> end");
        assert_eq!(c.direction, Direction::Right);
        assert_eq!(label(&c, 0), "Read \n input");
        let ids: Vec<&str> = c.nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c", "d", "end"]);
        // a->b, a->c, b->d, c->d, d->end
        assert_eq!(c.edges.len(), 5);
        assert_eq!(
            c.nodes[4].shape,
            NodeShape::Terminal,
            "bare `end` is a terminal"
        );
    }

    #[test]
    fn header_is_optional_and_later_definitions_set_the_shape() {
        let c = chart("A --> B\nB{Done?}\nB -->|no| A\n%% a comment\nstyle A fill:#f00");
        assert_eq!(c.nodes.len(), 2);
        assert_eq!(c.nodes[1].shape, NodeShape::Decision);
        assert_eq!(c.edges.len(), 2);
    }

    #[test]
    fn a_line_cut_off_mid_stream_is_skipped() {
        let c = chart("flowchart TD\nA[Start] --> B[Ask]\nB --> C{Valid");
        assert_eq!(c.nodes.len(), 2, "the unfinished statement adds nothing");
        assert_eq!(c.edges.len(), 1);
        assert!(parse("flowchart TD\nA[Start] --> B[Ask").is_none());
        assert!(parse("flowchart TD\n").is_none());
        assert!(parse("just some words").is_none());
    }

    #[test]
    fn oversized_diagrams_are_rejected_and_labels_truncated() {
        let many: String = (0..20).map(|i| format!("n{i} --> n{}\n", i + 1)).collect();
        assert!(parse(&many).is_none());
        let long = "x".repeat(200);
        let c = chart(&format!("A[{long}] --> B"));
        assert_eq!(label(&c, 0).chars().count(), MAX_LABEL);
        assert!(label(&c, 0).ends_with('…'));
    }

    #[test]
    fn split_keeps_text_and_other_code_around_the_chart() {
        let reply = format!(
            "Mirá el flujo:\n```covalos-flow\n{LOOP}```\nY un ejemplo:\n```python\nprint(1)\n```\n"
        );
        let parts = split(&reply);
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0], Segment::Text("Mirá el flujo:\n".into()));
        assert!(matches!(&parts[1], Segment::Flow(c) if c.nodes.len() == 6));
        assert_eq!(
            parts[2],
            Segment::Text("Y un ejemplo:\n```python\nprint(1)\n```\n".into())
        );
    }

    #[test]
    fn a_flow_fence_inside_another_code_block_is_left_alone() {
        let reply = "```markdown\n```mermaid\n```\n";
        assert_eq!(split(reply), vec![Segment::Text(reply.into())]);
    }

    #[test]
    fn mermaid_blocks_that_are_not_flowcharts_stay_as_code() {
        let reply = "```mermaid\nsequenceDiagram\nA->>B: hi\n```\n";
        assert_eq!(split(reply), vec![Segment::Text(reply.into())]);
    }

    #[test]
    fn unfinished_or_broken_blocks_fall_back_to_readable_text() {
        // Cut off while streaming: what parsed so far is drawn.
        let parts = split("Idea:\n```mermaid\nflowchart TD\nA[Leer] --> B{Par?}\nB -->|Sí| C[Dup");
        assert!(matches!(&parts[1], Segment::Flow(c) if c.nodes.len() == 2));

        // Too little to draw: labels and arrows, no brackets or pipes.
        let parts =
            split("Idea:\n```covalos-flow\nflowchart TD\nA[Leer número] -->|Sí| B{Es par\n");
        let [Segment::Text(text)] = parts.as_slice() else {
            panic!("expected text, got {parts:?}");
        };
        assert_eq!(text, "Idea:\n- Leer número → (Sí) B Es par\n\n");

        // Just opened: nothing raw shows up.
        assert_eq!(
            split("Idea:\n```covalos-flow\n"),
            vec![Segment::Text("Idea:\n".into())]
        );
    }

    #[test]
    fn loops_are_found_and_ranks_follow_the_flow() {
        let c = chart(LOOP);
        let (rank, back) = ranks(&c);
        assert_eq!(rank, [0, 1, 2, 3, 4, 3]);
        let loop_edge = c
            .edges
            .iter()
            .position(|e| e.from == 4 && e.to == 2)
            .unwrap();
        assert!(back[loop_edge]);
        assert_eq!(back.iter().filter(|b| **b).count(), 1);
        let cycle = chart("A --> B\nB --> A");
        assert_eq!(ranks(&cycle).0, [0, 1]);
    }

    #[test]
    fn layout_stacks_ranks_without_overlap() {
        let c = chart(LOOP);
        let l = laid(&c);
        let (rank, _) = ranks(&c);
        for (i, a) in l.boxes.iter().enumerate() {
            assert!(a.min.x >= -0.01 && a.min.y >= -0.01);
            assert!(a.max.x <= l.size.x + 0.01 && a.max.y <= l.size.y + 0.01);
            for (j, b) in l.boxes.iter().enumerate() {
                if i != j {
                    assert!(!a.intersects(*b), "nodes {i} and {j} overlap");
                }
                if rank[j] > rank[i] {
                    assert!(
                        b.top() > a.bottom(),
                        "rank {} below rank {}",
                        rank[j],
                        rank[i]
                    );
                }
            }
        }
        // The two branches of the decision sit side by side, yes on the left.
        assert!((l.boxes[3].center().y - l.boxes[5].center().y).abs() < 0.01);
        assert!(l.boxes[3].center().x < l.boxes[5].center().x);
    }

    #[test]
    fn edges_run_from_source_to_target_with_labels_between() {
        let c = chart(LOOP);
        let l = laid(&c);
        for (e, path) in c.edges.iter().zip(&l.edges) {
            let (a, b) = (l.boxes[e.from], l.boxes[e.to]);
            let first = path.points[0];
            let last = *path.points.last().unwrap();
            assert!(a.expand(0.5).contains(first), "starts on its source");
            assert!(b.expand(0.5).contains(last), "ends on its target");
            assert!(
                !b.shrink(0.5).contains(last),
                "ends on the border, not inside"
            );
            assert_eq!(path.label_at.is_some(), e.label.is_some());
        }
        let yes = c.edges.iter().position(|e| e.to == 3).unwrap();
        let at = l.edges[yes].label_at.unwrap();
        assert!(at.y < l.boxes[3].top() && at.y > l.boxes[2].bottom());
    }

    #[test]
    fn loop_edges_use_a_lane_outside_the_nodes() {
        let c = chart(LOOP);
        let l = laid(&c);
        let i = c
            .edges
            .iter()
            .position(|e| e.from == 4 && e.to == 2)
            .unwrap();
        let lane = l.edges[i].points[1].x;
        let nodes = l.boxes.iter().fold(Rect::NOTHING, |acc, b| acc.union(*b));
        assert!(lane > nodes.right() || lane < nodes.left());
        assert!(
            l.edges[i].points[2].y < l.edges[i].points[1].y,
            "runs back up"
        );
    }

    #[test]
    fn left_to_right_charts_grow_sideways() {
        let c = chart("flowchart LR\nA([Start]) --> B[Work] --> C([End])");
        let l = laid(&c);
        assert!(l.boxes[0].right() < l.boxes[1].left());
        assert!(l.boxes[1].right() < l.boxes[2].left());
        assert!(l.size.x > l.size.y);
        let first = &l.edges[0].points;
        assert!((first[0].x - l.boxes[0].right()).abs() < 0.01);
    }

    #[test]
    fn decision_nodes_are_wider_than_their_text() {
        let text = vec2(80.0, 16.0);
        let step = node_size(NodeShape::Step, text);
        let decision = node_size(NodeShape::Decision, text);
        assert!(decision.x > step.x);
        assert!(node_size(NodeShape::Terminal, Vec2::ZERO).x >= 72.0);
    }
}
