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
            0xf5f7fb, 0xffffff, 0xf0f5fc, 0xdce4ef, 0xe6efff, 0x17243e, 0x50647d, 0x1059df,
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
pub(super) fn bold(ui: &egui::Ui, size: f32) -> egui::FontId {
    let mut font = egui::TextStyle::Heading.resolve(ui.style());
    font.size = size;
    font
}

fn typography(ctx: &egui::Context) -> egui::FontFamily {
    let mut fonts = egui::FontDefinitions::default();
    let normal = egui::FontFamily::Proportional;
    let strong = egui::FontFamily::Name("Relais titres".into());
    let mut names = fonts.families[&normal].clone();
    let paths = if cfg!(target_os = "macos") {
        [
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
        ]
    } else if cfg!(windows) {
        [
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\seguisb.ttf",
        ]
    } else {
        [
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        ]
    };
    for (i, key) in ["interface", "titres"].into_iter().enumerate() {
        if let Ok(bytes) = std::fs::read(paths[i]) {
            fonts
                .font_data
                .insert(key.into(), egui::FontData::from_owned(bytes).into());
            if i == 0 {
                fonts
                    .families
                    .get_mut(&normal)
                    .unwrap()
                    .insert(0, key.into())
            } else {
                names.insert(0, key.into())
            }
        }
    }
    fonts.families.insert(strong.clone(), names);
    ctx.set_fonts(fonts);
    strong
}
pub(super) fn configure(ctx: &egui::Context) {
    let strong = typography(ctx);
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
            s.text_styles.insert(
                egui::TextStyle::Heading,
                egui::FontId::new(17., strong.clone()),
            );
            s.text_styles.insert(
                egui::TextStyle::Button,
                egui::FontId::new(12., strong.clone()),
            );
            s.text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(13.));
            s.text_styles
                .insert(egui::TextStyle::Small, egui::FontId::proportional(12.));
            v.faint_bg_color = p.bar;
            v.hyperlink_color = p.accent;
            v.widgets.active.fg_stroke.color = p.accent;
        });
    }
}
