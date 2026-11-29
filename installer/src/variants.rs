//! Les trois variantes de la fenêtre. Mêmes textes, mêmes étapes ; seule la mise en scène change.
//!
//! Apostrophes droites dans les textes : le retour à la ligne de gpui 0.2.2 coupe sur « ’ »
//! (U+2019), qu'il ne compte pas comme une lettre, et écrirait « n / ’a ».
use crate::{
    Installer,
    flow::{self, Stage},
    theme::*,
    widgets::*,
};
use gpui::{
    AnyElement, BoxShadow, Context, FontWeight, IntoElement, Window, div, linear_color_stop,
    linear_gradient, point, prelude::*, px,
};

const TAGLINE: &str = "Ce qu'il vous reste sur Codex, Claude, Antigravity et Grok, d'un coup d'œil.";
const META: &str = "Version 0.1.0 · 3,3 Mo · publiée sur GitHub";
const FOLDER: &str = "%LOCALAPPDATA%\\Zanryo";

fn heading(stage: Stage) -> &'static str {
    match stage {
        Stage::Welcome => "Installer Zanryo",
        Stage::Download => "Téléchargement…",
        Stage::Verify => "Vérification de la signature…",
        Stage::Install => "Installation…",
        Stage::Done => "Zanryo est installé",
        Stage::Error => "Le téléchargement n'a pas abouti",
    }
}

