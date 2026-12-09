//! La fenêtre de l'installeur, étape par étape : installation, maintenance (réinitialisation) et
//! désinstallation partagent la même carte centrée.
//!
//! Apostrophes droites dans les textes : le retour à la ligne de gpui 0.2.2 coupe sur « ’ »
//! (U+2019), qu'il ne compte pas comme une lettre, et écrirait « n / ’a ».
use crate::{
    Installer, Mode,
    data::AppState,
    flow::{Action, Offer, Stage, UninstallData},
    lang::{ErrorKind, tr},
    theme::*,
    widgets::*,
};
use gpui::{
    AnyElement, BoxShadow, Context, FontWeight, IntoElement, Window, div, linear_color_stop,
    linear_gradient, point, prelude::*, px,
};

fn tagline() -> &'static str {
    tr(
        "Ce qu'il vous reste sur Codex, Claude, Antigravity et Grok, d'un coup d'œil.",
        "What you have left on Codex, Claude, Antigravity and Grok, at a glance.",
    )
}
fn megabytes(size: u64) -> String {
    let mb = size as f64 / 1048576.;
    if crate::lang::en() {
        format!("{mb:.1} MB")
    } else {
        format!("{mb:.1} Mo").replace('.', ",")
    }
}
/// Ce que le canal signé propose, sous l’accueil.
fn offer_line(s: &Installer) -> String {
    match &s.offer {
        Offer::Checking => tr(
            "Recherche de la dernière version signée…",
            "Looking for the latest signed version…",
        )
        .into(),
        Offer::Ready(r) => trf!(
            "Zanryo {} · {} · publication signée",
            "Zanryo {} · {} · signed release",
            r.desktop.version,
            megabytes(r.desktop.size)
        ),
        Offer::Unavailable(e) => e.clone(),
    }
}
/// L’installeur a sa propre version, distincte de celle de Zanryo Desktop.
fn installer_line() -> &'static str {
    tr(
        concat!(
            "Installeur ",
            env!("CARGO_PKG_VERSION"),
            " · Windows x64 · pour vous seul"
        ),
        concat!(
            "Installer ",
            env!("CARGO_PKG_VERSION"),
            " · Windows x64 · for you only"
        ),
    )
}
/// Ligne d’état de la mise à jour, sous les choix de la maintenance.
fn update_line(s: &Installer) -> Option<String> {
    match &s.offer {
        Offer::Checking => Some(
            tr(
                "Recherche d'une mise à jour signée…",
                "Looking for a signed update…",
            )
            .into(),
        ),
        Offer::Ready(_) if s.update().is_some() => None,
        Offer::Ready(r) => Some(trf!(
            "À jour : {} est la dernière version publiée.",
            "Up to date: {} is the latest published version.",
            r.desktop.version
        )),
        Offer::Unavailable(e) => Some(trf!(
            "Mise à jour indisponible : {}",
            "Update unavailable: {}",
            e
        )),
    }
}
#[cfg(not(feature = "qualification"))]
const FOLDER: &str = "%LOCALAPPDATA%\\Programs\\Zanryo";
#[cfg(feature = "qualification")]
const FOLDER: &str = concat!(env!("ZANRYO_QUALIFY_ROOT"), "\\Local\\Programs\\Zanryo");
fn kept_always() -> &'static str {
    tr(
        "Jamais touchés : vos connexions aux CLI (Codex, Claude Code, Antigravity, Grok Build) et les données de votre Hub.",
        "Never touched: your CLI sign-ins (Codex, Claude Code, Antigravity, Grok Build) and your Hub's data.",
    )
}

