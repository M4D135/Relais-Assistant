use eframe::egui::{self, Color32, Stroke, Theme};

pub(super) struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub bar: Color32,
    pub line: Color32,
    pub selected: Color32,
    pub ink: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub success: Color32,
}
pub(super) fn palette(dark: bool) -> Palette {
    let [bg, panel, bar, line, selected, ink, muted, accent, success] = if dark {
        [
            0x0d1626, 0x162338, 0x111d31, 0x30435e, 0x233d63, 0xedf3ff, 0xb1c2dd, 0x8ebeff,
            0x57dfbc,
        ]
    } else {
        [
            0xf5f7fb, 0xffffff, 0xf0f5fc, 0xdce4ef, 0xe6efff, 0x17263d, 0x50647d, 0x125ce0,
            0x007760,
        ]
    }
    .map(|n: u32| Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8));
    Palette {
        bg,
        panel,
        bar,
        line,
        selected,
        ink,
        muted,
        accent,
        success,
    }
}
pub(super) fn configure(ctx: &egui::Context) {
    ctx.options_mut(|options| options.input_options.max_click_dist = 7.);
    for theme in [Theme::Light, Theme::Dark] {
        let p = palette(theme == Theme::Dark);
        ctx.style_mut_of(theme, |s| {
            s.spacing.item_spacing = egui::vec2(7., 6.);
            s.spacing.button_padding = egui::vec2(9., 5.);
            s.spacing.window_margin = egui::Margin::same(10);
            let v = &mut s.visuals;
            let w = &mut v.widgets;
            w.inactive.weak_bg_fill = p.panel;
            w.inactive.bg_fill = p.panel;
            w.inactive.bg_stroke = Stroke::new(1.0_f32, p.line);
            w.inactive.corner_radius = egui::CornerRadius::same(6);
            w.hovered.weak_bg_fill = p.bar;
            w.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent);
            w.hovered.fg_stroke.color = p.accent;
            w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.line);
            w.noninteractive.fg_stroke.color = p.ink;
            w.inactive.fg_stroke.color = p.ink;
            v.window_fill = p.panel;
            v.window_stroke = Stroke::new(1.0_f32, p.line);
            v.selection.stroke = Stroke::new(1.0_f32, p.accent);
            v.extreme_bg_color = p.panel;
            v.selection.bg_fill = p.selected;
            v.panel_fill = p.bg;
            for font in s.text_styles.values_mut() {
                font.size = font.size.max(12.)
            }
        });
    }
}
