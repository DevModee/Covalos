use std::{
    collections::HashMap,
    io::{Cursor, Read},
    process::{Command, Stdio},
    sync::{OnceLock, mpsc},
};

use covalos_agents::connectors::Artwork;
use eframe::egui::{self, ColorImage, Rect, TextureHandle, Ui, pos2, vec2};

use super::theme::{Icon, colors, draw_icon_sized, heading_font};

const MAX_IMAGE: usize = 2 * 1024 * 1024;
const MAX_REPO_PAGE: usize = 1024 * 1024;

#[derive(Default)]
pub(super) struct Banners {
    loaded: HashMap<Artwork, Load>,
}

enum Load {
    Fetch(mpsc::Receiver<Option<ColorImage>>),
    Ready(TextureHandle),
    Missing,
}

impl Banners {
    pub(super) fn show(&mut self, ui: &mut Ui, art: &Artwork, icon: Icon, title: &str) {
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), 49.0), egui::Sense::hover());
        let painter = ui.painter().with_clip_rect(rect);
        let c = colors();
        painter.rect_filled(rect, 7, c.inset);
        if let Some(texture) = self.texture(ui, art) {
            let image = Rect::from_min_max(
                pos2(rect.center().x + rect.width() * 0.07, rect.top()),
                rect.max,
            );
            let [width, height] = texture.size();
            let target_aspect = image.width() / image.height();
            let aspect = width as f32 / height as f32;
            let uv = if aspect < 1.2 {
                let side = image.height().min(image.width()) - 8.0;
                let image = Rect::from_center_size(
                    pos2(image.right() - 12.0 - side * 0.5, image.center().y),
                    vec2(side, side),
                );
                painter.image(
                    texture.id(),
                    image,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
                None
            } else if aspect > target_aspect {
                let margin = (1.0 - target_aspect / aspect) * 0.5;
                Some(Rect::from_min_max(
                    pos2(margin, 0.0),
                    pos2(1.0 - margin, 1.0),
                ))
            } else {
                let margin = (1.0 - aspect / target_aspect) * 0.5;
                Some(Rect::from_min_max(
                    pos2(0.0, margin),
                    pos2(1.0, 1.0 - margin),
                ))
            };
            if let Some(uv) = uv {
                painter.image(texture.id(), image, uv, egui::Color32::WHITE);
                let fade = Rect::from_min_max(image.min, pos2(image.left() + 18.0, image.bottom()));
                let mut mesh = egui::Mesh::default();
                mesh.colored_vertex(fade.left_top(), c.inset);
                mesh.colored_vertex(fade.right_top(), egui::Color32::TRANSPARENT);
                mesh.colored_vertex(fade.right_bottom(), egui::Color32::TRANSPARENT);
                mesh.colored_vertex(fade.left_bottom(), c.inset);
                mesh.add_triangle(0, 1, 2);
                mesh.add_triangle(0, 2, 3);
                painter.add(egui::Shape::mesh(mesh));
            }
        }
        let mark = pos2(rect.left() + 19.0, rect.center().y);
        draw_icon_sized(&painter, mark, icon, c.accent, 16.0);
        let text_rect = rect
            .with_min_x(rect.left() + 34.0)
            .with_max_x(rect.center().x + rect.width() * 0.055);
        painter.with_clip_rect(text_rect).text(
            pos2(text_rect.left(), rect.center().y),
            egui::Align2::LEFT_CENTER,
            title,
            heading_font(14.0),
            c.text,
        );
    }

    fn texture(&mut self, ui: &Ui, art: &Artwork) -> Option<&TextureHandle> {
        let context = ui.ctx();
        let outstanding = self
            .loaded
            .values()
            .filter(|entry| matches!(entry, Load::Fetch(_)))
            .count();
        if !self.loaded.contains_key(art) && (self.loaded.len() >= 72 || outstanding >= 4) {
            return None;
        }
        let entry = self.loaded.entry(art.clone()).or_insert_with(|| {
            if art
                .banner
                .as_deref()
                .filter(|url| known_image(url))
                .is_none()
                && repo_url(art.source.as_deref()).is_none()
            {
                return Load::Missing;
            }
            let spec = art.clone();
            let context = context.clone();
            let (send, recv) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = send.send(load(&spec));
                context.request_repaint();
            });
            Load::Fetch(recv)
        });
        if let Load::Fetch(recv) = entry {
            match recv.try_recv() {
                Ok(Some(image)) => {
                    *entry = Load::Ready(context.load_texture(
                        "connector-banner",
                        image,
                        egui::TextureOptions::LINEAR,
                    ));
                }
                Ok(None) | Err(mpsc::TryRecvError::Disconnected) => *entry = Load::Missing,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        match entry {
            Load::Ready(texture) => Some(texture),
            _ => None,
        }
    }
}

pub(super) fn repo_url(source: Option<&str>) -> Option<String> {
    let source = source?.trim_start_matches("git+");
    let source = [
        "https://github.com/",
        "git@github.com:",
        "ssh://git@github.com/",
    ]
    .into_iter()
    .find_map(|prefix| source.strip_prefix(prefix))?;
    let mut parts = source.split('/');
    let owner = parts.next()?;
    let repo = parts.next()?.trim_end_matches(".git");
    if ![owner, repo].into_iter().all(|part| {
        !matches!(part, "" | "." | "..")
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    }) {
        return None;
    }
    Some(format!("https://github.com/{owner}/{repo}"))
}