fn heading(s: &Installer) -> &'static str {
    match (s.stage, s.action) {
        (Stage::Welcome, _) if s.mode == Mode::Maintenance => {
            tr("Zanryo est installé", "Zanryo is installed")
        }
        (Stage::Welcome, _) if s.mode == Mode::Migration => tr(
            "Une ancienne version de Zanryo est installée",
            "An older version of Zanryo is installed",
        ),
        (Stage::Welcome, _) => tr("Installer Zanryo", "Install Zanryo"),
        (Stage::Download, _) => tr("Téléchargement…", "Downloading…"),
        (Stage::Verify, _) => tr("Vérification du paquet…", "Checking the package…"),
        (Stage::Install, _) if s.mode == Mode::Migration => tr("Migration…", "Migrating…"),
        (Stage::Install, _) => tr("Installation…", "Installing…"),
        (Stage::Confirm, Action::Reset) => tr("Réinitialiser Zanryo ?", "Reset Zanryo?"),
        (Stage::Confirm, _) => tr("Désinstaller Zanryo ?", "Uninstall Zanryo?"),
        (Stage::ConfirmErase, _) => tr("Supprimer les données locales ?", "Delete local data?"),
        (Stage::Working, Action::Reset) => tr("Réinitialisation…", "Resetting…"),
        (Stage::Working, _) => tr("Désinstallation…", "Uninstalling…"),
        (Stage::Done, Action::Install) if s.mode == Mode::Migration => {
            tr("Migration terminée", "Migration complete")
        }
        (Stage::Done, Action::Install) => tr("Zanryo est installé", "Zanryo is installed"),
        (Stage::Done, Action::Reset) => tr("Zanryo est réinitialisé", "Zanryo has been reset"),
        (Stage::Done, Action::Uninstall) => tr("Zanryo est désinstallé", "Zanryo is uninstalled"),
        (Stage::Error, _) if s.mode == Mode::Blocked => {
            tr("Installation bloquée", "Installation blocked")
        }
        (Stage::Error, _) if s.mode == Mode::Migration => {
            tr("Migration interrompue", "Migration stopped")
        }
        (Stage::Error, Action::Install) => tr("Installation interrompue", "Installation stopped"),
        (Stage::Error, Action::Reset) => tr("Réinitialisation interrompue", "Reset stopped"),
        (Stage::Error, Action::Uninstall) => {
            tr("Désinstallation interrompue", "Uninstallation stopped")
        }
    }
}

fn detail(s: &Installer) -> String {
    if s.stage == Stage::Error {
        if let Some(error) = s.error {
            return error.message().into();
        }
    } else if !s.status.is_empty() && !(s.stage == Stage::Done && s.mode == Mode::Migration) {
        return s.status.clone();
    }
    match (s.stage, s.action) {
        (Stage::Welcome, _) if s.mode == Mode::Maintenance => {
            if let Some(error) = s.error.filter(|error| error.kind == ErrorKind::Conflict) {
                return error.message().into();
            }
            if s.installed_version().is_empty() {
                tr(
                    "Installation incomplète détectée. Que voulez-vous faire ?",
                    "Incomplete installation found. What would you like to do?",
                )
                .into()
            } else {
                trf!(
                    "Version {}, pour vous seul. Que voulez-vous faire ?",
                    "Version {}, for you only. What would you like to do?",
                    s.installed_version()
                )
            }
        }
        (Stage::Welcome, _) if s.mode == Mode::Migration => tr(
            "Migrez vers la version proposée. Vos réglages, historiques et connexions sont conservés.",
            "Migrate to the offered version. Your settings, history and sign-ins are kept.",
        )
        .into(),
        (Stage::Welcome, _) => tagline().into(),
        (Stage::Download, _) => tr("Connexion à GitHub…", "Connecting to GitHub…").into(),
        (Stage::Verify, _) => tr(
            "Vérification SHA-256 et extraction sécurisée. Exécutables non signés.",
            "SHA-256 check and safe extraction. Executables are unsigned.",
        )
        .into(),
        (Stage::Install, _) => tr(
            "Installation et raccourcis pour cet utilisateur…",
            "Installing and creating shortcuts for this user…",
        )
        .into(),
        (Stage::Confirm, Action::Reset) => tr(
            "Zanryo repartira de zéro, comme au premier lancement. Le programme reste installé.",
            "Zanryo will start from scratch, as on first launch. The program stays installed.",
        )
        .into(),
        (Stage::Confirm, _) => tr(
            "Le programme, ses raccourcis et son inscription dans Windows seront retirés.",
            "The program, its shortcuts and its Windows registration will be removed.",
        )
        .into(),
        (Stage::ConfirmErase, _) => tr(
            "Cette désinstallation effacera définitivement les données locales de Zanryo.",
            "This uninstallation will permanently erase Zanryo's local data.",
        ).into(),
        (Stage::Working, _) => s.steps.get(s.step).copied().unwrap_or_default().into(),
        (Stage::Done, Action::Install) if s.mode == Mode::Migration => tr(
            "Zanryo est prêt dans son nouvel emplacement. Vos données sont conservées.",
            "Zanryo is ready in its new location. Your data was kept.",
        )
        .into(),
        (Stage::Done, Action::Install) => match s.installed_version() {
            "" => tr(
                "Installation terminée. Vos données personnelles sont conservées.",
                "Installation complete. Your personal data is kept.",
            )
            .into(),
            v => trf!(
                "Zanryo {} est en place. Vos données personnelles sont conservées.",
                "Zanryo {} is in place. Your personal data is kept.",
                v
            ),
        },
        (Stage::Done, Action::Reset) => tr(
            "Il repartira de zéro au prochain lancement. Vos connexions aux CLI et votre Hub n'ont pas été touchés.",
            "It will start from scratch next time. Your CLI sign-ins and your Hub were not touched.",
        )
        .into(),
        (Stage::Done, _) if s.uninstall_data == UninstallData::Erase => tr(
            "Le programme et vos données locales ont été supprimés. Vos connexions aux CLI et votre Hub n'ont pas été touchés.",
            "The program and your local data were deleted. Your CLI sign-ins and your Hub were not touched.",
        )
        .into(),
        (Stage::Done, _) => tr(
            "Vos données sont conservées : une nouvelle installation les retrouvera.",
            "Your data is kept: a new installation will pick it up again.",
        )
        .into(),
        (Stage::Error, Action::Install) => tr(
            "Installation non terminée. Vous pouvez réessayer.",
            "Installation not finished. You can try again.",
        )
        .into(),
        (Stage::Error, _) => tr(
            "Opération non terminée. Vous pouvez réessayer.",
            "Not finished. You can try again.",
        )
        .into(),
    }
}

