//! La fenêtre de l'installeur, étape par étape : installation, maintenance (réinitialisation) et
//! désinstallation partagent la même carte centrée.
//!
//! Apostrophes droites dans les textes : le retour à la ligne de gpui 0.2.2 coupe sur « ’ »
//! (U+2019), qu'il ne compte pas comme une lettre, et écrirait « n / ’a ».
use crate::{
    Installer, Mode,
    flow::{Action, Offer, Stage},
    lang::tr,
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
    if crate::lang::en() { format!("{mb:.1} MB") } else { format!("{mb:.1} Mo").replace('.', ",") }
}
/// Ce que le canal signé propose, sous l’accueil.
fn offer_line(s: &Installer) -> String {
    match &s.offer {
        Offer::Checking => tr("Recherche de la dernière version signée…", "Looking for the latest signed version…").into(),
        Offer::Ready(r) => trf!(
            "Zanryo {} · {} · publication signée",
            "Zanryo {} · {} · signed release",
            r.desktop.version,
            megabytes(r.desktop.size)
        ),
        #[cfg(target_os = "linux")]
        Offer::Local(b) => trf!(
            "Zanryo {} · {} · build local",
            "Zanryo {} · {} · local build",
            b.version,
            megabytes(b.size)
        ),
        Offer::Unavailable(e) => e.clone(),
    }
}
/// L’installeur a sa propre version, distincte de celle de Zanryo Desktop.
#[cfg(windows)]
fn installer_line() -> &'static str {
    tr(
        concat!("Installeur ", env!("CARGO_PKG_VERSION"), " · Windows x64 · pour vous seul"),
        concat!("Installer ", env!("CARGO_PKG_VERSION"), " · Windows x64 · for you only"),
    )
}
#[cfg(not(windows))]
fn installer_line() -> &'static str {
    tr(
        concat!("Installeur ", env!("CARGO_PKG_VERSION"), " · Linux x64 · pour vous seul"),
        concat!("Installer ", env!("CARGO_PKG_VERSION"), " · Linux x64 · for you only"),
    )
}
/// Ligne d’état de la mise à jour, sous les choix de la maintenance.
fn update_line(s: &Installer) -> Option<String> {
    match &s.offer {
        Offer::Checking => Some(tr("Recherche d'une mise à jour signée…", "Looking for a signed update…").into()),
        _ if s.update().is_some() => None,
        Offer::Ready(r) => Some(trf!(
            "À jour : {} est la dernière version publiée.",
            "Up to date: {} is the latest published version.",
            r.desktop.version
        )),
        #[cfg(target_os = "linux")]
        Offer::Local(b) => Some(trf!(
            "Build local : {} (pas plus récent que la version installée).",
            "Local build: {} (not newer than the installed version).",
            b.version
        )),
        Offer::Unavailable(e) => Some(trf!("Mise à jour indisponible : {}", "Update unavailable: {}", e)),
    }
}
#[cfg(windows)]
const FOLDER: &str = "%LOCALAPPDATA%\\Programs\\Zanryo";
#[cfg(not(windows))]
const FOLDER: &str = "~/.local/share/zanryo";

#[cfg(windows)]
fn update_hint() -> &'static str {
    tr(
        "Signée et vérifiée avant l'installation. Données conservées.",
        "Signed and checked before installing. Your data is kept.",
    )
}
#[cfg(not(windows))]
fn update_hint() -> &'static str {
    tr("Depuis le build local. Données conservées.", "From the local build. Your data is kept.")
}
#[cfg(windows)]
fn verify_detail() -> &'static str {
    tr(
        "Vérification SHA-256 et extraction sécurisée. Exécutables non signés.",
        "SHA-256 check and safe extraction. Executables are unsigned.",
    )
}
#[cfg(not(windows))]
fn verify_detail() -> &'static str {
    tr(
        "Copie du build local dans un dossier de préparation.",
        "Copying the local build to a staging folder.",
    )
}

