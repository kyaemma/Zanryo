//! Étapes de l’installation. Pour les maquettes, le téléchargement est simulé ; les étapes, elles,
//! sont celles du vrai parcours : télécharger, vérifier la signature, lancer l’installeur.
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Welcome,
    Download,
    Verify,
    Install,
    Done,
    Error,
}

impl Stage {
    pub const ALL: [Stage; 6] = [
        Stage::Welcome,
        Stage::Download,
        Stage::Verify,
        Stage::Install,
        Stage::Done,
        Stage::Error,
    ];

    pub fn short(self) -> &'static str {
        match self {
            Stage::Welcome => "Accueil",
            Stage::Download => "Téléchargement",
            Stage::Verify => "Vérification",
            Stage::Install => "Installation",
            Stage::Done => "Terminé",
            Stage::Error => "Erreur",
        }
    }

    /// Durée simulée d’une étape active.
    pub fn duration(self) -> Option<Duration> {
        match self {
            Stage::Download => Some(Duration::from_millis(3200)),
            Stage::Verify => Some(Duration::from_millis(900)),
            Stage::Install => Some(Duration::from_millis(1600)),
            _ => None,
        }
    }

    pub fn next(self) -> Stage {
        match self {
            Stage::Download => Stage::Verify,
            Stage::Verify => Stage::Install,
            Stage::Install => Stage::Done,
            other => other,
        }
    }

    pub fn busy(self) -> bool {
        matches!(self, Stage::Download | Stage::Verify | Stage::Install)
    }

    /// Avancement global (anneau de la variante B) : le téléchargement pèse le plus lourd.
    pub fn overall(self, progress: f32) -> f32 {
        match self {
            Stage::Welcome | Stage::Error => 0.0,
            Stage::Download => 0.7 * progress,
            Stage::Verify => 0.7 + 0.1 * progress,
            Stage::Install => 0.8 + 0.2 * progress,
            Stage::Done => 1.0,
        }
    }
}

/// Taille affichée du paquet simulé.
pub const PACKAGE_MB: f32 = 3.3;

pub fn downloaded_label(progress: f32) -> String {
    format!(
        "{} Mo sur {} Mo",
        fr(PACKAGE_MB * progress),
        fr(PACKAGE_MB)
    )
}

/// Nombre à une décimale, virgule française.
pub fn fr(value: f32) -> String {
    format!("{value:.1}").replace('.', ",")
}