fn halo(size: f32) -> BoxShadow {
    BoxShadow {
        color: ca(0xc68aac40),
        offset: point(px(0.), px(0.)),
        blur_radius: px(size),
        spread_radius: px(0.),
    }
}

/// Boutons de l’étape, centrés sous la carte.
fn actions(s: &Installer, cx: &mut Context<Installer>) -> impl IntoElement {
    let row = div().flex().items_center().justify_center().gap(px(10.));
    match s.stage {
        Stage::Welcome if s.mode == Mode::Maintenance => row
            .child(quiet(
                "close-home",
                tr("Fermer", "Close"),
                Box::new(|_, _, cx| cx.quit()),
            ))
            // Même version publiée : réinstaller répare. Canal injoignable : on peut revérifier.
            .when(
                matches!(s.offer, Offer::Ready(_))
                    && !maintenance_conflict(s)
                    && s.update().is_none(),
                |r| {
                    r.child(quiet(
                        "reinstall",
                        tr("Réinstaller", "Reinstall"),
                        Box::new(cx.listener(|this, _, _, cx| this.install(cx))),
                    ))
                },
            )
            .when(
                matches!(s.offer, Offer::Unavailable(_)) && !maintenance_conflict(s),
                |r| {
                    r.child(quiet(
                        "recheck-release",
                        tr("Vérifier à nouveau", "Check again"),
                        Box::new(cx.listener(|this, _, _, cx| this.check_release(cx))),
                    ))
                },
            ),
        Stage::Welcome if s.mode == Mode::Migration => row
            .child(quiet(
                "close-migration",
                tr("Conserver l'ancienne version", "Keep the old version"),
                Box::new(|_, _, cx| cx.quit()),
            ))
            .when(
                matches!(s.offer, Offer::Ready(_)) && s.app_state == AppState::Closed,
                |r| {
                    r.child(primary(
                        "migrate",
                        tr("Migrer", "Migrate"),
                        Box::new(cx.listener(|this, _, _, cx| this.install(cx))),
                    ))
                },
            )
            .when(matches!(s.offer, Offer::Unavailable(_)), |r| {
                r.child(quiet(
                    "recheck-release",
                    tr("Vérifier à nouveau", "Check again"),
                    Box::new(cx.listener(|this, _, _, cx| this.check_release(cx))),
                ))
            }),
        Stage::Welcome => row
            .child(quiet(
                "options",
                if s.show_options {
                    tr("Masquer les options", "Hide options")
                } else {
                    "Options"
                },
                Box::new(cx.listener(|this, _, _, cx| {
                    this.show_options = !this.show_options;
                    cx.notify();
                })),
            ))
            .child(primary(
                "install",
                tr("Installer", "Install"),
                Box::new(cx.listener(|this, _, _, cx| this.install(cx))),
            )),
        Stage::Download | Stage::Verify | Stage::Install => row.child(quiet(
            "cancel",
            tr("Annuler", "Cancel"),
            Box::new(cx.listener(|this, _, _, cx| this.cancel(cx))),
        )),
        Stage::Confirm if s.action == Action::Reset => row
            .child(quiet(
                "back",
                tr("Annuler", "Cancel"),
                Box::new(cx.listener(|this, _, _, cx| this.back(cx))),
            ))
            .child(danger(
                "do-reset",
                tr("Réinitialiser", "Reset"),
                s.acknowledged && s.app_state == AppState::Closed,
                Box::new(cx.listener(|this, _, _, cx| this.reset(cx))),
            )),
        Stage::Confirm => row
            .child(quiet(
                "back",
                tr("Annuler", "Cancel"),
                Box::new(cx.listener(|this, _, _, cx| this.back(cx))),
            ))
            .child(quiet(
                "prepare-data-erase",
                tr("Options de suppression…", "Deletion options…"),
                Box::new(cx.listener(|this, _, _, cx| this.prepare_data_erase(cx))),
            ))
            .child(danger(
                "uninstall-keep",
                tr("Désinstaller", "Uninstall"),
                s.app_state == AppState::Closed,
                Box::new(cx.listener(|this, _, _, cx| this.uninstall(UninstallData::Keep, cx))),
            )),
        Stage::ConfirmErase => row
            .child(quiet(
                "back-from-erase",
                tr("Retour", "Back"),
                Box::new(cx.listener(|this, _, _, cx| this.back(cx))),
            ))
            .child(danger(
                "uninstall-erase",
                tr("Désinstaller et effacer", "Uninstall and delete"),
                s.acknowledged && s.app_state == AppState::Closed,
                Box::new(cx.listener(|this, _, _, cx| this.uninstall(UninstallData::Erase, cx))),
            )),
        Stage::Working => row,
        Stage::Done => row
            .child(quiet(
                "close-done",
                tr("Fermer", "Close"),
                Box::new(|_, _, cx| cx.quit()),
            ))
            .when(s.action != Action::Uninstall, |r| {
                r.child(primary(
                    "launch",
                    tr("Lancer Zanryo", "Launch Zanryo"),
                    Box::new(cx.listener(|this, _, _, cx| this.launch(cx))),
                ))
            }),
        Stage::Error => row
            .child(quiet(
                "close-err",
                tr("Fermer", "Close"),
                Box::new(|_, _, cx| cx.quit()),
            ))
            .when(
                s.mode != Mode::Blocked && s.error.is_none_or(|e| e.retryable()),
                |r| {
                    r.child(primary(
                        "retry",
                        tr("Réessayer", "Try again"),
                        Box::new(cx.listener(|this, _, _, cx| this.retry(cx))),
                    ))
                },
            ),
    }
}

