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

/// La publication signée du canal, vue depuis l'accueil ou la maintenance.
#[derive(Clone, Debug)]
pub enum Offer {
    Checking,
    Ready(crate::release::Release),
    Unavailable(String),
}
