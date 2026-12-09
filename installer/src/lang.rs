//! Langue de l’installeur : français si Windows s’affiche en français, anglais sinon (même règle
//! que « Auto » dans Zanryo). `--lang fr|en` la force, pour les captures et les essais.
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorKind {
    UnknownInstallation,
    ForeignShortcut,
    AppOpen,
    AppStatus,
    Locked,
    Integration,
    Unexpected,
    Cancelled,
    Release,
    Package,
    Conflict,
    Busy,
    WebView,
    ReinstallBackup,
    UninstalledDataRemaining,
    UnsafeDataPath,
}

impl ErrorKind {
    fn text(self) -> (&'static str, &'static str) {
        match self {
            Self::UnknownInstallation => (
                "Installation non reconnue. Vérifiez le dossier de Zanryo et son entrée dans les Paramètres Windows.",
                "Unrecognised installation. Check the Zanryo folder and its entry in Windows Settings.",
            ),
            Self::ForeignShortcut => (
                "Un raccourci étranger occupe l'emplacement de Zanryo. Vérifiez les raccourcis du menu Démarrer et du dossier Démarrage.",
                "Another shortcut occupies Zanryo's location. Check the Start menu and Startup folder shortcuts.",
            ),
            Self::AppOpen => (
                "Zanryo est ouvert. Quittez-le depuis la zone de notification.",
                "Zanryo is running. Quit it from the notification area.",
            ),
            Self::AppStatus => (
                "Windows ne permet pas de vérifier si Zanryo est ouvert. Fermez Zanryo et rouvrez l'installeur si ce message persiste.",
                "Windows could not check whether Zanryo is running. Close Zanryo and reopen the installer if this message remains.",
            ),
            Self::Locked => (
                "Un fichier de Zanryo est verrouillé. Fermez les applications qui l'utilisent.",
                "A Zanryo file is locked. Close any applications using it.",
            ),
            Self::Integration => (
                "Windows n'a pas pu vérifier ou mettre à jour l'intégration de Zanryo.",
                "Windows couldn't check or update the Zanryo integration.",
            ),
            Self::Unexpected => (
                "Une erreur inattendue a interrompu l'opération.",
                "An unexpected error stopped the operation.",
            ),
            Self::Cancelled => (
                "Vous avez annulé l'opération.",
                "You cancelled the operation.",
            ),
            Self::Release => (
                "Publication signée indisponible ou refusée. Vérifiez votre connexion et la date de Windows, puis réessayez avec le dernier installeur.",
                "The signed release is unavailable or was rejected. Check your connection and the Windows date, then try again with the latest installer.",
            ),
            Self::Package => (
                "Le téléchargement ou la vérification du paquet a échoué. Vérifiez votre connexion, puis réessayez.",
                "The package download or verification failed. Check your connection, then try again.",
            ),
            Self::Conflict => (
                "Une autre installation de Zanryo ou ses fichiers occupent encore l’ancien ou le nouvel emplacement. Vérifiez les raccourcis et les entrées dans les Paramètres Windows.",
                "Another Zanryo installation or its files still occupies the old or new location. Check the shortcuts and Windows Settings entries.",
            ),
            Self::ReinstallBackup => (
                "La réinstallation a échoué. Une sauvegarde de la version précédente reste dans le dossier de préparation. Conservez les fichiers avant de demander de l’aide.",
                "Reinstall failed. A backup of the previous version remains in the staging folder. Keep the files and ask for help.",
            ),
            Self::UninstalledDataRemaining => (
                "Zanryo est désinstallé. Certaines données locales restent sur ce PC.",
                "Zanryo was uninstalled. Some local data remains on this PC.",
            ),
            Self::UnsafeDataPath => (
                "Un dossier de données Zanryo est inaccessible, invalide ou redirigé par un lien. L’effacement ne peut pas commencer.",
                "A Zanryo data folder is inaccessible, invalid, or redirected by a link. Erasure cannot start.",
            ),
            Self::WebView => (
                "WebView2 Runtime est requis. Installez-le depuis le site de Microsoft, puis réessayez.",
                "WebView2 Runtime is required. Install it from Microsoft's website and try again.",
            ),
            Self::Busy => (
                "Une autre opération Zanryo est en cours. Attendez qu'elle se termine.",
                "Another Zanryo operation is in progress. Wait for it to finish.",
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Recovery {
    Unchanged,
    Restored,
    Incomplete,
}

impl Recovery {
    fn text(self) -> (&'static str, &'static str) {
        match self {
            Self::Unchanged => (
                "L'ancienne installation et vos données ont été conservées.",
                "Your previous installation and data were kept.",
            ),
            Self::Restored => (
                "L'ancienne installation a été restaurée. Vos données ont été conservées.",
                "Your previous installation was restored. Your data was kept.",
            ),
            Self::Incomplete => (
                "La restauration de l'ancienne installation est incomplète. Vos données ont été conservées. Gardez les fichiers en place pour permettre une restauration.",
                "The previous installation was only partially restored. Your data was kept. Leave the existing files in place to allow recovery.",
            ),
        }
    }
}

/// Diagnostic d'une opération affiché par GPUI. Les détails fournisseurs restent hors de l'écran.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UiError {
    pub kind: ErrorKind,
    pub recovery: Option<Recovery>,
}

impl UiError {
    pub fn message(self) -> &'static str {
        let (fr, en) = self.kind.text();
        tr(fr, en)
    }

    pub fn recovery_message(self) -> Option<&'static str> {
        self.recovery.map(|recovery| {
            let (fr, en) = recovery.text();
            tr(fr, en)
        })
    }

    pub fn retryable(self) -> bool {
        self.recovery != Some(Recovery::Incomplete)
            && !matches!(
                self.kind,
                ErrorKind::UnknownInstallation
                    | ErrorKind::Conflict
                    | ErrorKind::ReinstallBackup
                    | ErrorKind::UninstalledDataRemaining
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_outcomes_are_distinct_in_both_languages() {
        let (restored_fr, restored_en) = Recovery::Restored.text();
        let (incomplete_fr, incomplete_en) = Recovery::Incomplete.text();
        assert!(restored_fr.contains("a été restaurée"));
        assert!(restored_en.contains("was restored"));
        assert!(incomplete_fr.contains("incomplète"));
        assert!(incomplete_en.contains("partially restored"));
        let error = UiError {
            kind: ErrorKind::Integration,
            recovery: Some(Recovery::Incomplete),
        };
        assert!(!error.retryable());
        assert!(
            UiError {
                recovery: Some(Recovery::Restored),
                ..error
            }
            .retryable()
        );
    }
}