fn open_after(s: &Installer, cx: &mut Context<Installer>) -> impl IntoElement {
    checkbox(
        "open-after",
        s.open_after,
        tr(
            "Ouvrir Zanryo à la fin de l'installation",
            "Open Zanryo when installation finishes",
        ),
        None,
        Box::new(cx.listener(|this, _, _, cx| {
            this.open_after = !this.open_after;
            cx.notify();
        })),
    )
}

fn options(s: &Installer, cx: &mut Context<Installer>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(checkbox(
            "startup",
            s.launch_at_startup,
            tr(
                "Lancer Zanryo au démarrage de Windows",
                "Start Zanryo with Windows",
            ),
            Some(tr(
                "Recommandé : les alertes ne partent que si Zanryo tourne.",
                "Recommended: alerts are only sent while Zanryo runs.",
            )),
            Box::new(cx.listener(|this, _, _, cx| {
                this.launch_at_startup = !this.launch_at_startup;
                cx.notify();
            })),
        ))
        .child(open_after(s, cx))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(12.))
                .text_color(c(TEXT_3))
                .child(icon("folder", 14., c(TEXT_3)))
                .child(div().min_w_0().flex_1().child(trf!(
                    "Installé pour vous seul, dans {}",
                    "Installed for you only, in {}",
                    FOLDER
                ))),
        )
}

