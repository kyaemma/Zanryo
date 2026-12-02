//! Langue de l’installeur : français si le système s’affiche en français (langue d’affichage de
//! Windows, ou `LC_ALL` / `LC_MESSAGES` / `LANG` sous Linux), anglais sinon (même règle que
//! « Auto » dans Zanryo). `--lang fr|en` la force, pour les captures et les essais.
//!
//! Chaque texte s’écrit `tr("français", "English")` là où il s’affiche, comme dans l’application.
use std::sync::OnceLock;

static ENGLISH: OnceLock<bool> = OnceLock::new();

/// À appeler une fois, avant la première fenêtre ou le premier message.
pub fn init(forced: Option<&str>) {
    let english = match forced {
        Some("fr") => false,
        Some("en") => true,
        _ => !system_is_french(),
    };
    let _ = ENGLISH.set(english);
}

#[cfg(not(windows))]
fn system_is_french() -> bool {
    // Ordre de priorité POSIX : la première variable renseignée décide.
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .is_some_and(|value| value == "fr" || value.starts_with("fr_") || value.starts_with("fr."))
}

#[cfg(windows)]
fn system_is_french() -> bool {
    use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
    const LANG_FRENCH: u16 = 0x0c;
    // SAFETY: simple lecture de la langue d’affichage de l’utilisateur.
    let id = unsafe { GetUserDefaultUILanguage() };
    id & 0x3ff == LANG_FRENCH
}

pub fn en() -> bool {
    *ENGLISH.get_or_init(|| !system_is_french())
}

/// Texte dans la langue de l’installeur.
pub fn tr(fr: &'static str, en: &'static str) -> &'static str {
    if self::en() { en } else { fr }
}

/// `format!` dans la langue de l’installeur : `trf!("… {x}", "… {x}")`.
macro_rules! trf {
    ($fr:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if crate::lang::en() { format!($en $(, $arg)*) } else { format!($fr $(, $arg)*) }
    };
}