/// Ce que la désinstallation retire, en plus des fichiers.
#[cfg(windows)]
fn uninstall_detail() -> &'static str {
    tr(
        "Le programme, ses raccourcis et son inscription dans Windows seront retirés.",
        "The program, its shortcuts and its Windows registration will be removed.",
    )
}
#[cfg(not(windows))]
fn uninstall_detail() -> &'static str {
    tr(
        "Le programme et ses raccourcis (menu des applications, ouverture de session) seront retirés.",
        "The program and its shortcuts (application menu, login) will be removed.",
    )
}
#[cfg(windows)]
fn startup_label() -> &'static str {
    tr("Lancer Zanryo au démarrage de Windows", "Start Zanryo with Windows")
}
#[cfg(not(windows))]
fn startup_label() -> &'static str {
    tr("Lancer Zanryo à l'ouverture de session", "Start Zanryo when you log in")
}
#[cfg(windows)]
fn vault_line() -> &'static str {
    tr(
        "La clé du Hub et les destinations d'alerte du coffre Windows",
        "The Hub key and alert destinations in the Windows credential vault",
    )
}
#[cfg(not(windows))]
fn vault_line() -> &'static str {
    tr(
        "La clé du Hub et les destinations d'alerte du trousseau Linux",
        "The Hub key and alert destinations in the Linux keyring",
    )
}
#[cfg(windows)]
fn remove_data_hint() -> &'static str {
    tr(
        "Sources, réglages, historique, préférences et clés du coffre Windows. Sans cette option, tout est conservé pour une prochaine installation.",
        "Sources, settings, history, preferences and keys in the Windows credential vault. Without this option, everything is kept for a future installation.",
    )
}
#[cfg(not(windows))]
fn remove_data_hint() -> &'static str {
    tr(
        "Sources, réglages, historique, préférences et clés du trousseau Linux. Sans cette option, tout est conservé pour une prochaine installation.",
        "Sources, settings, history, preferences and keys in the Linux keyring. Without this option, everything is kept for a future installation.",
    )
}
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
        (Stage::Welcome, _) => tr("Installer Zanryo", "Install Zanryo"),
        (Stage::Download, _) => tr("Téléchargement…", "Downloading…"),
        (Stage::Verify, _) => tr("Vérification du paquet…", "Checking the package…"),
        (Stage::Install, _) => tr("Installation…", "Installing…"),
        (Stage::Confirm, Action::Reset) => tr("Réinitialiser Zanryo ?", "Reset Zanryo?"),
        (Stage::Confirm, _) => tr("Désinstaller Zanryo ?", "Uninstall Zanryo?"),
        (Stage::Working, Action::Reset) => tr("Réinitialisation…", "Resetting…"),
        (Stage::Working, _) => tr("Désinstallation…", "Uninstalling…"),
        (Stage::Done, Action::Install) => tr("Zanryo est installé", "Zanryo is installed"),
        (Stage::Done, Action::Reset) => tr("Zanryo est réinitialisé", "Zanryo has been reset"),
        (Stage::Done, Action::Uninstall) => tr("Zanryo est désinstallé", "Zanryo is uninstalled"),
        (Stage::Error, Action::Install) => tr("Installation interrompue", "Installation stopped"),
        (Stage::Error, Action::Reset) => tr("Réinitialisation interrompue", "Reset stopped"),
        (Stage::Error, Action::Uninstall) => {
            tr("Désinstallation interrompue", "Uninstallation stopped")
        }
    }
}

fn detail(s: &Installer) -> String {
    if !s.status.is_empty() {
        return s.status.clone();
    }
    match (s.stage, s.action) {
        (Stage::Welcome, _) if s.mode == Mode::Maintenance => {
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
        (Stage::Welcome, _) => tagline().into(),
        (Stage::Download, _) => tr("Connexion à GitHub…", "Connecting to GitHub…").into(),
        (Stage::Verify, _) => verify_detail().into(),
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
        (Stage::Confirm, _) => uninstall_detail().into(),
        (Stage::Working, _) => s.steps.get(s.step).copied().unwrap_or_default().into(),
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
        (Stage::Done, _) if s.remove_data => tr(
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
            .when(s.offer.available() && s.update().is_none(), |r| {
                r.child(quiet(
                    "reinstall",
                    tr("Réinstaller", "Reinstall"),
                    Box::new(cx.listener(|this, _, _, cx| this.install(cx))),
                ))
            })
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
        Stage::Confirm => {
            let (id, label, enabled) = match s.action {
                Action::Reset => (
                    "do-reset",
                    tr("Réinitialiser", "Reset"),
                    s.acknowledged && !s.app_open,
                ),
                _ => ("do-uninstall", tr("Désinstaller", "Uninstall"), !s.app_open),
            };
            row.child(quiet(
                "back",
                tr("Annuler", "Cancel"),
                Box::new(cx.listener(|this, _, _, cx| this.back(cx))),
            ))
            .child(danger(
                id,
                label,
                enabled,
                Box::new(cx.listener(|this, _, _, cx| match this.action {
                    Action::Reset => this.reset(cx),
                    _ => this.uninstall(cx),
                })),
            ))
        }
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
            .child(primary(
                "retry",
                tr("Réessayer", "Try again"),
                Box::new(cx.listener(|this, _, _, cx| this.retry(cx))),
            )),
    }
}

fn options(s: &Installer, cx: &mut Context<Installer>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(checkbox(
            "startup",
            s.launch_at_startup,
            startup_label(),
            Some(tr(
                "Recommandé : les alertes ne partent que si Zanryo tourne.",
                "Recommended: alerts are only sent while Zanryo runs.",
            )),
            Box::new(cx.listener(|this, _, _, cx| {
                this.launch_at_startup = !this.launch_at_startup;
                cx.notify();
            })),
        ))
        .child(checkbox(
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
        ))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(12.))
                .text_color(c(TEXT_3))
                .child(icon("folder", 14., c(TEXT_3)))
                .child(trf!(
                    "Installé pour vous seul, dans {}",
                    "Installed for you only, in {}",
                    FOLDER
                )),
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
fn app_open_notice(cx: &mut Context<Installer>) -> impl IntoElement {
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
                .child(tr(
                    "Zanryo est ouvert. Quittez-le depuis la zone de notification (clic droit, « Quitter Zanryo »).",
                    "Zanryo is running. Quit it from the notification area (right-click, “Quit Zanryo”).",
                )),
        )
        .child(quiet(
            "recheck",
            tr("Vérifier", "Check again"),
            Box::new(cx.listener(|this, _, _, cx| this.recheck(cx))),
        ))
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
                    "Les préférences de l'interface (langue, jauges, fenêtres masquées)",
                    "Interface preferences (language, gauges, hidden windows)",
                ),
                c(BAD),
            ))
            .child(item(vault_line(), c(BAD)))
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
        _ => card()
            .child(checkbox(
                "remove-data",
                s.remove_data,
                tr("Supprimer également mes données locales", "Also delete my local data"),
                Some(remove_data_hint()),
                Box::new(cx.listener(|this, _, _, cx| {
                    this.remove_data = !this.remove_data;
                    cx.notify();
                })),
            ))
            .child(div().h(px(4.)))
            .child(item(kept_always(), c(OK))),
    };
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(10.))
        .child(body)
        .when(s.app_open, |d| d.child(app_open_notice(cx)))
        .into_any_element()
}

