//! La fenêtre de l'installeur, étape par étape.
//!
//! Apostrophes droites dans les textes : le retour à la ligne de gpui 0.2.2 coupe sur « ’ »
//! (U+2019), qu'il ne compte pas comme une lettre, et écrirait « n / ’a ».
use crate::{Installer, flow::Stage, theme::*, widgets::*};
use gpui::{
    AnyElement, BoxShadow, Context, FontWeight, IntoElement, Window, div, linear_color_stop,
    linear_gradient, point, prelude::*, px,
};

const TAGLINE: &str =
    "Ce qu'il vous reste sur Codex, Claude, Antigravity et Grok, d'un coup d'œil.";
const META: &str = concat!(
    "Version ",
    env!("CARGO_PKG_VERSION"),
    " · Windows x64 · intégrité SHA-256"
);
const FOLDER: &str = "%LOCALAPPDATA%\\Programs\\Zanryo";

fn heading(stage: Stage) -> &'static str {
    match stage {
        Stage::Welcome => "Installer Zanryo",
        Stage::Download => "Téléchargement…",
        Stage::Verify => "Vérification du paquet…",
        Stage::Install => "Installation…",
        Stage::Done => "Zanryo est installé",
        Stage::Error => "Installation interrompue",
    }
}

fn detail(s: &Installer) -> String {
    if !s.status.is_empty() {
        return s.status.clone();
    }
    match s.stage {
        Stage::Welcome => TAGLINE.into(),
        Stage::Download => "Connexion à GitHub…".into(),
        Stage::Verify => {
            "Vérification SHA-256 et extraction sécurisée. Exécutables non signés.".into()
        }
        Stage::Install => "Installation et raccourcis pour cet utilisateur…".into(),
        Stage::Done => "Installation terminée. Vos données personnelles sont conservées.".into(),
        Stage::Error => "Installation non terminée. Vous pouvez réessayer.".into(),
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

/// Boutons de l’étape, alignés à droite (ou centrés pour la variante A).
fn actions(s: &Installer, cx: &mut Context<Installer>) -> impl IntoElement {
    let row = div().flex().items_center().justify_center().gap(px(10.));
    match s.stage {
        Stage::Welcome => row
            .child(quiet(
                "options",
                if s.show_options {
                    "Masquer les options"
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
                "Installer",
                Box::new(cx.listener(|this, _, _, cx| this.install(cx))),
            )),
        Stage::Download | Stage::Verify | Stage::Install => row.child(quiet(
            "cancel",
            "Annuler",
            Box::new(cx.listener(|this, _, _, cx| this.cancel(cx))),
        )),
        Stage::Done => row
            .child(quiet(
                "close-done",
                "Fermer",
                Box::new(|_, _, cx| cx.quit()),
            ))
            .child(primary(
                "launch",
                "Lancer Zanryo",
                Box::new(cx.listener(|this, _, _, cx| this.launch(cx))),
            )),
        Stage::Error => row
            .child(quiet("close-err", "Fermer", Box::new(|_, _, cx| cx.quit())))
            .child(primary(
                "retry",
                "Réessayer",
                Box::new(cx.listener(|this, _, _, cx| this.install(cx))),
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
            "Lancer Zanryo au démarrage de Windows",
            Some("Recommandé : les alertes ne partent que si Zanryo tourne."),
            Box::new(cx.listener(|this, _, _, cx| {
                this.launch_at_startup = !this.launch_at_startup;
                cx.notify();
            })),
        ))
        .child(checkbox(
            "open-after",
            s.open_after,
            "Ouvrir Zanryo à la fin de l'installation",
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
                .child(format!("Installé pour vous seul, dans {FOLDER}")),
        )
}

/// La fenêtre : tout au centre, une seule colonne (variante « Carte » retenue).
pub fn screen(s: &mut Installer, _window: &mut Window, cx: &mut Context<Installer>) -> AnyElement {
    let stage = s.stage;
    let mark: AnyElement = match stage {
        Stage::Done => div()
            .size(px(64.))
            .rounded(px(32.))
            .bg(ca(0x52c48b24))
            .flex()
            .items_center()
            .justify_center()
            .child(icon("check", 32., c(OK)))
            .into_any_element(),
        Stage::Error => div()
            .size(px(64.))
            .rounded(px(32.))
            .bg(ca(0xf0555e22))
            .flex()
            .items_center()
            .justify_center()
            .child(icon("alert", 32., c(BAD)))
            .into_any_element(),
        _ => {
            let size = if s.show_options && stage == Stage::Welcome {
                44.
            } else {
                72.
            };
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
    let compact = s.show_options && stage == Stage::Welcome;
    let middle: AnyElement = match stage {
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
            .text_size(px(12.))
            .text_color(c(TEXT_3))
            .child(META)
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
                        Stage::Download => "Étape 1 sur 3",
                        Stage::Verify => "Étape 2 sur 3",
                        _ => "Étape 3 sur 3",
                    })
                    .child(if stage == Stage::Download {
                        format!("{} %", (s.progress * 100.).round())
                    } else {
                        String::new()
                    }),
            )
            .into_any_element(),
        _ => div().into_any_element(),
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
                .child(mark)
                .child(
                    div()
                        .mt(px(6.))
                        .font_family(FONT_DISPLAY)
                        .text_size(px(26.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(heading(stage)),
                )
                .when(!compact, |d| {
                    d.child(
                        div()
                            .max_w(px(400.))
                            .text_center()
                            .text_size(px(13.5))
                            .text_color(c(TEXT_2))
                            .child(detail(s)),
                    )
                })
                .child(div().mt(px(6.)).child(middle))
                .child(div().mt(px(10.)).child(actions(s, cx))),
        )
        .into_any_element()
}