fn detail(s: &Installer) -> String {
    match s.stage {
        Stage::Welcome => TAGLINE.into(),
        Stage::Download => flow::downloaded_label(s.progress),
        Stage::Verify => "Zanryo n'installe que des versions signées par son auteur.".into(),
        Stage::Install => "Quelques secondes, sans redémarrage.".into(),
        Stage::Done => "Il vous attend dans la zone de notification, près de l'horloge.".into(),
        Stage::Error => "Vérifiez votre connexion à Internet, puis réessayez. Rien n'a été installé.".into(),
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
fn actions(s: &Installer, cx: &mut Context<Installer>, center: bool, with_options: bool) -> impl IntoElement {
    let row = div().flex().items_center().gap(px(10.)).when(center, |d| d.justify_center());
    match s.stage {
        Stage::Welcome => row
            .when(with_options, |r| r.child(quiet(
                "options",
                if s.show_options { "Masquer les options" } else { "Options" },
                Box::new(cx.listener(|this, _, _, cx| {
                    this.show_options = !this.show_options;
                    cx.notify();
                })),
            )))
            .child(primary(
                "install",
                "Installer",
                Box::new(cx.listener(|this, _, _, cx| this.run_from(Stage::Download, cx))),
            )),
        Stage::Download | Stage::Verify | Stage::Install => row.child(quiet(
            "cancel",
            "Annuler",
            Box::new(cx.listener(|this, _, _, cx| this.run_from(Stage::Welcome, cx))),
        )),
        Stage::Done => row
            .child(quiet("close-done", "Fermer", Box::new(|_, _, cx| cx.quit())))
            .child(primary("launch", "Lancer Zanryo", Box::new(|_, _, cx| cx.quit()))),
        Stage::Error => row
            .child(quiet("close-err", "Fermer", Box::new(|_, _, cx| cx.quit())))
            .child(primary(
                "retry",
                "Réessayer",
                Box::new(cx.listener(|this, _, _, cx| this.run_from(Stage::Download, cx))),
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

/// Étapes réelles du parcours, avec leur état.
fn steps(s: &Installer) -> impl IntoElement {
    let rows = [
        (Stage::Download, "Télécharger la dernière version"),
        (Stage::Verify, "Vérifier la signature"),
        (Stage::Install, "Installer pour cet utilisateur"),
    ];
    let order = |st: Stage| match st {
        Stage::Welcome | Stage::Error => 0,
        Stage::Download => 1,
        Stage::Verify => 2,
        Stage::Install => 3,
        Stage::Done => 4,
    };
    let now = order(s.stage);
    let mut list = div().flex().flex_col().gap(px(10.));
    for (stage, label) in rows {
        let me = order(stage);
        let (mark, ink): (AnyElement, u32) = if now > me {
            (icon("check", 16., c(OK)).into_any_element(), TEXT_2)
        } else if now == me {
            (spinner("step-spin", 16., c(ACCENT_HI)).into_any_element(), TEXT)
        } else {
            (
                div()
                    .size(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().size(px(6.)).rounded(px(3.)).bg(c(LINE_2)))
                    .into_any_element(),
                TEXT_3,
            )
        };
        let extra = (now == me && stage == Stage::Download).then(|| flow::downloaded_label(s.progress));
        list = list.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .text_size(px(13.))
                .text_color(c(ink))
                .child(mark)
                .child(div().flex_1().child(label))
                .when_some(extra, |d, e| d.child(div().text_size(px(12.)).text_color(c(TEXT_3)).child(e))),
        );
    }
    list
}

// ——— A · Carte : tout au centre, une seule colonne ———
pub fn card(s: &mut Installer, _window: &mut Window, cx: &mut Context<Installer>) -> AnyElement {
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
            let size = if s.show_options && stage == Stage::Welcome { 44. } else { 72. };
            div()
                .size(px(size))
                .rounded(px(20.))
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
                    .child(format!("{} %", (stage.overall(s.progress) * 100.).round())),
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
                .child(div().mt(px(10.)).child(actions(s, cx, true, true))),
        )
        .into_any_element()
}

// ——— B · Anneau : la jauge de l’application porte l’avancement ———
pub fn ring(s: &mut Installer, _window: &mut Window, cx: &mut Context<Installer>) -> AnyElement {
    let stage = s.stage;
    let overall = stage.overall(s.progress);
    let (track, fill) = match stage {
        Stage::Error => (c(SURFACE_2), c(BAD)),
        Stage::Done => (c(SURFACE_2), c(OK)),
        _ => (c(SURFACE_2), c(ACCENT)),
    };
    let center: AnyElement = match stage {
        Stage::Welcome => logo(64.).into_any_element(),
        Stage::Done => icon("check", 44., c(OK)).into_any_element(),
        Stage::Error => icon("alert", 44., c(BAD)).into_any_element(),
        _ => div()
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .font_family(FONT_DISPLAY)
                    .text_size(px(30.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{}", (overall * 100.).round())),
            )
            .child(div().text_size(px(11.)).text_color(c(TEXT_3)).child("%"))
            .into_any_element(),
    };
    let progress_shown = if stage == Stage::Error { 1.0 } else { overall };
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(titlebar(Some("Installer Zanryo")))
        .child(
            div()
                .flex_1()
                .flex()
                .items_center()
                .gap(px(36.))
                .px(px(44.))
                .pb(px(24.))
                .child(
                    div()
                        .relative()
                        .size(px(176.))
                        .flex_none()
                        .child(gauge_ring(progress_shown, 176., 9., track, fill))
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(center),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .text_size(px(23.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(heading(stage)),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(c(TEXT_2))
                                .child(match stage {
                                    Stage::Download | Stage::Verify | Stage::Install => TAGLINE.to_string(),
                                    _ => detail(s),
                                }),
                        )
                        .child(div().h(px(1.)).my(px(6.)).bg(c(LINE)))
                        .child(match stage {
                            Stage::Welcome if s.show_options => options(s, cx).into_any_element(),
                            Stage::Welcome => div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .text_size(px(12.))
                                .text_color(c(TEXT_3))
                                .child(icon("shield", 15., c(TEXT_3)))
                                .child(META)
                                .into_any_element(),
                            Stage::Error => div()
                                .text_size(px(12.))
                                .text_color(c(TEXT_3))
                                .child("Erreur réseau : délai dépassé en contactant github.com.")
                                .into_any_element(),
                            _ => steps(s).into_any_element(),
                        })
                        .child(div().mt(px(14.)).flex().justify_end().child(actions(s, cx, false, true))),
                ),
        )
        .into_any_element()
}

// ——— C · Volet : identité à gauche, déroulé à droite, avancement au ras du bas ———
pub fn panel(s: &mut Installer, _window: &mut Window, cx: &mut Context<Installer>) -> AnyElement {
    let stage = s.stage;
    let left = div()
        .w(px(220.))
        .h_full()
        .flex_none()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(14.))
        .bg(linear_gradient(
            165.,
            linear_color_stop(c(0x2b1824), 0.),
            linear_color_stop(c(0x121218), 1.),
        ))
        .border_r_1()
        .border_color(c(LINE))
        .child(div().rounded(px(24.)).shadow(vec![halo(60.)]).child(logo(92.)))
        .child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::BOLD)
                .text_color(c(TEXT))
                .child("Z A N R Y O"),
        )
        .child(div().text_size(px(11.5)).text_color(c(TEXT_3)).child("Version 0.1.0"));

    let busy = stage.busy();
    let body: AnyElement = match stage {
        Stage::Welcome => div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(options(s, cx))
            .into_any_element(),
        Stage::Download | Stage::Verify | Stage::Install => steps(s).into_any_element(),
        Stage::Done => div()
            .flex()
            .items_center()
            .gap(px(10.))
            .text_size(px(13.))
            .text_color(c(OK))
            .child(icon("check", 18., c(OK)))
            .child("Raccourci ajouté au menu Démarrer")
            .into_any_element(),
        Stage::Error => div()
            .flex()
            .items_center()
            .gap(px(10.))
            .text_size(px(13.))
            .text_color(c(BAD))
            .child(icon("alert", 18., c(BAD)))
            .child("Délai dépassé en contactant github.com")
            .into_any_element(),
    };

    let right = div()
        .flex_1()
        .min_w_0()
        .h_full()
        .relative()
        .flex()
        .flex_col()
        .pt(px(54.))
        .px(px(36.))
        .pb(px(28.))
        .gap(px(10.))
        .child(
            div()
                .text_size(px(11.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(ACCENT_HI))
                .child(match stage {
                    Stage::Welcome => "PRÊT À INSTALLER",
                    Stage::Done => "TERMINÉ",
                    Stage::Error => "INTERROMPU",
                    _ => "EN COURS",
                }),
        )
        .child(
            div()
                .font_family(FONT_DISPLAY)
                .text_size(px(24.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(heading(stage)),
        )
        .child(div().text_size(px(13.)).text_color(c(TEXT_2)).child(match stage {
            // La taille téléchargée est déjà sur la ligne de l'étape.
            Stage::Download => "Depuis les versions publiées de Zanryo sur GitHub.".to_string(),
            _ => detail(s),
        }))
        .child(div().mt(px(14.)).child(body))
        .child(div().flex_1())
        .child(div().flex().justify_end().child(actions(s, cx, false, false)))
        .when(busy, |d| {
            d.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .child(bar(
                        "panel-bar",
                        (stage == Stage::Download).then_some(s.progress),
                        3.,
                        c(SURFACE_2),
                    )),
            )
        });

    div()
        .size_full()
        .relative()
        .flex()
        .child(left)
        .child(right)
        .child(div().absolute().top_0().left_0().right_0().child(titlebar(None)))
        .into_any_element()
}