/// Ce qui a été laissé en place parce que ce n’est pas à Zanryo.
fn kept(s: &Installer) -> AnyElement {
    if s.kept.is_empty() {
        return div().into_any_element();
    }
    let mut body = card().child(label(tr(
        "LAISSÉS EN PLACE (NE VIENNENT PAS DE ZANRYO)",
        "LEFT IN PLACE (NOT FROM ZANRYO)",
    )));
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
        || stage == Stage::Confirm
        || (stage == Stage::Welcome && s.mode == Mode::Maintenance);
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
        Stage::Welcome if s.mode == Mode::Maintenance => div()
            .w(px(460.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .when_some(s.update(), |d, version| {
                d.child(choice(
                    "choose-update",
                    trf!("Mettre à jour vers {}", "Update to {}", version),
                    update_hint(),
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
                        // Linux : pas de téléchargement, deux étapes seulement.
                        #[cfg(not(windows))]
                        Stage::Verify => tr("Étape 1 sur 2", "Step 1 of 2"),
                        #[cfg(not(windows))]
                        _ => tr("Étape 2 sur 2", "Step 2 of 2"),
                        #[cfg(windows)]
                        Stage::Download => tr("Étape 1 sur 3", "Step 1 of 3"),
                        #[cfg(windows)]
                        Stage::Verify => tr("Étape 2 sur 3", "Step 2 of 3"),
                        #[cfg(windows)]
                        _ => tr("Étape 3 sur 3", "Step 3 of 3"),
                    })
                    .child(if stage == Stage::Download {
                        format!("{} %", (s.progress * 100.).round())
                    } else {
                        String::new()
                    }),
            )
            .into_any_element(),
        Stage::Confirm => confirm(s, cx),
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
        Stage::Done => kept(s),
        Stage::Error if s.action != Action::Install => div()
            .max_w(px(460.))
            .text_center()
            .text_size(px(12.))
            .text_color(c(TEXT_3))
            .child(tr(
                "Ce qui est déjà fait le reste ; réessayer reprend là où ça s'est arrêté.",
                "What is done stays done; trying again resumes where it stopped.",
            ))
            .into_any_element(),
        Stage::Error => div().into_any_element(),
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
        .child(titlebar(
            None,
            // Fermer pendant un travail demande l’annulation et attend, comme sous Windows.
            Box::new(cx.listener(|this, _, window, cx| {
                if this.busy.load(std::sync::atomic::Ordering::SeqCst) {
                    this.cancel(cx);
                } else {
                    window.remove_window();
                }
            })),
        ))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(14.))
                .pb(px(20.))
                // L’avertissement « Zanryo est ouvert » prend la place du logo sur la confirmation.
                .when(!(stage == Stage::Confirm && s.app_open), |d| d.child(mark))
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