fn card() -> gpui::Div {
    div()
        .w(px(460.))
        .p(px(16.))
        .rounded(px(10.))
        .border_1()
        .border_color(c(LINE))
        .bg(c(SURFACE))
        .flex()
        .flex_col()
        .gap(px(8.))
}

/// Zanryo est ouvert : rien ne part tant qu’il tourne. Un bouton pour vérifier à nouveau.
fn app_open_notice(state: AppState) -> impl IntoElement {
    let message = state.diagnostic().unwrap_or(ErrorKind::AppStatus);
    let text = crate::lang::UiError {
        kind: message,
        recovery: None,
    }
    .message();
    div()
        .w(px(460.))
        .px(px(14.))
        .py(px(10.))
        .rounded(px(10.))
        .bg(ca(0xe2a53b1f))
        .border_1()
        .border_color(ca(0xe2a53b55))
        .flex()
        .items_center()
        .gap(px(12.))
        .child(icon("alert", 16., c(0xe2a53b)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(12.5))
                .text_color(c(TEXT_2))
                .child(text),
        )
}

fn label(text: &'static str) -> impl IntoElement {
    div()
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(TEXT_3))
        .child(text)
}

fn confirm(s: &Installer, cx: &mut Context<Installer>) -> AnyElement {
    let body = match s.action {
        Action::Reset => card()
            .child(label(tr("EFFACÉ", "DELETED")))
            .child(item(tr("Vos sources, réglages et l'historique local", "Your sources, settings and local history"), c(BAD)))
            .child(item(
                tr(
                    "Le profil WebView2 complet, dont les préférences de l'interface",
                    "The entire WebView2 profile, including interface preferences",
                ),
                c(BAD),
            ))
            .child(item(
                tr(
                    "La clé du Hub et les destinations d'alerte du coffre Windows",
                    "The Hub key and alert destinations in the Windows credential vault",
                ),
                c(BAD),
            ))
            .child(label(tr("CONSERVÉ", "KEPT")))
            .child(item(
                tr(
                    "Le programme, vos connexions aux CLI et les données de votre Hub",
                    "The program, your CLI sign-ins and your Hub's data",
                ),
                c(OK),
            ))
            .child(div().h(px(2.)))
            .child(checkbox(
                "ack",
                s.acknowledged,
                tr(
                    "J'ai compris : ces données seront effacées définitivement.",
                    "I understand: this data will be deleted permanently.",
                ),
                None,
                Box::new(cx.listener(|this, _, _, cx| {
                    this.acknowledged = !this.acknowledged;
                    cx.notify();
                })),
            )),
        _ if s.stage == Stage::ConfirmErase => card()
            .child(label(tr("EFFACÉ", "DELETED")))
            .child(item(tr(
                "Sources, réglages, historique, profil WebView2 complet et clés Zanryo du coffre Windows.",
                "Sources, settings, history, the entire WebView2 profile, and Zanryo keys in the Windows vault.",
            ), c(BAD)))
            .child(checkbox(
                "ack-erase", s.acknowledged,
                tr("Je confirme la suppression définitive des données locales.", "I confirm permanent deletion of the local data."),
                None, Box::new(cx.listener(|this, _, _, cx| {
                    this.acknowledged = !this.acknowledged;
                    cx.notify();
                })),
            ))
            .child(item(kept_always(), c(OK))),
        _ => card()
            .child(item(tr(
                "Vos données locales seront conservées.",
                "Your local data will be kept.",
            ), c(OK)))
            .child(item(kept_always(), c(OK))),
    };
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(10.))
        .child(body)
        .when(s.app_state != AppState::Closed, |d| {
            d.child(app_open_notice(s.app_state))
        })
        .into_any_element()
}

