//! Composants communs des barres, onglets et tableaux. Dessin vectoriel en points.
use super::style::{bold, palette};
use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

#[derive(Clone, Copy)]
pub(super) enum Icon {
    Chat,
    Monitor,
    Search,
    List,
    Lock,
    User,
    Plus,
    Book,
    Pin,
    Split,
    External,
    Copy,
    Settings,
    Arrow,
    Filter,
    Check,
    Box,
    Clock,
    Folder,
    Expand,
    Send,
    Eye,
    Info,
    Close,
    Group,
    Star,
    Link,
}

pub(super) fn icon(ui: &Ui, center: Pos2, kind: Icon, color: Color32, size: f32) {
    use Icon::*;
    let pen = ui.painter();
    let point = |x: i8, y: i8| center + vec2(f32::from(x) - 12., f32::from(y) - 12.) * (size / 24.);
    let stroke = Stroke::new(size * 1.75 / 24., color);
    let path = |pts: &[(i8, i8)]| {
        pen.add(egui::Shape::line(
            pts.iter().map(|&(x, y)| point(x, y)).collect(),
            stroke,
        ));
    };
    let ring = |x, y, d: f32| {
        pen.circle_stroke(point(x, y), size * d / 24., stroke);
    };
    let rect = |a, b, c, d| {
        pen.rect_stroke(
            Rect::from_two_pos(point(a, b), point(c, d)),
            1.,
            stroke,
            StrokeKind::Middle,
        );
    };
    match kind {
        Chat => {
            path(&[
                (3, 4),
                (21, 4),
                (21, 17),
                (10, 17),
                (4, 21),
                (4, 17),
                (3, 17),
                (3, 4),
            ]);
            path(&[(7, 9), (17, 9)]);
            path(&[(7, 12), (14, 12)])
        }
        Monitor => {
            rect(2, 3, 22, 17);
            path(&[(12, 17), (12, 21)]);
            path(&[(8, 21), (16, 21)])
        }
        Search => {
            ring(10, 10, 7.);
            path(&[(15, 15), (21, 21)])
        }
        List => {
            for y in [6, 12, 18] {
                path(&[(3, y), (5, y)]);
                path(&[(9, y), (21, y)])
            }
        }
        Lock => {
            rect(4, 10, 20, 21);
            path(&[(7, 10), (7, 6), (10, 3), (14, 3), (17, 6), (17, 10)]);
            path(&[(12, 14), (12, 17)])
        }
        User => {
            ring(12, 7, 4.);
            path(&[(4, 21), (4, 18), (7, 15), (17, 15), (20, 18), (20, 21)])
        }
        Plus => {
            path(&[(4, 12), (20, 12)]);
            path(&[(12, 4), (12, 20)])
        }
        Book => {
            rect(5, 3, 19, 21);
            path(&[(9, 3), (9, 21)]);
            path(&[(12, 8), (16, 8)])
        }
        Pin => {
            path(&[
                (12, 3),
                (21, 12),
                (16, 12),
                (12, 17),
                (7, 12),
                (12, 7),
                (12, 3),
            ]);
            path(&[(9, 15), (3, 21)])
        }
        Split => {
            rect(3, 4, 21, 20);
            path(&[(9, 4), (9, 20)]);
            path(&[(16, 9), (13, 12), (16, 15)])
        }
        External => {
            path(&[(14, 3), (21, 3), (21, 10)]);
            path(&[(21, 3), (11, 13)]);
            path(&[(10, 5), (4, 5), (4, 20), (19, 20), (19, 14)])
        }
        Copy => {
            rect(9, 9, 21, 21);
            path(&[(15, 5), (15, 3), (3, 3), (3, 15), (5, 15)])
        }
        Settings => {
            for (x, y) in [(9, 5), (15, 12), (8, 19)] {
                path(&[(2, y), (x - 2, y)]);
                ring(x, y, 2.);
                path(&[(x + 2, y), (22, y)])
            }
        }
        Arrow => path(&[(9, 6), (15, 12), (9, 18)]),
        Filter => path(&[
            (2, 4),
            (22, 4),
            (14, 13),
            (14, 21),
            (10, 19),
            (10, 13),
            (2, 4),
        ]),
        Check => {
            ring(12, 12, 9.);
            path(&[(7, 12), (11, 16), (17, 9)])
        }
        Box => {
            path(&[
                (12, 1),
                (22, 7),
                (22, 17),
                (12, 23),
                (2, 17),
                (2, 7),
                (12, 1),
            ]);
            path(&[(2, 7), (12, 12), (22, 7)]);
            path(&[(12, 12), (12, 23)]);
            path(&[(7, 4), (17, 9)])
        }
        Clock => {
            ring(12, 12, 9.);
            path(&[(12, 6), (12, 12), (16, 15)])
        }
        Folder => path(&[(2, 5), (10, 5), (12, 8), (22, 8), (22, 20), (2, 20), (2, 5)]),
        Expand => {
            for x in [3, 21] {
                for y in [3, 21] {
                    path(&[((x + 12) / 2, y), (x, y), (x, (y + 12) / 2)])
                }
            }
        }
        Send => {
            path(&[(2, 10), (22, 2), (14, 22), (10, 14), (2, 10)]);
            path(&[(10, 14), (22, 2)])
        }
        Eye => {
            path(&[
                (2, 12),
                (7, 7),
                (12, 5),
                (17, 7),
                (22, 12),
                (17, 17),
                (12, 19),
                (7, 17),
                (2, 12),
            ]);
            ring(12, 12, 3.);
            path(&[(3, 3), (21, 21)])
        }
        Info => {
            ring(12, 12, 9.);
            path(&[(12, 11), (12, 17)]);
            ring(12, 7, 0.6)
        }
        Close => {
            path(&[(5, 5), (19, 19)]);
            path(&[(5, 19), (19, 5)])
        }
        Group => {
            rect(8, 2, 16, 8);
            rect(2, 16, 10, 22);
            rect(14, 16, 22, 22);
            path(&[(6, 16), (6, 12), (18, 12), (18, 16)]);
            path(&[(12, 8), (12, 12)])
        }
        Star => path(&[
            (12, 2),
            (15, 9),
            (22, 9),
            (17, 14),
            (18, 21),
            (12, 18),
            (6, 21),
            (7, 14),
            (2, 9),
            (9, 9),
            (12, 2),
        ]),
        Link => {
            path(&[(9, 9), (14, 4), (18, 3), (21, 6), (20, 10), (15, 15)]);
            path(&[(9, 9), (4, 14), (3, 18), (6, 21), (10, 20), (15, 15)]);
            path(&[(8, 16), (16, 8)])
        }
    }
}
pub(super) fn symbol(ui: &mut Ui, kind: Icon, color: Color32, size: f32) {
    let (area, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    icon(ui, area.center(), kind, color, size)
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tone {
    Solid,
    Pale,
    Outline,
    Flat,
}
pub(super) fn button(ui: &mut Ui, kind: Icon, label: &str, tone: Tone) -> Response {
    let p = palette(ui.visuals().dark_mode);
    let face = bold(ui, 12.);
    let width = if label.is_empty() {
        27.
    } else {
        ui.painter()
            .layout_no_wrap(label.to_string(), face.clone(), p.ink)
            .size()
            .x
            + 41.
    };
    let (r, response) = ui.allocate_exact_size(vec2(width, 30.), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    let hot = response.hovered() || response.has_focus();
    let (bg, line, fg) = match tone {
        Tone::Solid => (p.accent, p.accent, p.panel),
        Tone::Pale => (p.selected, p.selected, p.accent),
        Tone::Outline => (p.panel, p.line, p.ink),
        Tone::Flat => (Color32::TRANSPARENT, Color32::TRANSPARENT, p.accent),
    };
    let bg = if hot && tone != Tone::Solid {
        p.bar
    } else {
        bg
    };
    if tone == Tone::Solid {
        ui.painter().rect_filled(
            r.translate(vec2(0., 2.)).expand(1.),
            7.,
            Color32::from_rgba_unmultiplied(41, 49, 151, 27),
        );
        let blue = if hot {
            Color32::from_rgb(12, 76, 174)
        } else {
            Color32::from_rgb(16, 101, 197)
        };
        gradient(ui, r, 6., blue, Color32::from_rgb(82, 73, 211), false);
    } else {
        ui.painter().rect(
            r,
            6.,
            bg,
            Stroke::new(1.0_f32, if hot { p.accent } else { line }),
            StrokeKind::Inside,
        );
    }
    let fg = if tone == Tone::Solid {
        Color32::WHITE
    } else {
        fg
    };
    icon(
        ui,
        pos2(
            r.left() + if label.is_empty() { 13.5 } else { 17. },
            r.center().y,
        ),
        kind,
        fg,
        15.,
    );
    ui.painter().text(
        r.left_center() + vec2(30., 0.),
        Align2::LEFT_CENTER,
        label,
        face,
        fg,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(super) fn tab(ui: &mut Ui, kind: Icon, label: &str, active: bool, pinned: bool) -> Response {
    let p = palette(ui.visuals().dark_mode);
    let font = if active {
        bold(ui, 12.5)
    } else {
        FontId::proportional(12.5)
    };
    let width = ui
        .painter()
        .layout_no_wrap(label.into(), font.clone(), p.ink)
        .size()
        .x
        + 51.;
    let (r, res) = ui.allocate_exact_size(vec2(width, 30.), Sense::click_and_drag());
    res.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            active,
            label,
        )
    });
    let color = if active { p.accent } else { p.ink };
    let pen = ui.painter();
    pen.rect(
        r,
        0.,
        if active || res.hovered() {
            p.panel
        } else {
            p.bar
        },
        Stroke::new(1.0_f32, p.line),
        StrokeKind::Inside,
    );
    if active {
        pen.hline(r.x_range(), r.top() + 1., Stroke::new(2.0_f32, p.accent));
    }
    let start = r.left_center();
    icon(
        ui,
        start + vec2(16., 0.),
        kind,
        if active { color } else { p.muted },
        15.,
    );
    pen.text(
        start + vec2(29., 0.),
        Align2::LEFT_CENTER,
        label,
        font,
        color,
    );
    if pinned || active {
        icon(
            ui,
            r.right_center() - vec2(12., 0.),
            Icon::Star,
            if pinned { p.accent } else { p.muted },
            12.,
        )
    } else {
        let m = r.right_center() - vec2(12., 0.);
        pen.add(egui::Shape::line(
            vec![m - vec2(3., 1.), m + vec2(0., 2.), m + vec2(3., -1.)],
            Stroke::new(1.0_f32, p.muted),
        ));
    }
    res.on_hover_cursor(egui::CursorIcon::Grab)
}
pub(super) fn search(ui: &mut Ui, value: &mut String, width: f32, hint: &str) -> Response {
    let p = palette(ui.visuals().dark_mode);
    let r = ui.add(
        egui::TextEdit::singleline(value)
            .desired_width((width - 44.).max(50.))
            .margin(egui::Margin {
                left: 34,
                right: 10,
                top: 10,
                bottom: 10,
            })
            .hint_text(hint),
    );
    icon(
        ui,
        r.rect.left_center() - vec2(17., 0.),
        Icon::Search,
        p.muted,
        15.,
    );
    r
}
pub(super) fn badge(ui: &Ui, cell: Rect, text: &str, ok: bool) {
    let dark = ui.visuals().dark_mode;
    let p = palette(dark);
    let fg = if ok { p.success } else { p.accent };
    let bg = if ok && !dark {
        Color32::from_rgb(216, 249, 240)
    } else {
        p.selected
    };
    let font = bold(ui, 11.5);
    let width = (ui
        .painter()
        .layout_no_wrap(text.into(), font.clone(), fg)
        .size()
        .x
        + 17.)
        .min((cell.width() - 10.).max(1.));
    let rect = Rect::from_center_size(
        cell.left_center() + vec2(6. + width / 2., 0.),
        vec2(width, 20.),
    );
    ui.painter().rect_filled(rect, 5., bg);
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .text(rect.center(), Align2::CENTER_CENTER, text, font, fg);
}

pub(super) fn gradient(ui: &Ui, r: Rect, rad: f32, start: Color32, end: Color32, vertical: bool) {
    if !r.is_positive() {
        return;
    }
    let radius = rad.min(r.width() / 2.).min(r.height() / 2.);
    let mut mesh = egui::Mesh::default();
    let mix = |t: f32| start.lerp_to_gamma(end, t.clamp(0., 1.));
    for (i, y) in [
        0.,
        0.15 * radius,
        0.5 * radius,
        radius,
        r.height() - radius,
        r.height() - radius * 0.5,
        r.height() - 0.15 * radius,
        r.height(),
    ]
    .iter()
    .copied()
    .enumerate()
    {
        let d = (radius - y.min(r.height() - y)).max(0.);
        let dx = radius - (radius * radius - d * d).max(0.).sqrt();
        for x in [dx, r.width() - dx] {
            mesh.colored_vertex(
                r.min + vec2(x, y),
                mix(if vertical {
                    y / r.height()
                } else {
                    x / r.width()
                }),
            );
        }
        let n = 2 * i as u32;
        if n > 0 {
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n, n - 1, n + 1)
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
}

pub(super) fn card(ui: &Ui, pad: i8) -> egui::Frame {
    let p = palette(ui.visuals().dark_mode);
    egui::Frame::new()
        .fill(p.panel)
        .stroke(Stroke::new(1.0_f32, p.line))
        .inner_margin(pad)
        .corner_radius(12)
        .shadow(egui::epaint::Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(25, 49, 94, 12),
        })
}
pub(super) fn heading(ui: &mut Ui, title: &str) {
    let p = palette(ui.visuals().dark_mode);
    ui.label(egui::RichText::new(title).font(bold(ui, 16.)).color(p.ink));
}
