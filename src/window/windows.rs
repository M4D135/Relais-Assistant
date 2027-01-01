//! Un seul contrôleur et une seule fenêtre de confirmation pour tous les onglets.
use super::{
    chrome::{self, Icon, Tone},
    screens, *,
};
use crate::desktop::{Change, Placement};
use egui::{Context, Key, Modifiers, Ui, ViewportCommand, ViewportId, vec2};
use std::collections::BTreeMap;

fn id(tab: Tab) -> ViewportId {
    ViewportId::from_hash_of(("onglet", tab))
}

#[derive(Default)]
pub(super) struct Windows {
    pub focus: Option<Tab>,
    pub picker: Option<Tab>,
    pub pending: BTreeMap<Tab, Placement>,
    moving: BTreeMap<Tab, screens::Move>,
    screens: Vec<screens::Screen>,
    next_check: f64,
}

fn bring_back(ctx: &Context, viewport: ViewportId) {
    ctx.send_viewport_cmd_to(viewport, ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd_to(viewport, ViewportCommand::Focus);
}

pub(super) fn menu(ui: &mut Ui, tab: Tab, open: bool) -> Option<Change> {
    let mut action = None;
    if open {
        if ui.button("Rattacher au bureau").clicked() {
            action = Some(Change::Recall { tab: Some(tab) });
        }
    } else if ui
        .button("Détacher dans une fenêtre interactive   Alt Maj D")
        .clicked()
    {
        action = Some(Change::Float(Placement::new(tab)));
    }
    ui.menu_button(
        if open {
            "Déplacer vers un écran"
        } else {
            "Détacher sur un écran"
        },
        |ui| {
            let screens = screens::list();
            if screens.is_empty() {
                ui.label("Position automatique du système");
            }
            for (i, s) in screens.iter().enumerate() {
                if ui
                    .button(s.label(i))
                    .on_hover_text(format!(
                        "Origine de la zone de travail  ·  {:.0}, {:.0}",
                        s.work.left(),
                        s.work.top()
                    ))
                    .clicked()
                {
                    action = Some(Change::Float(Placement {
                        tab,
                        screen: Some(i + 1),
                        slot: None,
                    }));
                    ui.close_menu();
                }
            }
        },
    );
    if action.is_some() {
        ui.close_menu();
    }
    action
}

impl Window {
    pub(super) fn active_tab(&self) -> Tab {
        if self.nav.tools {
            Tab::Catalog
        } else {
            Tab::Chat(self.core.desktop.current)
        }
    }
    pub(super) fn window_menu(&mut self, ui: &mut Ui, tab: Tab) {
        if let Some(action) = menu(ui, tab, self.core.desktop.floating(tab)) {
            self.change(action);
        }
        if !self.core.desktop.windows.is_empty() && ui.button("Tout rattacher   Alt R").clicked() {
            self.change(Change::Recall { tab: None });
            ui.close_menu();
        }
    }
    pub(super) fn return_strip(&mut self, ui: &mut Ui, tab: Tab) {
        ui.horizontal_wrapped(|ui| {
            if chrome::button(ui, Icon::External, "Afficher la fenêtre", Tone::Solid).clicked() {
                self.nav.windows.focus = Some(tab);
            }
            if ui.button("Rattacher").clicked() {
                self.change(Change::Recall { tab: Some(tab) });
            }
            ui.menu_button("Écran…", |ui| self.window_menu(ui, tab));
        });
    }
    pub(super) fn windows(&mut self, ctx: &Context, active: bool) {
        let desktop = &self.core.desktop;
        if desktop.windows.is_empty() {
            self.nav.windows = Default::default();
            return;
        }
        let state = &mut self.nav.windows;
        state.moving.retain(|tab, _| desktop.floating(*tab));
        state.pending.retain(|tab, _| desktop.floating(*tab));
        state.picker = state.picker.filter(|tab| desktop.floating(*tab));
        let time = ctx.input(|i| i.time);
        let mut changed = false;
        if time >= state.next_check || !state.pending.is_empty() {
            let fresh = screens::list();
            changed = !state.screens.is_empty() && !fresh.is_empty() && state.screens != fresh;
            if changed {
                state.moving.clear();
            }
            state.screens = fresh;
            state.next_check = time + 1.;
        }
        ctx.request_repaint_after(Duration::from_secs(1));
        let focus = state.focus.take();
        for w in desktop.windows.clone() {
            if !self.core.desktop.floating(w.tab) {
                continue;
            }
            let tab = w.tab;
            let name = match tab {
                Tab::Chat(n) => format!("Conversation {}", n + 1),
                Tab::Catalog => "Catalogue".into(),
            };
            let title = format!("Relais · {name}");
            let mut close = false;
            let mut mask = false;
            let builder = egui::ViewportBuilder::default()
                .with_title(&title)
                .with_inner_size(if tab == Tab::Catalog {
                    [950., 660.]
                } else {
                    [740., 580.]
                })
                .with_min_inner_size([300., 195.]);
            ctx.show_viewport_immediate(id(tab), builder, |child, class| {
                if class == egui::ViewportClass::Embedded {
                    let mut open = true;
                    egui::Window::new(&title).open(&mut open).show(child, |ui| {
                        if ui.button("Rattacher").clicked() {
                            close = true;
                        }
                        if let Tab::Chat(thread) = tab {
                            ui.add_enabled_ui(active, |ui| {
                                self.compose_at(ui, thread);
                                egui::ScrollArea::vertical()
                                    .show(ui, |ui| self.conversation_at(ui, thread));
                            });
                        } else {
                            ui.label("Le catalogue détaché nécessite des fenêtres natives.");
                        }
                    });
                    close |= !open;
                    return;
                }
                close |= child.input(|i| i.viewport().close_requested())
                    || child.input_mut(|i| i.consume_key(Modifiers::ALT, Key::R));
                mask |= child.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::L));
                if close || mask {
                    return;
                }
                self.nav
                    .restart
                    .track(child, restart::Owner::Interactive(tab));
                if focus == Some(tab) {
                    bring_back(child, id(tab));
                }
                if self.core.piloting()
                    && child.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
                {
                    self.core.cancel("Pilotage arrêté.");
                }
                if child.input_mut(|i| {
                    i.consume_key(Modifiers::ALT, Key::Space)
                        || i.consume_key(Modifiers::ALT, Key::E)
                }) {
                    self.nav.windows.picker = Some(tab);
                }
                let enabled = active
                    && self.form.is_none()
                    && self.transfer.is_none()
                    && self.nav.engine.is_none();
                let colors = palette(child.style().visuals.dark_mode);
                egui::TopBottomPanel::top(egui::Id::new(("titre", tab)))
                    .frame(egui::Frame::new().fill(colors.bar).inner_margin(8.))
                    .show(child, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            chrome::symbol(ui, Icon::External, colors.accent, 16.);
                            ui.strong(&name);
                            if chrome::button(ui, Icon::Monitor, "Écran et position", Tone::Outline)
                                .on_hover_text("Choisir l’écran et le placement · Alt Espace")
                                .clicked()
                            {
                                self.nav.windows.picker = Some(tab);
                            }
                            if chrome::button(ui, Icon::Copy, "Rattacher", Tone::Flat)
                                .on_hover_text("Rendre cet onglet au bureau · Alt R")
                                .clicked()
                            {
                                close = true;
                            }
                        });
                        if !enabled
                            && ui
                                .button("Continuer la vérification dans le bureau principal")
                                .clicked()
                        {
                            bring_back(child, ViewportId::ROOT);
                        }
                    });
                if close {
                    return;
                }
                match tab {
                    Tab::Chat(thread) => {
                        egui::TopBottomPanel::bottom(egui::Id::new(("répondre", thread))).show(
                            child,
                            |ui| {
                                if !enabled {
                                    ui.disable()
                                }
                                self.compose_at(ui, thread);
                            },
                        );
                        egui::CentralPanel::default().show(child, |ui| {
                            if !enabled {
                                ui.disable()
                            }
                            egui::ScrollArea::vertical()
                                .id_salt(("échange", thread))
                                .stick_to_bottom(true)
                                .show(ui, |ui| self.conversation_at(ui, thread));
                        });
                        if enabled && (self.form.is_some() || self.transfer.is_some()) {
                            self.core.desktop.select(thread);
                            bring_back(child, ViewportId::ROOT);
                        }
                    }
                    Tab::Catalog => {
                        self.catalog(child, enabled);
                        if enabled && self.form.is_some() {
                            bring_back(child, ViewportId::ROOT);
                        }
                    }
                }
                self.position(child, tab, changed);
            });
            if close {
                self.change(Change::Recall { tab: Some(tab) });
                ctx.request_repaint();
            }
            if mask {
                self.nav.masked = true;
                self.core.desktop.recall_all();
                if self.core.piloting() {
                    self.core.cancel("Pilotage arrêté.");
                }
                break;
            }
        }
    }
    fn position(&mut self, ctx: &Context, tab: Tab, changed: bool) {
        let state = &mut self.nav.windows;
        let list = &state.screens;
        let current = screens::current(ctx, list);
        if state.picker == Some(tab) {
            let mut open = true;
            let mut action = None;
            egui::Window::new("Écran et position")
                .id(egui::Id::new(("position", tab)))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0., 0.])
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height((ctx.screen_rect().height() - 105.).max(60.))
                        .show(ui, |ui| {
                            ui.strong("Déplacer vers un écran");
                            if list.is_empty() {
                                ui.label("Position automatique du système");
                            }
                            for (i, screen) in list.iter().enumerate() {
                                if ui.selectable_label(current == i, screen.label(i)).clicked() {
                                    action = Some(Placement {
                                        tab,
                                        screen: Some(i + 1),
                                        slot: None,
                                    });
                                }
                            }
                            ui.separator();
                            ui.strong("Placer sur l’écran courant");
                            let columns = if ctx.screen_rect().width() < 490. {
                                1
                            } else {
                                2
                            };
                            egui::Grid::new(("zones", tab))
                                .num_columns(columns)
                                .spacing(vec2(5., 5.))
                                .show(ui, |ui| {
                                    for (i, label) in screens::SLOTS.iter().enumerate() {
                                        let button = ui.add_enabled(
                                            !list.is_empty(),
                                            egui::Button::new(*label)
                                                .min_size(vec2(212., 28.))
                                                .wrap_mode(egui::TextWrapMode::Truncate),
                                        );
                                        let origin = button.rect.left_center() + vec2(6., -7.);
                                        screens::preview(ui, i, origin);
                                        if button.clicked() {
                                            action = Some(Placement {
                                                tab,
                                                screen: None,
                                                slot: Some(i),
                                            });
                                        }
                                        if (i + 1) % columns == 0 {
                                            ui.end_row();
                                        }
                                    }
                                });
                        });
                });
            if !open
                || action.is_some()
                || ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
            {
                state.picker = None;
            }
            if let Some(w) = action {
                self.change(Change::Float(w));
            }
        }
        let state = &mut self.nav.windows;
        let screens = &state.screens;
        if let Some(p) = state.pending.remove(&tab) {
            if let Some(&screen) = screens.get(p.screen.map_or(current, |s| s - 1)) {
                state
                    .moving
                    .insert(tab, screens::Move::new(ctx, screen, p.slot.unwrap_or(12)));
            } else {
                self.core.notice = "Écran indisponible. Choisissez un écran connecté.".into();
            }
        } else if changed && screens::stranded(ctx, screens) {
            state
                .moving
                .insert(tab, screens::Move::new(ctx, screens[0], 12));
        }
        if state.moving.get_mut(&tab).is_some_and(|m| m.apply(ctx)) {
            state.moving.remove(&tab);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, RawInput, ViewportEvent};
    use std::{cell::RefCell, rc::Rc};

    fn key(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            modifiers,
            physical_key: None,
            pressed: true,
            repeat: false,
        }
    }
    #[test]
    fn independent_windows_keep_inputs_and_close_without_product_calls() {
        let (mut core, tx, rx) = crate::controller::fixture();
        for index in 1..6 {
            core.new_chat();
            core.chats[index].input = format!("Texte {index}");
        }
        let mut app = Window {
            core,
            nav: Default::default(),
            transfer: None,
            use_tools: true,
            filter: String::new(),
            form: None,
        };
        let ctx = Context::default();
        ctx.set_embed_viewports(false);
        let events = Rc::new(RefCell::new(std::collections::HashMap::<
            ViewportId,
            RawInput,
        >::new()));
        let inputs = events.clone();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let visited = seen.clone();
        let cursor = Rc::new(RefCell::new(egui::Pos2::ZERO));
        let input_pos = cursor.clone();
        let field = egui::Id::new(("question", 3usize, app.core.epoch));
        Context::set_immediate_viewport_renderer(move |ctx, mut viewport| {
            let this = viewport.ids.this;
            visited.borrow_mut().push(this);
            let mut input = inputs.borrow_mut().remove(&this).unwrap_or_default();
            input.viewport_id = this;
            input.viewports.entry(this).or_default().parent = Some(ViewportId::ROOT);
            input.screen_rect = Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(760., 570.),
            ));
            let _ = ctx.run(input, |ctx| {
                (viewport.viewport_ui_cb)(ctx);
                if this == id(Tab::Chat(3))
                    && let Some(input) = ctx.read_response(field)
                {
                    *input_pos.borrow_mut() = input.rect.center();
                }
            });
        });
        let render = |app: &mut Window, events: Vec<Event>| {
            seen.borrow_mut().clear();
            let raw = RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(1366., 768.),
                )),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| app.render(ctx));
        };
        let queue = |tab: Tab, event: Event| {
            events
                .borrow_mut()
                .entry(id(tab))
                .or_default()
                .events
                .push(event);
        };
        render(
            &mut app,
            vec![key(Key::D, Modifiers::ALT | Modifiers::SHIFT)],
        );
        assert!(app.core.desktop.floating(Tab::Chat(5)));
        for i in 1..5 {
            app.change(Change::Float(Placement::new(Tab::Chat(i))));
        }
        app.change(Change::Float(Placement::new(Tab::Catalog)));
        app.change(Change::Select { index: 0 });
        render(&mut app, vec![]);
        assert_eq!(app.core.desktop.windows.len(), 6);
        for i in 1..6 {
            assert!(seen.borrow().contains(&id(Tab::Chat(i))));
        }
        assert!(seen.borrow().contains(&id(Tab::Catalog)));
        queue(Tab::Chat(1), key(Key::Space, Modifiers::ALT));
        render(&mut app, vec![]);
        assert_eq!(app.nav.windows.picker, Some(Tab::Chat(1)));
        let pos = *cursor.borrow();
        assert_ne!(pos, egui::Pos2::ZERO);
        for pressed in [true, false] {
            queue(Tab::Chat(3), Event::PointerMoved(pos));
            queue(
                Tab::Chat(3),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            );
            render(&mut app, vec![]);
        }
        queue(Tab::Chat(3), Event::Text("A".into()));
        render(&mut app, vec![]);
        assert!(app.core.chats[3].input.contains('A'));
        let closing = id(Tab::Chat(2));
        events
            .borrow_mut()
            .entry(closing)
            .or_default()
            .viewports
            .entry(closing)
            .or_default()
            .events
            .push(ViewportEvent::Close);
        render(&mut app, vec![]);
        assert_eq!(app.core.desktop.windows.len(), 5);
        assert!(!app.core.desktop.floating(Tab::Chat(2)));
        queue(Tab::Chat(3), Event::Text("B".into()));
        render(&mut app, vec![]);
        assert!(app.core.chats[3].input.contains("AB"));
        assert!(app.core.chats[0].input.is_empty());
        queue(Tab::Chat(3), key(Key::R, Modifiers::ALT));
        render(&mut app, vec![]);
        assert_eq!(app.core.desktop.windows.len(), 4);
        assert_eq!(app.core.desktop.current, 0);
        render(&mut app, vec![key(Key::R, Modifiers::ALT)]);
        assert!(app.core.desktop.windows.is_empty());
        assert_eq!(app.core.chats.len(), 6);
        for (i, chat) in app.core.chats.iter().enumerate().skip(1) {
            assert_eq!(chat.input.replace("AB", ""), format!("Texte {i}"));
        }
        for _ in 0..30 {
            app.change(Change::Float(Placement::new(Tab::Chat(4))));
            render(&mut app, vec![]);
            queue(Tab::Chat(4), key(Key::R, Modifiers::ALT));
            render(&mut app, vec![]);
            assert!(app.core.desktop.windows.is_empty());
            assert_eq!(app.core.chats[4].input, "Texte 4");
        }
        app.change(Change::Float(Placement::new(Tab::Chat(4))));
        queue(Tab::Chat(4), key(Key::L, Modifiers::COMMAND));
        render(&mut app, vec![]);
        assert!(app.nav.masked && app.core.desktop.windows.is_empty());
        app.nav.masked = false;
        app.change(Change::Float(Placement::new(Tab::Chat(4))));
        app.change(Change::Float(Placement::new(Tab::Catalog)));
        tx.send(crate::session::Event::Revoke { v: 1 }).unwrap();
        render(&mut app, vec![]);
        assert!(app.core.desktop.windows.is_empty());
        assert!(rx.try_recv().is_err() && app.core.journal.entries.is_empty());
    }
}