/// Ce qui a été laissé en place parce que ce n’est pas à Zanryo.
fn kept(s: &Installer) -> AnyElement {
    if s.kept.is_empty() {
        return div().into_any_element();
    }
    let mut body = card().child(label(tr("ÉLÉMENTS CONSERVÉS", "ITEMS KEPT")));
    for path in s.kept.iter().take(3) {
        body = body.child(item(path.display().to_string(), c(TEXT_3)));
    }
    if s.kept.len() > 3 {
        body = body.child(item(
            trf!("et {} autres", "and {} more", s.kept.len() - 3),
            c(TEXT_3),
        ));
    }
    body.into_any_element()
}

fn maintenance_conflict(s: &Installer) -> bool {
    s.error
        .is_some_and(|error| error.kind == ErrorKind::Conflict)
}

fn migration(s: &Installer, cx: &mut Context<Installer>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(10.))
        .child(
            card()
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(if matches!(s.offer, Offer::Unavailable(_)) {
                            c(0xe2a53b)
                        } else {
                            c(TEXT_2)
                        })
                        .child(offer_line(s)),
                )
                .child(div().text_size(px(12.)).text_color(c(TEXT_3)).child(
                    if s.launch_at_startup {
                        tr(
                            "Démarrage avec Windows activé",
                            "Start with Windows enabled",
                        )
                    } else {
                        tr(
                            "Démarrage avec Windows désactivé",
                            "Start with Windows disabled",
                        )
                    },
                ))
                .child(open_after(s, cx)),
        )
        .when(s.app_state != AppState::Closed, |d| {
            d.child(app_open_notice(s.app_state))
        })
}

fn status_line(text: impl Into<gpui::SharedString>) -> impl IntoElement {
    let text: gpui::SharedString = text.into();
    div()
        .max_w(px(460.))
        .text_center()
        .text_size(px(12.))
        .text_color(c(TEXT_3))
        .child(text)
}

