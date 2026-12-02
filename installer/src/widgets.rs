//! Petits éléments partagés par les variantes : boutons, case à cocher, anneau, barre, barre de titre.
use crate::theme::*;
use gpui::{
    Animation, AnimationExt as _, AnyElement, App, ClickEvent, ElementId, FontWeight, Hsla,
    ImageSource, IntoElement, RenderImage, Window, WindowControlArea, div, img, prelude::*, px,
    svg,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    sync::Arc,
    time::Duration,
};

pub type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

pub fn icon(name: &'static str, size: f32, color: Hsla) -> impl IntoElement {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(size))
        .flex_none()
        .text_color(color)
}

thread_local! {
    /// Facteur d'échelle de l'écran, relevé à chaque rendu.
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
    /// Logos déjà redimensionnés, par taille en pixels physiques.
    static LOGOS: RefCell<HashMap<u32, Arc<RenderImage>>> = RefCell::new(HashMap::new());
}

pub fn set_scale(scale: f32) {
    SCALE.with(|s| s.set(scale));
}

/// Le logo, net à toutes les tailles.
///
/// gpui 0.2.2 réduit les images sur le GPU en bilinéaire, sans mipmaps : un PNG de 640 px affiché
/// à 72 px y perd ses courbes en escalier. On le réduit donc nous-mêmes (Lanczos, alpha prémultiplié
/// pour éviter un liseré sombre) à la taille exacte en pixels physiques, que gpui affiche alors 1:1.
pub fn logo(size: f32) -> impl IntoElement {
    let physical = (size * SCALE.with(Cell::get)).round().max(1.0) as u32;
    let image = LOGOS.with(|cache| {
        cache
            .borrow_mut()
            .entry(physical)
            .or_insert_with(|| Arc::new(resized_logo(physical)))
            .clone()
    });
    img(ImageSource::Render(image)).size(px(size)).flex_none()
}

