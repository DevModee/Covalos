//! Native dialogs cannot be translated by the window, so they pick a language here.

/// The same rule as the window: Spanish systems read Spanish, everyone else English.
pub fn english() -> bool {
    !cfg!(test) && sys_locale::get_locale().is_some_and(|l| !l.to_lowercase().starts_with("es"))
}

pub fn pick<'a>(es: &'a str, en: &'a str) -> &'a str {
    if english() { en } else { es }
}
