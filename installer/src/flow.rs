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
    ConfirmErase,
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

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum UninstallData {
    #[default]
    Keep,
    Erase,
}

impl UninstallData {
    pub fn confirmed(self, stage: Stage, acknowledged: bool) -> bool {
        match self {
            Self::Keep => stage == Stage::Confirm,
            Self::Erase => stage == Stage::ConfirmErase && acknowledged,
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_erase_requires_its_own_confirmation_and_acknowledgment() {
        for stage in [
            Stage::Welcome,
            Stage::Confirm,
            Stage::Working,
            Stage::Done,
            Stage::Error,
        ] {
            assert!(!UninstallData::Erase.confirmed(stage, true));
        }
        assert!(!UninstallData::Erase.confirmed(Stage::ConfirmErase, false));
        assert!(UninstallData::Erase.confirmed(Stage::ConfirmErase, true));
        assert!(UninstallData::Keep.confirmed(Stage::Confirm, false));
        assert!(!UninstallData::Keep.confirmed(Stage::ConfirmErase, true));
    }
}