fn resized_logo(physical: u32) -> RenderImage {
    let source = image::load_from_memory_with_format(
        include_bytes!("../assets/zanryo-mark.png"),
        image::ImageFormat::Png,
    )
    .expect("logo embarqué valide")
    .into_rgba32f();
    // Prémultiplier avant de filtrer : les pixels transparents n'assombrissent plus les bords.
    let mut pre = source;
    for p in pre.pixels_mut() {
        let a = p[3];
        p[0] *= a;
        p[1] *= a;
        p[2] *= a;
    }
    let small = image::imageops::resize(
        &pre,
        physical,
        physical,
        image::imageops::FilterType::Lanczos3,
    );
    let mut out = image::RgbaImage::new(physical, physical);
    for (o, p) in out.pixels_mut().zip(small.pixels()) {
        let a = p[3].clamp(0.0, 1.0);
        let un = |v: f32| {
            if a > 0.0 {
                (v / a).clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        // gpui attend du BGRA.
        *o = image::Rgba([
            (un(p[2]) * 255.0).round() as u8,
            (un(p[1]) * 255.0).round() as u8,
            (un(p[0]) * 255.0).round() as u8,
            (a * 255.0).round() as u8,
        ]);
    }
    RenderImage::new(vec![image::Frame::new(out)])
}

/// Bouton principal rose, comme `.btn.primary` de l’application.
pub fn primary(
    id: impl Into<ElementId>,
    label: &'static str,
    on_click: OnClick,
) -> impl IntoElement {
    div()
        .id(id)
        .h(px(38.))
        .px(px(20.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .bg(c(ACCENT))
        .hover(|s| s.bg(c(ACCENT_HI)))
        .text_color(c(ACCENT_INK))
        .text_size(px(13.5))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .child(label)
        .on_click(on_click)
}

/// Bouton discret, comme `.btn` de l’application.
pub fn quiet(id: impl Into<ElementId>, label: &'static str, on_click: OnClick) -> impl IntoElement {
    div()
        .id(id)
        .h(px(38.))
        .px(px(16.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .border_1()
        .border_color(c(LINE_2))
        .bg(c(SURFACE_2))
        .hover(|s| s.bg(c(LINE)))
        .text_color(c(TEXT))
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .child(label)
        .on_click(on_click)
}

pub fn checkbox(
    id: impl Into<ElementId>,
    checked: bool,
    label: &'static str,
    hint: Option<&'static str>,
    on_click: OnClick,
) -> impl IntoElement {
    let bx = div()
        .size(px(18.))
        .mt(px(1.))
        .flex_none()
        .rounded(px(5.))
        .flex()
        .items_center()
        .justify_center();
    let bx = if checked {
        bx.bg(c(ACCENT)).child(icon("check", 13., c(ACCENT_INK)))
    } else {
        bx.border_1().border_color(c(LINE_2)).bg(c(FIELD))
    };
    div()
        .id(id)
        .flex()
        .items_start()
        .gap(px(10.))
        .cursor_pointer()
        .child(bx)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(13.)).text_color(c(TEXT)).child(label))
                .when_some(hint, |d, h| {
                    d.child(div().text_size(px(12.)).text_color(c(TEXT_3)).child(h))
                }),
        )
        .on_click(on_click)
}

/// Barre de progression ; `None` = étape sans durée connue (bande qui défile).
pub fn bar(id: &'static str, progress: Option<f32>, height: f32, track: Hsla) -> AnyElement {
    let base = div()
        .relative()
        .w_full()
        .h(px(height))
        .rounded(px(height))
        .bg(track)
        .overflow_hidden();
    match progress {
        Some(p) => base
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .h_full()
                    .w(gpui::relative(p.clamp(0., 1.)))
                    .rounded(px(height))
                    .bg(c(ACCENT)),
            )
            .into_any_element(),
        None => base
            .child(
                div()
                    .absolute()
                    .top_0()
                    .h_full()
                    .w(gpui::relative(0.3))
                    .rounded(px(height))
                    .bg(c(ACCENT))
                    .with_animation(
                        id,
                        Animation::new(Duration::from_millis(1300)).repeat(),
                        |d, delta| d.left(gpui::relative(-0.3 + 1.3 * delta)),
                    ),
            )
            .into_any_element(),
    }
}

/// Barre de titre maison : zone de déplacement, réduire et fermer gérés par Windows.
/// Barre de titre dessinée par l’installeur. Sous Windows, le système gère les zones (glisser,
/// réduire, fermer) ; sous Linux, les décorations sont côté client : gpui ne fait rien de ces zones,
/// les gestes passent donc par des écouteurs. `on_close` ne sert que sous Linux : sous Windows, la
/// fermeture passe par le système, puis par `on_window_should_close`.
pub fn titlebar(title: Option<&'static str>, on_close: OnClick) -> impl IntoElement {
    let control = |id: &'static str, name: &'static str, area: WindowControlArea, danger: bool| {
        div()
            .id(id)
            .w(px(46.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .window_control_area(area)
            .hover(move |s| {
                if danger {
                    s.bg(c(0xc42b1c))
                } else {
                    s.bg(ca(0xffffff14))
                }
            })
            .child(icon(name, 16., c(TEXT_2)))
    };
    let drag = div()
        .id("drag")
        .flex_1()
        .h_full()
        .pl(px(14.))
        .flex()
        .items_center()
        .gap(px(8.))
        .window_control_area(WindowControlArea::Drag)
        .when_some(title, |d, t| {
            d.child(logo(16.))
                .child(div().text_size(px(12.)).text_color(c(TEXT_2)).child(t))
        });
    let min = control("min", "min", WindowControlArea::Min, false);
    let close = control("close", "close", WindowControlArea::Close, true);
    #[cfg(not(windows))]
    let (drag, min, close) = (
        drag.on_mouse_down(gpui::MouseButton::Left, |_, window, _| window.start_window_move()),
        min.on_click(|_, window, _| window.minimize_window()),
        close.on_click(on_close),
    );
    #[cfg(windows)]
    drop(on_close);
    div()
        .flex_none()
        .h(px(36.))
        .w_full()
        .flex()
        .items_center()
        .child(drag)
        .child(min)
        .child(close)
}

/// Bouton d’une action irréversible : rouge plein, ou éteint tant qu’il n’est pas autorisé.
pub fn danger(
    id: impl Into<ElementId>,
    label: &'static str,
    enabled: bool,
    on_click: OnClick,
) -> impl IntoElement {
    let base = div()
        .id(id)
        .h(px(38.))
        .px(px(20.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .text_size(px(13.5))
        .font_weight(FontWeight::SEMIBOLD)
        .child(label);
    if enabled {
        base.bg(c(BAD))
            .hover(|s| s.bg(c(0xf26b73)))
            .text_color(c(0x1d0a0c))
            .cursor_pointer()
            .on_click(on_click)
    } else {
        base.bg(c(SURFACE_2))
            .text_color(c(TEXT_3))
            .border_1()
            .border_color(c(LINE))
    }
}

/// Une ligne de choix de la maintenance : titre, une phrase, et une flèche.
pub fn choice(
    id: impl Into<ElementId>,
    title: impl Into<gpui::SharedString>,
    hint: &'static str,
    tone: Hsla,
    on_click: OnClick,
) -> impl IntoElement {
    div()
        .id(id)
        .w_full()
        .px(px(16.))
        .py(px(12.))
        .flex()
        .items_center()
        .gap(px(14.))
        .rounded(px(10.))
        .border_1()
        .border_color(c(LINE))
        .bg(c(SURFACE))
        .hover(|s| s.bg(c(SURFACE_2)).border_color(c(LINE_2)))
        .cursor_pointer()
        .child(div().size(px(8.)).rounded(px(4.)).flex_none().bg(tone))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(TEXT))
                        .child(title.into()),
                )
                .child(div().text_size(px(12.)).text_color(c(TEXT_3)).child(hint)),
        )
        .child(div().text_size(px(16.)).text_color(c(TEXT_3)).child("›"))
        .on_click(on_click)
}

/// Une ligne de liste : puce colorée et texte, pour dire ce qui part et ce qui reste.
pub fn item(text: impl Into<gpui::SharedString>, tone: Hsla) -> impl IntoElement {
    div()
        .flex()
        .items_start()
        .gap(px(10.))
        .child(
            div()
                .mt(px(6.))
                .size(px(6.))
                .rounded(px(3.))
                .flex_none()
                .bg(tone),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(12.5))
                .text_color(c(TEXT_2))
                .child(text.into()),
        )
}
