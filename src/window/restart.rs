//! La reprise ne connaît que des numéros d’onglets et des rectangles, jamais les échanges.
use super::{
    Window,
    egui::{self, Context, Rect, ViewportCommand, vec2},
    screens::{self, Screen},
};
use crate::{
    desktop::{Desktop, Layout, Panel, Placement, Tab},
    preferences::{Preferences, replace},
    session::{Conversation, INVALID, Result},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

const UNAVAILABLE: &str = "Disposition inaccessible. Vérifiez le dossier de préférences.";
const DAMAGED: &str = "Disposition illisible. Le fichier existant est conservé.";
const LIMIT: usize = 512 * 1024;
type Area = [i32; 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Owner {
    Desk,
    Interactive(Tab),
    Preview(usize),
    Panel(Panel),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Position {
    owner: Owner,
    screen: usize,
    bounds: Area,
    maximized: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Workspace {
    screens: Vec<Area>,
    windows: Vec<Position>,
    settings: Preferences,
    tabs: Vec<usize>,
    pinned: usize,
    active: usize,
    catalog: bool,
    layout: Layout,
    panes: Vec<usize>,
}

fn area(r: Rect) -> Area {
    [r.left(), r.top(), r.width(), r.height()].map(|v| v.round() as i32)
}
fn valid([x, y, w, h]: Area) -> bool {
    (-1_000_000..=1_000_000).contains(&x)
        && (-1_000_000..=1_000_000).contains(&y)
        && (1..=100_000).contains(&w)
        && (1..=100_000).contains(&h)
}
fn topology(screens: &[Screen]) -> Vec<Area> {
    screens.iter().map(|s| area(s.work)).collect()
}

// Le Dock peut faire varier la zone utile de quelques points au démarrage.
fn same_area(a: Area, b: Area) -> bool {
    a.into_iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 4)
}
fn same_setup(a: &[Area], b: &[Area]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(&x, &y)| same_area(x, y))
}

impl Position {
    fn destination(self, old: &[Area], screens: &[Screen], scale: f32) -> Rect {
        let [x, y, w, h] = self.bounds;
        let [sx, sy, sw, sh] = old[self.screen];
        let matching = screens
            .iter()
            .find(|s| same_area(area(s.work), old[self.screen]));
        let target =
            matching.or_else(|| (old.len() == screens.len()).then(|| &screens[self.screen]));
        let work = target.unwrap_or(&screens[0]).work;
        let ratio = if matching.is_some() {
            egui::Vec2::splat(1.)
        } else {
            work.size() / vec2(sw as f32, sh as f32)
        };
        let minimum = match self.owner {
            Owner::Desk => vec2(700., 480.),
            Owner::Interactive(_) => vec2(300., 195.),
            _ => vec2(320., 240.),
        } * scale;
        // Une fenêtre peut chevaucher deux moniteurs sans que sa barre de titre soit perdue.
        let original =
            Rect::from_min_size(egui::pos2(x as f32, y as f32), vec2(w as f32, h as f32));
        if original.size().min(minimum) == minimum
            && same_setup(old, &topology(screens))
            && !work.contains_rect(original)
            && screens.iter().any(|s| s.work.contains(original.min))
            && screens.iter().any(|s| s.work.contains(original.max))
        {
            return original;
        }
        let size = (vec2(w as f32, h as f32) * ratio)
            .round()
            .max(minimum)
            .min(work.size());
        let origin = if target.is_none() {
            work.center() - size * 0.5
        } else {
            work.min + vec2((x - sx) as f32, (y - sy) as f32) * ratio
        };
        Rect::from_min_size(origin.round().clamp(work.min, work.max - size), size)
    }
}
impl Workspace {
    fn checked(&self) -> Result<()> {
        let tabs: BTreeSet<_> = self.tabs.iter().copied().collect();
        if self.screens.is_empty()
            || self.screens.len() > 64
            || !self.screens.iter().copied().all(valid)
            || self.windows.is_empty()
            || self.windows.len() > 65
            || self.tabs.len() != tabs.len()
            || tabs.last().is_none_or(|n| *n >= 4096)
            || self.pinned > tabs.len()
            || !self.panes.contains(&self.active)
            || self.layout.cells().len() != self.panes.len()
            || self.panes.iter().any(|i| !tabs.contains(i))
            || self.panes.iter().collect::<BTreeSet<_>>().len() != self.panes.len()
        {
            return Err(INVALID);
        }
        self.settings.checked()?;
        let mut keys = BTreeSet::new();
        for p in &self.windows {
            if !keys.insert(p.owner)
                || p.screen >= self.screens.len()
                || !valid(p.bounds)
                || matches!(p.owner,Owner::Interactive(Tab::Chat(i))|Owner::Preview(i) if !tabs.contains(&i))
            {
                return Err(INVALID);
            }
        }
        if !keys.contains(&Owner::Desk) {
            return Err(INVALID);
        }
        Ok(())
    }
    fn desktop(&self) -> Desktop {
        let mut d = Desktop::default();
        d.settings = self.settings;
        d.current = self.active;
        d.tabs.clone_from(&self.tabs);
        d.panes.clone_from(&self.panes);
        d.layout = self.layout;
        d.pinned.extend(self.tabs.iter().take(self.pinned));
        for w in &self.windows {
            match w.owner {
                Owner::Desk => (),
                Owner::Interactive(tab) => d.windows.push(Placement::new(tab)),
                Owner::Preview(i) => {
                    d.detached.insert(i);
                }
                Owner::Panel(panel) => {
                    d.projections.insert(panel);
                }
            }
        }
        d
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    automatic: bool,
    profiles: Vec<Workspace>,
}
impl Default for File {
    fn default() -> Self {
        Self {
            automatic: true,
            profiles: vec![],
        }
    }
}
impl File {
    fn load(path: &Path) -> Result<Self> {
        match path.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Ok(m) if m.is_file() && m.len() <= LIMIT as u64 => (),
            _ => return Err(DAMAGED),
        }
        let doc: Self = serde_json::from_slice(&fs::read(path).map_err(|_| UNAVAILABLE)?)
            .map_err(|_| DAMAGED)?;
        if doc.profiles.len() > 4 || doc.profiles.iter().any(|p| p.checked().is_err()) {
            return Err(DAMAGED);
        }
        Ok(doc)
    }
    fn save(&self, path: &Path) -> Result<()> {
        let dir = path.parent().ok_or(UNAVAILABLE)?;
        fs::create_dir_all(dir).map_err(|_| UNAVAILABLE)?;
        let bytes = serde_json::to_vec(self).map_err(|_| INVALID)?;
        if bytes.len() > LIMIT {
            return Err(INVALID);
        }
        replace(path, &bytes)
    }
    fn choose(&self, screens: &[Screen]) -> Option<&Workspace> {
        let current = topology(screens);
        self.profiles
            .iter()
            .find(|p| same_setup(&p.screens, &current))
            .or_else(|| self.profiles.first())
    }
    fn remember(&mut self, workspace: Workspace) {
        self.profiles
            .retain(|p| !same_setup(&p.screens, &workspace.screens));
        self.profiles.insert(0, workspace);
        self.profiles.truncate(4);
    }
}

pub(super) fn path() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    #[cfg(target_os = "macos")]
    let base = PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support");
    #[cfg(not(any(windows, target_os = "macos")))]
    let base = PathBuf::from(std::env::var_os("XDG_CONFIG_HOME")?);
    base.is_absolute()
        .then(|| base.join("Relais-Assistant").join("fenetres-v1.json"))
}

#[derive(Default)]
pub(super) struct Memory {
    path: Option<PathBuf>,
    file: File,
    screens: Vec<Screen>,
    refresh: f64,
    observed: BTreeMap<Owner, Position>,
    restoring: BTreeMap<Owner, (screens::Move, bool)>,
    changed: bool,
    last: Option<Workspace>,
    dirty: Option<f64>,
    manual: bool,
}

impl Memory {
    pub(super) fn open(
        &mut self,
        path: PathBuf,
        screens: Vec<Screen>,
        scale: f32,
    ) -> Result<Option<(Desktop, bool)>> {
        let file = File::load(&path)?;
        let mut result = None;
        if !screens.is_empty()
            && let Some(saved) = file.choose(&screens)
        {
            for &p in &saved.windows {
                let rect = p.destination(&saved.screens, &screens, scale);
                self.restoring
                    .insert(p.owner, (screens::Move::restore(rect), p.maximized));
                self.observed.insert(
                    p.owner,
                    Position {
                        bounds: area(rect),
                        screen: screens::monitor(rect, &screens),
                        ..p
                    },
                );
            }
            self.last = Some(saved.clone());
            result = Some((saved.desktop(), saved.catalog));
        }
        self.screens = screens;
        self.file = file;
        self.path = Some(path);
        Ok(result)
    }

    pub(super) fn begin(&mut self, ctx: &Context) {
        if self.path.is_none() {
            return;
        }
        self.changed = false;
        let time = ctx.input(|i| i.time);
        if time >= self.refresh {
            let fresh = screens::list();
            if !fresh.is_empty() && fresh != self.screens {
                self.changed = !same_setup(&topology(&fresh), &topology(&self.screens));
                self.screens = fresh;
                if self.changed {
                    self.restoring.clear();
                }
            }
            self.refresh = time + 1.;
        }
        self.track(ctx, Owner::Desk);
    }
    pub(super) fn track(&mut self, ctx: &Context, owner: Owner) {
        if self.path.is_none() || self.screens.is_empty() {
            return;
        }
        if self.changed && screens::stranded(ctx, &self.screens) {
            self.restoring
                .insert(owner, (screens::Move::new(ctx, self.screens[0], 12), false));
        }
        if let Some((movement, max)) = self.restoring.get_mut(&owner) {
            if movement.apply(ctx) {
                if *max {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
                }
                self.restoring.remove(&owner);
                ctx.request_repaint();
            }
            return;
        }
        let (minimized, maximized) = ctx.input(|i| {
            (
                i.viewport().minimized == Some(true),
                i.viewport().maximized == Some(true),
            )
        });
        if minimized {
            return;
        }
        let Some(rect) = screens::outer(ctx) else {
            return;
        };
        if !rect.is_positive() || !rect.is_finite() {
            return;
        }
        let screen = screens::monitor(rect, &self.screens);
        let mut bounds = area(rect);
        if maximized
            && let Some(p) = self.observed.get(&owner)
            && p.screen == screen
        {
            bounds = p.bounds;
        }
        self.observed.insert(
            owner,
            Position {
                owner,
                screen,
                bounds,
                maximized,
            },
        );
    }
    fn capture(&mut self, d: &Desktop, catalog: bool) -> Option<Workspace> {
        let mut keys = vec![Owner::Desk];
        keys.extend(d.windows.iter().map(|p| Owner::Interactive(p.tab)));
        keys.extend(d.detached.iter().copied().map(Owner::Preview));
        keys.extend(d.projections.iter().copied().map(Owner::Panel));
        let current: BTreeSet<_> = keys.iter().copied().collect();
        self.observed.retain(|key, _| current.contains(key));
        self.restoring.retain(|key, _| current.contains(key));
        if !self.restoring.is_empty() {
            return None;
        }
        let windows = keys
            .iter()
            .map(|k| self.observed.get(k).copied())
            .collect::<Option<_>>()?;
        Some(Workspace {
            screens: topology(&self.screens),
            windows,
            settings: d.settings,
            tabs: d.tabs.clone(),
            pinned: d.pinned.len(),
            active: d.current,
            catalog,
            layout: d.layout,
            panes: d.panes.clone(),
        })
    }
    pub(super) fn end(&mut self, ctx: &Context, d: &Desktop, catalog: bool) -> Result<bool> {
        if self.path.is_none() {
            return Ok(false);
        }
        let Some(current) = self.capture(d, catalog) else {
            return Ok(false);
        };
        let time = ctx.input(|i| i.time);
        if self.last.as_ref() != Some(&current) {
            current.checked()?;
            self.last = Some(current);
            if self.file.automatic {
                self.dirty = Some(time + 0.85);
            }
        }
        if self.manual || self.dirty.is_some_and(|t| t <= time) {
            let manual = std::mem::take(&mut self.manual);
            self.flush(manual)?;
            return Ok(manual);
        }
        if let Some(t) = self.dirty {
            ctx.request_repaint_after(Duration::from_secs_f64((t - time).max(0.01)));
        }
        Ok(false)
    }
    fn flush(&mut self, manual: bool) -> Result<()> {
        self.dirty = None;
        if let (Some(path), Some(layout)) = (&self.path, &self.last) {
            let mut next = File::load(path)?;
            // Respecter une désactivation effectuée dans une autre instance.
            if !manual && !next.automatic {
                self.file = next;
                return Ok(());
            }
            next.remember(layout.clone());
            next.save(path)?;
            self.file = next;
        }
        Ok(())
    }
    pub(super) fn finish(&mut self) {
        if self.file.automatic && self.dirty.is_some() {
            let _ = self.flush(false);
        }
    }
    pub(super) fn controls(&mut self, ui: &mut egui::Ui, feedback: &mut String) {
        ui.strong("Fenêtres au prochain lancement");
        let Some(path) = self.path.as_ref().filter(|_| !self.screens.is_empty()) else {
            ui.label("Mémoire des fenêtres indisponible.");
            return;
        };
        ui.small("Positions, tailles et onglets par configuration d’écrans. Les conversations seront vides.");
        let mut automatic = self.file.automatic;
        if ui
            .checkbox(&mut automatic, "Actualiser automatiquement la disposition")
            .changed()
        {
            match File::load(path).and_then(|mut next| {
                next.automatic = automatic;
                next.save(path)?;
                Ok(next)
            }) {
                Ok(next) => {
                    self.file = next;
                    self.dirty = None;
                    self.manual = automatic;
                    feedback.clear();
                }
                Err(e) => *feedback = e.into(),
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Mémoriser maintenant").clicked() {
                self.manual = true;
                *feedback = "Enregistrement en cours…".into();
            }
            if ui.button("Oublier les dispositions").clicked() {
                let cleared = File {
                    automatic: false,
                    profiles: vec![],
                };
                match cleared.save(path) {
                    Ok(()) => {
                        self.file = cleared;
                        self.dirty = None;
                        self.manual = false;
                        *feedback =
                            "Dispositions oubliées. Mise à jour automatique désactivée.".into();
                    }
                    Err(e) => *feedback = e.into(),
                }
            }
        });
    }
}
impl Window {
    pub(super) fn reopen(&mut self, path: PathBuf, scale: f32) -> Result<()> {
        if let Some((desktop, catalog)) = self.nav.restart.open(path, screens::list(), scale)? {
            let count = desktop.tabs.iter().max().copied().ok_or(INVALID)? + 1;
            self.core.chats.resize_with(count, Conversation::default);
            self.core.desktop = desktop;
            self.nav.tools = catalog;
        }
        Ok(())
    }
    pub(super) fn remember(&mut self, ctx: &Context) {
        if self.nav.masked {
            return;
        }
        match self
            .nav
            .restart
            .end(ctx, &self.core.desktop, self.nav.tools)
        {
            Ok(true) => self.nav.feedback = "Disposition mémorisée pour ces écrans.".into(),
            Ok(false) => (),
            Err(e) => {
                self.nav.feedback = e.into();
                self.core.notice = e.into();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::Change;
    use egui::{RawInput, ViewportId, pos2};

    fn screen(x: f32, y: f32, w: f32, h: f32) -> Screen {
        Screen {
            primary: x == 0.,
            work: Rect::from_min_size(pos2(x, y), vec2(w, h)),
        }
    }
    fn desk() -> Position {
        Position {
            owner: Owner::Desk,
            screen: 0,
            bounds: [75, 88, 1010, 720],
            maximized: false,
        }
    }
    #[test]
    fn exact_position_dpi_and_missing_display() {
        let screens = [
            screen(0., 0., 1920., 1040.),
            screen(-1600., -80., 1600., 900.),
        ];
        let old = topology(&screens);
        let p = Position {
            owner: Owner::Interactive(Tab::Chat(2)),
            screen: 1,
            bounds: [-1500, 20, 800, 400],
            maximized: false,
        };
        assert_eq!(area(p.destination(&old, &screens, 1.)), p.bounds);
        let across = Position {
            bounds: [-350, 90, 750, 610],
            ..p
        };
        assert_eq!(area(across.destination(&old, &screens, 1.)), across.bounds);
        let other = [screens[0], screen(1920., 30., 2000., 1125.)];
        assert_eq!(
            area(p.destination(&old, &other, 1.25)),
            [2045, 155, 1000, 500]
        );
        let only = &screens[..1];
        let fallback = p.destination(&old, only, 1.);
        assert!(only[0].work.contains_rect(fallback));
        assert!((fallback.center() - only[0].work.center()).length() < 1.);
        let small = [screen(0., 0., 600., 400.)];
        assert_eq!(desk().destination(&old, &small, 2.), small[0].work);
    }
    #[test]
    fn small_work_area_changes_keep_the_profile_and_window_size() {
        let first = screen(0., 35., 1710., 989.);
        let second = screen(-1710., 35., 1710., 989.);
        let current = [screen(0., 35., 1710., 991.)];
        for old in [topology(&[first]), topology(&[first, second])] {
            assert_eq!(area(desk().destination(&old, &current, 1.)), desk().bounds);
        }
        let edge = Position {
            bounds: [20, 306, 900, 720],
            ..desk()
        };
        assert_eq!(
            area(edge.destination(&topology(&current), &[first], 1.)),
            [20, 304, 900, 720]
        );
        let mut memory = Memory {
            screens: vec![first],
            ..Default::default()
        };
        memory.observed.insert(Owner::Desk, desk());
        let mut file = File::default();
        let mut profile = memory.capture(&Desktop::default(), false).unwrap();
        file.remember(profile.clone());
        profile.screens.push(area(second.work));
        file.remember(profile.clone());
        let mut single = file.choose(&current).unwrap().clone();
        assert_eq!(single.screens, topology(&[first]));
        single.screens = topology(&current);
        file.remember(single);
        assert_eq!(file.profiles.len(), 2);
        assert_eq!(file.choose(&[first, second]), Some(&profile));
    }
    #[test]
    fn separate_layouts_preserve_only_presentation_and_reject_bad_targets() {
        let (mut core, _tx, rx) = crate::controller::fixture();
        for _ in 1..4 {
            core.new_chat()
        }
        core.chats[2].input = "Saisie factice".into();
        let d = &mut core.desktop;
        for cmd in [
            Change::Pin { index: 2 },
            Change::Move { index: 3, to: 1 },
            Change::Arrange {
                layout: Layout::Trio,
                index: Some(1),
            },
            Change::Float(Placement::new(Tab::Chat(0))),
            Change::Float(Placement::new(Tab::Catalog)),
            Change::Detach { index: 3 },
            Change::Project {
                panel: Panel::Conversations,
                open: true,
            },
        ] {
            d.apply(cmd, 4).unwrap();
        }
        let mut memory = Memory {
            screens: vec![
                screen(0., 0., 1920., 1040.),
                screen(-1440., 32., 1440., 860.),
            ],
            ..Default::default()
        };
        for owner in [
            Owner::Desk,
            Owner::Interactive(Tab::Chat(0)),
            Owner::Interactive(Tab::Catalog),
            Owner::Preview(3),
            Owner::Panel(Panel::Conversations),
        ] {
            memory.observed.insert(owner, Position { owner, ..desk() });
        }
        let profile = memory.capture(d, false).unwrap();
        profile.checked().unwrap();
        assert_eq!(profile.desktop().tabs, [2, 3, 0, 1]);
        assert_eq!(profile.desktop().pinned, d.pinned);
        assert_eq!(profile.desktop().panes, d.panes);
        assert_eq!(profile.desktop().layout, d.layout);
        assert_eq!(profile.desktop().windows, d.windows);
        assert_eq!(profile.desktop().detached, d.detached);
        assert_eq!(profile.desktop().projections, d.projections);
        let mut file = File::default();
        file.remember(profile.clone());
        let mut single = profile.clone();
        single.screens.pop();
        single.windows.truncate(1);
        file.remember(single);
        let bytes = serde_json::to_string(&file).unwrap();
        for secret in ["Saisie", "Demo", "CompteTest", "Extrait", "ProfilTest"] {
            assert!(!bytes.contains(secret));
        }
        let decoded: File = serde_json::from_str(&bytes).unwrap();
        assert_eq!(decoded.choose(&memory.screens), Some(&profile));
        assert_eq!(
            decoded.choose(&memory.screens[..1]).unwrap().windows.len(),
            1
        );
        assert!(rx.try_recv().is_err());
        let mut bad = profile.clone();
        bad.windows.push(desk());
        assert!(bad.checked().is_err());
        bad = profile.clone();
        bad.windows[1].screen = 10;
        assert!(bad.checked().is_err());
        bad = profile;
        bad.panes[0] = usize::MAX;
        assert!(bad.checked().is_err());
    }
    #[test]
    fn automatic_manual_and_last_normal_rectangle_survive_exit() {
        let dir = std::env::temp_dir().join(format!("relais-test-fenetres-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("fenetres-v1.json");
        let ctx = Context::default();
        let screens = vec![screen(0., 0., 1920., 1040.)];
        let mut memory = Memory::default();
        assert!(
            memory
                .open(path.clone(), screens.clone(), 1.)
                .unwrap()
                .is_none()
        );
        let mut d = Desktop::default();
        let frame = |mem: &mut Memory, d: &Desktop, time: f64, maximized: bool, minimized: bool| {
            let mut raw = RawInput {
                time: Some(time),
                ..Default::default()
            };
            let v = raw.viewports.get_mut(&ViewportId::ROOT).unwrap();
            v.minimized = Some(minimized);
            v.maximized = Some(maximized);
            v.outer_rect = Some(if maximized || minimized {
                screens[0].work
            } else {
                Rect::from_min_size(pos2(75., 88.), vec2(1010., 720.))
            });
            let _ = ctx.run(raw, |ctx| {
                mem.track(ctx, Owner::Desk);
                mem.end(ctx, d, false).unwrap();
            });
        };
        frame(&mut memory, &d, 0., false, false);
        assert!(!path.exists());
        frame(&mut memory, &d, 1., false, false);
        assert!(path.exists());
        frame(&mut memory, &d, 1.1, true, false);
        frame(&mut memory, &d, 1.2, false, true);
        memory.finish();
        let mut file = File::load(&path).unwrap();
        assert_eq!(
            file.profiles[0].windows[0],
            Position {
                maximized: true,
                ..desk()
            }
        );
        file.automatic = false;
        file.save(&path).unwrap();
        d.settings.sidebar_width = 331;
        frame(&mut memory, &d, 2., false, false);
        memory.finish();
        assert_ne!(
            File::load(&path).unwrap().profiles[0]
                .settings
                .sidebar_width,
            331
        );
        memory.manual = true;
        frame(&mut memory, &d, 3., false, false);
        let (opened, _) = Memory::default()
            .open(path.clone(), screens, 1.)
            .unwrap()
            .unwrap();
        assert_eq!(opened.settings.sidebar_width, 331);
        fs::write(&path, b"{").unwrap();
        assert!(File::load(&path).is_err());
        assert!(memory.flush(true).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"{");
        fs::remove_dir_all(dir).unwrap();
    }
}
