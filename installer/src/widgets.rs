//! Petits éléments partagés par les variantes : boutons, case à cocher, anneau, barre, barre de titre.
use crate::theme::*;
use gpui::{
    Animation, AnimationExt as _, AnyElement, App, ClickEvent, ElementId, FontWeight, Hsla, ImageSource, Resource,
    IntoElement, PathBuilder, PathStyle, StrokeOptions, Transformation, Window, WindowControlArea,
    canvas, div, img, percentage, point, prelude::*, px, svg,
};
use lyon::tessellation::LineCap;
use std::{
    f32::consts::{FRAC_PI_2, TAU},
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

pub fn logo(size: f32) -> impl IntoElement {
    // Explicitement embarqué : sinon « zanryo-mark.png » passe pour une adresse web.
    img(ImageSource::Resource(Resource::Embedded("zanryo-mark.png".into())))
        .size(px(size))
        .flex_none()
}

pub fn spinner(id: &'static str, size: f32, color: Hsla) -> impl IntoElement {
    svg()
        .path("icons/spinner.svg")
        .size(px(size))
        .flex_none()
        .text_color(color)
        .with_animation(
            id,
            Animation::new(Duration::from_millis(900)).repeat(),
            |svg, delta| svg.with_transformation(Transformation::rotate(percentage(delta))),
        )
}

/// Bouton principal rose, comme `.btn.primary` de l’application.
pub fn primary(id: impl Into<ElementId>, label: &'static str, on_click: OnClick) -> impl IntoElement {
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

/// Anneau dessiné comme les jauges de l’application : piste sombre, arc à bouts ronds depuis midi.
pub fn gauge_ring(progress: f32, size: f32, stroke: f32, track: Hsla, fill: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let center = bounds.center();
            let r = (size - stroke) / 2.0;
            let radii = point(px(r), px(r));
            let top = point(center.x, center.y - px(r));
            let bottom = point(center.x, center.y + px(r));
            let mut t = PathBuilder::stroke(px(stroke));
            t.move_to(top);
            t.arc_to(radii, px(0.), false, true, bottom);
            t.arc_to(radii, px(0.), false, true, top);
            if let Ok(path) = t.build() {
                window.paint_path(path, track);
            }
            let p = progress.clamp(0.0, 0.9999);
            if p > 0.002 {
                let a = p * TAU - FRAC_PI_2;
                let end = point(center.x + px(r * a.cos()), center.y + px(r * a.sin()));
                let style = StrokeOptions::default()
                    .with_line_width(stroke)
                    .with_line_cap(LineCap::Round);
                let mut f = PathBuilder::stroke(px(stroke)).with_style(PathStyle::Stroke(style));
                f.move_to(top);
                f.arc_to(radii, px(0.), p > 0.5, true, end);
                if let Ok(path) = f.build() {
                    window.paint_path(path, fill);
                }
            }
        },
    )
    .size(px(size))
    .flex_none()
}

/// Barre de titre maison : zone de déplacement, réduire et fermer gérés par Windows.
pub fn titlebar(title: Option<&'static str>) -> impl IntoElement {
    let control = |id: &'static str, name: &'static str, area: WindowControlArea, danger: bool| {
        div()
            .id(id)
            .w(px(46.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .window_control_area(area)
            .hover(move |s| if danger { s.bg(c(0xc42b1c)) } else { s.bg(ca(0xffffff14)) })
            .child(icon(name, 16., c(TEXT_2)))
    };
    div()
        .flex_none()
        .h(px(36.))
        .w_full()
        .flex()
        .items_center()
        .child(
            div()
                .id("drag")
                .flex_1()
                .h_full()
                .pl(px(14.))
                .flex()
                .items_center()
                .gap(px(8.))
                .window_control_area(WindowControlArea::Drag)
                .when_some(title, |d, t| {
                    d.child(logo(16.)).child(
                        div()
                            .text_size(px(12.))
                            .text_color(c(TEXT_2))
                            .child(t),
                    )
                }),
        )
        .child(control("min", "min", WindowControlArea::Min, false))
        .child(control("close", "close", WindowControlArea::Close, true))
}