fn known_image(url: &str) -> bool {
    let Some((host, path)) = url
        .strip_prefix("https://")
        .and_then(|url| url.split_once('/'))
    else {
        return false;
    };
    !path.is_empty()
        && !path.contains('\\')
        && !url.chars().any(char::is_whitespace)
        && matches!(
            host,
            "opengraph.githubassets.com"
                | "repository-images.githubusercontent.com"
                | "raw.githubusercontent.com"
                | "avatars.githubusercontent.com"
                | "user-images.githubusercontent.com"
                | "private-user-images.githubusercontent.com"
                | "images.rbxcdn.com"
                | "prod.docsiteassets.roblox.com"
        )
}

fn social_image(page: &str) -> Option<String> {
    static TAG: OnceLock<regex::Regex> = OnceLock::new();
    static IMAGE: OnceLock<regex::Regex> = OnceLock::new();
    static CONTENT: OnceLock<regex::Regex> = OnceLock::new();
    let tag = TAG.get_or_init(|| regex::Regex::new(r"(?i)<meta\s+[^>]*>").unwrap());
    let image = IMAGE.get_or_init(|| {
        regex::Regex::new(r#"(?i)(?:property|name)\s*=\s*["']og:image["']"#).unwrap()
    });
    let content = CONTENT
        .get_or_init(|| regex::Regex::new(r#"(?i)\bcontent\s*=\s*["']([^"']+)["']"#).unwrap());
    tag.find_iter(page)
        .filter(|tag| image.is_match(tag.as_str()))
        .find_map(|tag| {
            let url = content
                .captures(tag.as_str())?
                .get(1)?
                .as_str()
                .replace("&amp;", "&");
            known_image(&url).then_some(url)
        })
}

fn load(art: &Artwork) -> Option<ColorImage> {
    if let Some(image) = art
        .banner
        .as_deref()
        .filter(|url| known_image(url))
        .and_then(download_image)
    {
        return Some(image);
    }
    let repo = repo_url(art.source.as_deref())?;
    let page = String::from_utf8(download(&repo, MAX_REPO_PAGE)?).ok()?;
    download_image(&social_image(&page)?)
}

fn download_image(url: &str) -> Option<ColorImage> {
    let bytes = download(url, MAX_IMAGE)?;
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(32 * 1024 * 1024);
    reader.limits(limits);
    let decoded = readable_logo(reader.decode().ok()?.thumbnail(420, 180).into_rgba8());
    Some(ColorImage::from_rgba_unmultiplied(
        [decoded.width() as usize, decoded.height() as usize],
        decoded.as_raw(),
    ))
}

fn readable_logo(image: image::RgbaImage) -> image::RgbaImage {
    let (width, height) = image.dimensions();
    if width as f32 > height as f32 * 1.2 || !image.pixels().any(|pixel| pixel[3] < 32) {
        return image;
    }
    let (brightness, opacity) = image.pixels().fold((0u64, 0u64), |(total, alpha), pixel| {
        let [r, g, b, a] = pixel.0.map(u64::from);
        (total + (r * 54 + g * 183 + b * 19) * a, alpha + a)
    });
    let level = if brightness < opacity * 256 * 128 {
        224
    } else {
        42
    };
    let mut backed =
        image::RgbaImage::from_pixel(width, height, image::Rgba([level, level, level, 255]));
    image::imageops::overlay(&mut backed, &image, 0, 0);
    backed
}

fn download(url: &str, limit: usize) -> Option<Vec<u8>> {
    let mut command = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command
        .args([
            "-q",
            "--proto",
            "=https",
            "--connect-timeout",
            "4",
            "--max-time",
            "10",
            "--fail",
            "--silent",
            "--",
            url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut bytes = Vec::new();
    let result = child
        .stdout
        .take()?
        .take((limit + 1) as u64)
        .read_to_end(&mut bytes);
    if bytes.len() > limit || result.is_err() {
        let _ = child.kill();
    }
    (child.wait().ok()?.success() && result.is_ok() && bytes.len() <= limit).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparent_logos_keep_contrast_on_any_editor_theme() {
        for (ink, expected_matte) in [(0, 224), (255, 42)] {
            let mut logo = image::RgbaImage::new(2, 2);
            logo.put_pixel(0, 0, image::Rgba([ink, ink, ink, 255]));
            let result = readable_logo(logo);
            assert_eq!(result.get_pixel(0, 0).0, [ink, ink, ink, 255]);
            assert_eq!(
                result.get_pixel(1, 1).0,
                [expected_matte, expected_matte, expected_matte, 255]
            );
        }
    }

    #[test]
    fn previews_use_the_repository_and_approved_artwork_hosts() {
        assert_eq!(
            repo_url(Some(
                "https://github.com/Roblox/creator-docs/blob/main/README.md"
            ))
            .as_deref(),
            Some("https://github.com/Roblox/creator-docs")
        );
        assert!(repo_url(Some("https://github.com/../some-repo")).is_none());
        assert!(
            social_image(r#"<meta property="og:image" content="https://localhost/sample.png">"#)
                .is_none()
        );
        let page = r#"<meta content="https://repository-images.githubusercontent.com/123/banner.jpg?x=1&amp;y=2" property="og:image">"#;
        assert_eq!(
            social_image(page).as_deref(),
            Some("https://repository-images.githubusercontent.com/123/banner.jpg?x=1&y=2")
        );
    }
}
