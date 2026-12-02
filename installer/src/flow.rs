//! Étapes réelles de l’installeur ; la progression vient des événements du travail en arrière-plan.

/// Ce que la fenêtre fait en ce moment.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    /// Accueil de l’installation, ou choix de la maintenance quand Zanryo est déjà installé.
    Welcome,
    Download,
    Verify,
    Install,
    /// Confirmation d’une réinitialisation ou d’une désinstallation.
    Confirm,
    /// Réinitialisation ou désinstallation en cours, étape par étape.
    Working,
    Done,
    Error,
}

/// Le parcours en cours.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Install,
    Reset,
    Uninstall,
}

impl Stage {
    pub fn busy(self) -> bool {
        matches!(
            self,
            Self::Download | Self::Verify | Self::Install | Self::Working
        )
    }
}

/// La publication signée du canal, vue depuis l'accueil ou la maintenance. Sous Linux, en attendant
/// une release Linux, le build local trouvé sur la machine.
#[derive(Clone, Debug)]
pub enum Offer {
    Checking,
    // Pas de release Linux pour l’instant : jamais construit sous Linux hors aperçu.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    Ready(crate::release::Release),
    #[cfg(target_os = "linux")]
    Local(crate::local::Build),
    Unavailable(String),
}
impl Offer {
    /// Une version est prête à installer.
    pub fn available(&self) -> bool {
        match self {
            Self::Ready(_) => true,
            #[cfg(target_os = "linux")]
            Self::Local(_) => true,
            _ => false,
        }
    }
    /// Version proposée, si elle est connue.
    pub fn version(&self) -> Option<&str> {
        match self {
            Self::Ready(r) => Some(&r.desktop.version),
            #[cfg(target_os = "linux")]
            Self::Local(b) => Some(&b.version),
            _ => None,
        }
    }
}
