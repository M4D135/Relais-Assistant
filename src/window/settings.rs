use super::*;
use crate::{
    desktop::Change,
    preferences::{Columns, Preferences, Theme},
};
use egui::{Button, Slider, Ui};

fn columns(ui: &mut Ui, cols: &mut Columns, names: [&str; 4], required: usize) {
    for (pos, i) in cols.order.into_iter().enumerate() {
        ui.horizontal(|ui| {
            if ui
                .add_enabled(pos > 0, Button::new("‹"))
                .on_hover_text("Déplacer à gauche")
                .clicked()
            {
                cols.order.swap(pos, pos - 1)
            }
            if ui
                .add_enabled(pos < 3, Button::new("›"))
                .on_hover_text("Déplacer à droite")
                .clicked()
            {
                cols.order.swap(pos, pos + 1)
            }
            ui.add_enabled(
                i != required,
                egui::Checkbox::new(&mut cols.visible[i], names[i]),
            );
        });
    }
}
impl Window {
    pub(super) fn set_preferences(&mut self, settings: Preferences) {
        let _ = self
            .core
            .desktop
            .apply(Change::Customize { settings }, self.core.chats.len());
    }
    pub(super) fn apply_display(&mut self, ctx: &egui::Context) {
        let p = self.core.desktop.settings;
        if self.nav.last_theme != Some(p.theme) {
            ctx.set_theme(match p.theme {
                Theme::System => egui::ThemePreference::System,
                Theme::Light => egui::ThemePreference::Light,
                Theme::Dark => egui::ThemePreference::Dark,
            });
            self.nav.last_theme = Some(p.theme);
        }
        let narrow = ctx.screen_rect().width() < 1040.;
        if self.nav.narrow != narrow || self.nav.was_collapsed != Some(p.collapsed) {
            self.nav.narrow = narrow;
            self.nav.collapsed = narrow || p.collapsed;
            self.nav.was_collapsed = Some(p.collapsed)
        }
    }
    pub(super) fn customize(&mut self, ctx: &egui::Context) {
        let mut settings = self.core.desktop.settings;
        let mut action = None;
        let mut open = self.nav.settings;
        egui::Window::new("Personnaliser le bureau").open(&mut open).default_width(460.)
            .default_height(655_f32.min(ctx.screen_rect().height()-110.))
            .default_pos(ctx.screen_rect().center()-egui::vec2(235.,(ctx.screen_rect().height()*0.43).min(350.)))
            .vscroll(true)
            .show(ctx,|ui|{
            let p=palette(ui.visuals().dark_mode);
            ui.visuals_mut().widgets.inactive.bg_fill=p.line;
            ui.visuals_mut().slider_trailing_fill=true;
            ui.visuals_mut().selection.bg_fill=p.accent;
            ui.visuals_mut().selection.stroke.color=p.panel;
            self.nav.restart.controls(ui,&mut self.nav.feedback);
            ui.separator();
            ui.horizontal(|ui|{
                ui.strong("Thème");
                ui.selectable_value(&mut settings.theme,Theme::System,"Système");
                ui.selectable_value(&mut settings.theme,Theme::Light,"Clair");
                ui.selectable_value(&mut settings.theme,Theme::Dark,"Sombre");
            });
            ui.separator();
            ui.checkbox(&mut settings.overview,"Trio assistance sur grand écran");
            ui.horizontal(|ui|{
                ui.checkbox(&mut settings.sidebar_right,"Navigation à droite");
                ui.checkbox(&mut settings.collapsed,"Volet replié");
            });
            ui.add(Slider::new(&mut settings.sidebar_width,160..=440).text("Largeur de navigation"));
            ui.add(Slider::new(&mut settings.tab_length,12..=60).text("Caractères par onglet"));
            ui.add(Slider::new(&mut settings.row_height,24..=56).text("Hauteur des lignes"));
            ui.separator();
            ui.strong("Volets du trio");
            ui.small("Glissez un titre sur un autre volet ou utilisez les flèches.");
            for (slot,i) in settings.order.into_iter().enumerate(){
                ui.horizontal(|ui|{
                    if ui.add_enabled(slot>0,Button::new("‹")).clicked(){settings.order.swap(slot,slot-1);}
                    if ui.add_enabled(slot<2,Button::new("›")).clicked(){settings.order.swap(slot,slot+1);}
                    ui.label(["Gauche","En haut à droite","En bas à droite"][slot]);
                    ui.strong(["Conversations","Échange actif","Commandes"][i]);
                });
            }
            ui.add(Slider::new(&mut settings.split[0],30..=70).suffix(" %").text("Largeur à gauche"));
            ui.add(Slider::new(&mut settings.split[1],30..=70).suffix(" %").text("Hauteur à droite"));
            ui.separator();
            ui.collapsing("Colonnes des conversations",|ui|columns(ui,&mut settings.conversations,["Numéro","Sujet","Applications","Échanges"],1));
            ui.collapsing("Colonnes des commandes",|ui|columns(ui,&mut settings.commands,["Commande","Produit","Effet","Description"],0));
            ui.separator();
            ui.strong("Présentations locales");
            ui.small("Seuls les réglages visuels sont conservés. Une sauvegarde remplace celle du même numéro.");
            ui.horizontal_wrapped(|ui|{
                for index in 0..3 {
                    if ui.selectable_value(&mut self.nav.preset,index,(index+1).to_string()).changed() {
                        self.nav.feedback.clear()
                    }
                }
                let slot=self.nav.preset+1;
                if ui.button("Mémoriser").clicked(){action=Some(Change::SavePreset{slot})}
                if ui.button("Appliquer").clicked(){action=Some(Change::LoadPreset{slot})}
            });
            ui.separator();
            ui.strong("Réglages visuels par défaut");
            ui.horizontal_wrapped(|ui|{
                if ui.button("Enregistrer").clicked(){action=Some(Change::Save{})}
                if ui.button("Recharger").clicked(){action=Some(Change::Restore{})}
                if ui.button("Par défaut").clicked(){settings=Preferences::default();}
            });
            if !self.nav.feedback.is_empty(){ui.label(&self.nav.feedback);}
        });
        self.nav.settings = open;
        if settings != self.core.desktop.settings {
            self.nav.feedback.clear();
            self.set_preferences(settings);
        }
        if let Some(action) = action {
            self.nav.feedback = match self.core.desktop.apply(action, self.core.chats.len()) {
                Ok(()) if matches!(action, Change::Save {}) => "Présentation enregistrée.",
                Ok(()) if matches!(action, Change::SavePreset { .. }) => {
                    "Présentation mémorisée dans cet emplacement."
                }
                Ok(()) => "Présentation rechargée.",
                Err(e) => e,
            }
            .into()
        }
    }
}