/// La fenêtre : tout au centre, une seule colonne (variante « Carte » retenue).
pub fn screen(s: &mut Installer, _window: &mut Window, cx: &mut Context<Installer>) -> AnyElement {
    let stage = s.stage;
    let round = |bg: u32, name: &'static str, tone: u32| {
        div()
            .size(px(64.))
            .rounded(px(32.))
            .bg(ca(bg))
            .flex()
            .items_center()
            .justify_center()
            .child(icon(name, 32., c(tone)))
            .into_any_element()
    };
    let compact = (s.show_options && stage == Stage::Welcome && s.mode == Mode::Install)
        || matches!(stage, Stage::Confirm | Stage::ConfirmErase)
        || (stage == Stage::Welcome && matches!(s.mode, Mode::Maintenance | Mode::Migration));
    let mark: AnyElement = match stage {
        Stage::Done => round(0x52c48b24, "check", OK),
        Stage::Error => round(0xf0555e22, "alert", BAD),
        _ => {
            let size = if compact { 44. } else { 72. };
            div()
                .size(px(size))
                .rounded_full()
                .shadow(vec![halo(48.)])
                .flex()
                .items_center()
                .justify_center()
                .child(logo(size))
                .into_any_element()
        }
    };
    let middle: AnyElement = match stage {
        Stage::Welcome if s.mode == Mode::Maintenance && maintenance_conflict(s) => {
            div().into_any_element()
        }
        Stage::Welcome if s.mode == Mode::Maintenance => div()
            .w(px(460.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .when_some(s.update().map(|r| r.desktop.version.clone()), |d, version| {
                d.child(choice(
                    "choose-update",
                    trf!("Mettre à jour vers {}", "Update to {}", version),
                    tr(
                        "Signée et vérifiée avant l'installation. Données conservées.",
                        "Signed and checked before installing. Your data is kept.",
                    ),
                    c(OK),
                    Box::new(cx.listener(|this, _, _, cx| this.install(cx))),
                ))
            })
            .child(choice(
                "choose-reset",
                tr("Réinitialiser Zanryo", "Reset Zanryo"),
                tr(
                    "Efface vos sources, réglages et clés enregistrées. Le programme reste installé.",
                    "Deletes your sources, settings and saved keys. The program stays installed.",
                ),
                c(ACCENT),
                Box::new(cx.listener(|this, _, _, cx| {
                    this.confirm(Action::Reset);
                    cx.notify();
                })),
            ))
            .child(choice(
                "choose-uninstall",
                tr("Désinstaller Zanryo", "Uninstall Zanryo"),
                tr(
                    "Retire le programme. Vos données restent, sauf si vous choisissez de les supprimer.",
                    "Removes the program. Your data stays unless you choose to delete it.",
                ),
                c(BAD),
                Box::new(cx.listener(|this, _, _, cx| {
                    this.confirm(Action::Uninstall);
                    cx.notify();
                })),
            ))
            .when_some(update_line(s), |d, line| {
                d.child(
                    div()
                        .pt(px(2.))
                        .text_center()
                        .text_size(px(12.))
                        .text_color(c(TEXT_3))
                        .child(line),
                )
            })
            .into_any_element(),
        Stage::Welcome if s.mode == Mode::Migration => migration(s, cx).into_any_element(),
        Stage::Welcome if s.show_options => div()
            .w(px(420.))
            .p(px(16.))
            .rounded(px(10.))
            .border_1()
            .border_color(c(LINE))
            .bg(c(SURFACE))
            .child(options(s, cx))
            .into_any_element(),
        Stage::Welcome => div()
            .max_w(px(460.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .text_center()
            .text_size(px(12.))
            .child(
                div()
                    .text_color(if matches!(s.offer, Offer::Unavailable(_)) { c(0xe2a53b) } else { c(TEXT_2) })
                    .child(offer_line(s)),
            )
            .child(div().text_color(c(TEXT_3)).child(installer_line()))
            .into_any_element(),
        Stage::Download | Stage::Verify | Stage::Install => div()
            .w(px(380.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(bar(
                "card-bar",
                (stage == Stage::Download).then_some(s.progress),
                6.,
                c(SURFACE_2),
            ))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(px(12.))
                    .text_color(c(TEXT_3))
                    .child(match stage {
                        Stage::Download => tr("Étape 1 sur 3", "Step 1 of 3"),
                        Stage::Verify => tr("Étape 2 sur 3", "Step 2 of 3"),
                        _ => tr("Étape 3 sur 3", "Step 3 of 3"),
                    })
                    .child(if stage == Stage::Download {
                        format!("{} %", (s.progress * 100.).round())
                    } else {
                        String::new()
                    }),
            )
            .into_any_element(),
        Stage::Confirm | Stage::ConfirmErase => confirm(s, cx),
        Stage::Working => {
            let total = s.steps.len().max(1);
            div()
                .w(px(380.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(bar(
                    "work-bar",
                    Some((s.step as f32 + 0.5) / total as f32),
                    6.,
                    c(SURFACE_2),
                ))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(c(TEXT_3))
                        .child(trf!("Étape {} sur {}", "Step {} of {}", s.step + 1, total)),
                )
                .into_any_element()
        }
        Stage::Done if s.mode == Mode::Migration => div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .child(kept(s))
            .when(!s.status.is_empty(), |d| d.child(status_line(s.status.clone())))
            .into_any_element(),
        Stage::Done => kept(s),
        Stage::Error => div()
            .when_some(s.error.and_then(|error| error.recovery_message()), |d, message| {
                d.child(status_line(message))
            })
            .into_any_element(),
    };
    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(linear_gradient(
            180.,
            linear_color_stop(c(0x14121a), 0.),
            linear_color_stop(c(RAIL), 1.),
        ))
        .child(titlebar(None))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(14.))
                .pb(px(20.))
                // L'avertissement « Zanryo est ouvert » remplace le logo quand il est affiché.
                .when(
                    !(s.app_state != AppState::Closed
                        && (matches!(stage, Stage::Confirm | Stage::ConfirmErase)
                            || (stage == Stage::Welcome && s.mode == Mode::Migration))),
                    |d| d.child(mark),
                )
                .child(
                    div()
                        .mt(px(6.))
                        .font_family(FONT_DISPLAY)
                        .text_size(px(26.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(heading(s)),
                )
                .when(
                    !(s.show_options && stage == Stage::Welcome && s.mode == Mode::Install),
                    |d| {
                        d.child(
                            div()
                                .max_w(px(460.))
                                .text_center()
                                .text_size(px(13.5))
                                .text_color(c(TEXT_2))
                                .child(detail(s)),
                        )
                    },
                )
                .child(div().mt(px(6.)).child(middle))
                .child(div().mt(px(10.)).child(actions(s, cx))),
        )
        .into_any_element()
}
