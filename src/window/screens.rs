//! Les coordonnées du bureau sont les pixels physiques Windows ou les points AppKit.
use super::egui::{Context, Rect, Vec2, ViewportCommand, pos2, vec2};

pub const SLOTS: [&str; 13] = [
    "Moitié gauche",
    "Moitié droite",
    "Moitié haute",
    "Moitié basse",
    "Quart supérieur gauche",
    "Quart supérieur droit",
    "Quart inférieur gauche",
    "Quart inférieur droit",
    "Deux tiers à gauche",
    "Dernier tiers à droite",
    "Premier tiers à gauche",
    "Deux tiers à droite",
    "Centrer",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub work: Rect,
    pub(super) primary: bool,
}

#[cfg(target_os = "macos")]
fn enumerate() -> Vec<Screen> {
    use objc2_app_kit::NSScreen;
    let Some(main) = objc2_foundation::MainThreadMarker::new() else {
        return vec![];
    };
    let screens = NSScreen::screens(main);
    let Some(first) = screens.first() else {
        return vec![];
    };
    let top = first.frame().size.height;
    screens
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let r = s.visibleFrame();
            let p = pos2(r.origin.x as f32, (top - r.origin.y - r.size.height) as f32);
            Screen {
                work: Rect::from_min_size(p, vec2(r.size.width as f32, r.size.height as f32)),
                primary: i == 0,
            }
        })
        .collect()
}

#[cfg(windows)]
fn enumerate() -> Vec<Screen> {
    use windows_sys::Win32::{
        Foundation::{LPARAM, RECT},
        Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO},
    };
    unsafe extern "system" fn collect(handle: HMONITOR, _: HDC, _: *mut RECT, ptr: LPARAM) -> i32 {
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: le rappel est synchrone et reçoit le moniteur ainsi que notre vecteur vivant.
        if unsafe { GetMonitorInfoW(handle, &mut info) } != 0 {
            let r = info.rcWork;
            let work = Rect::from_min_max(
                pos2(r.left as f32, r.top as f32),
                pos2(r.right as f32, r.bottom as f32),
            );
            unsafe { &mut *(ptr as *mut Vec<Screen>) }.push(Screen {
                work,
                primary: info.dwFlags & 1 != 0,
            });
        }
        1
    }
    let mut list = Vec::<Screen>::new();
    // SAFETY: accès exclusif du rappel pendant toute la durée de l’énumération.
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(collect),
            std::ptr::addr_of_mut!(list) as LPARAM,
        )
    };
    list
}

#[cfg(not(any(windows, target_os = "macos")))]
fn enumerate() -> Vec<Screen> {
    vec![]
}

pub fn list() -> Vec<Screen> {
    let mut screens = enumerate();
    screens.retain(|s| s.work.is_positive() && s.work.is_finite());
    screens.sort_by_key(|s| (!s.primary, s.work.left() as i32, s.work.top() as i32));
    screens
}
pub(super) fn scale(ctx: &Context) -> f32 {
    if cfg!(target_os = "macos") {
        ctx.zoom_factor()
    } else {
        ctx.pixels_per_point()
    }
}
pub(super) fn outer(ctx: &Context) -> Option<Rect> {
    ctx.input(|i| i.viewport().outer_rect)
        .map(|r| r * scale(ctx))
}
pub fn current(ctx: &Context, list: &[Screen]) -> usize {
    let Some(rect) = outer(ctx) else { return 0 };
    monitor(rect, list)
}
pub(super) fn monitor(rect: Rect, list: &[Screen]) -> usize {
    list.iter()
        .enumerate()
        .max_by_key(|(_, s)| {
            let r = s.work.intersect(rect);
            if r.is_positive() { r.area() as u64 } else { 0 }
        })
        .map_or(0, |(i, _)| i)
}
impl Screen {
    pub fn label(self, i: usize) -> String {
        let r = self.work;
        format!(
            "Écran {}{}  ·  {:.0} × {:.0}",
            i + 1,
            if self.primary { " principal" } else { "" },
            r.width(),
            r.height()
        )
    }
    pub fn target(self, slot: usize, old: Vec2, minimum: Vec2) -> Rect {
        // Grille commune aux divisions en deux et en trois, avec les mêmes bords arrondis.
        const CELLS: [[u8; 4]; 12] = [
            [0, 0, 3, 6],
            [3, 0, 6, 6],
            [0, 0, 6, 3],
            [0, 3, 6, 6],
            [0, 0, 3, 3],
            [3, 0, 6, 3],
            [0, 3, 3, 6],
            [3, 3, 6, 6],
            [0, 0, 4, 6],
            [4, 0, 6, 6],
            [0, 0, 2, 6],
            [2, 0, 6, 6],
        ];
        let work = self.work;
        let (p, size) = if let Some(&[x, y, r, b]) = CELLS.get(slot) {
            let at = |x, y| (work.size() * vec2(f32::from(x), f32::from(y)) / 6.).floor();
            let start = at(x, y);
            (work.min + start, at(r, b) - start)
        } else {
            (work.center() - old * 0.5, old)
        };
        let size = size.max(minimum).min(work.size());
        Rect::from_min_size(p.round().clamp(work.min, work.max - size), size)
    }
}

pub fn preview(ui: &super::egui::Ui, slot: usize, p: super::egui::Pos2) {
    let screen = Screen {
        work: Rect::from_min_size(p, vec2(20., 14.)),
        primary: false,
    };
    let colors = super::palette(ui.visuals().dark_mode);
    ui.painter().rect_filled(screen.work, 2., colors.line);
    ui.painter().rect_filled(
        screen.target(slot, vec2(12., 8.), Vec2::ZERO),
        1.,
        colors.accent,
    );
}

/// Après un changement de DPI, le cadre natif peut changer de taille une seconde fois.
pub struct Move {
    rect: Rect,
    attempts: u8,
}
impl Move {
    pub fn new(ctx: &Context, screen: Screen, slot: usize) -> Self {
        let size = outer(ctx).map_or(vec2(740., 580.) * scale(ctx), |r| r.size());
        Self {
            rect: screen.target(slot, size, vec2(320., 240.) * scale(ctx)),
            attempts: 0,
        }
    }
    pub(super) fn restore(rect: Rect) -> Self {
        Self { rect, attempts: 0 }
    }
    pub fn apply(&mut self, ctx: &Context) -> bool {
        let factor = scale(ctx);
        let (inner, outer) = ctx.input(|i| (i.viewport().inner_rect, i.viewport().outer_rect));
        let target = self.rect / factor;
        let frame = match (inner, outer) {
            (Some(i), Some(o)) => {
                if (o.min - target.min).length() < 1. && (o.max - target.max).length() < 1. {
                    return true;
                }
                (o.size() - i.size()).max(Vec2::ZERO)
            }
            _ => Vec2::ZERO,
        };
        if self.attempts == 0 {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
        }
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(target.min));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(
            (target.size() - frame).max(vec2(1., 1.)),
        ));
        self.attempts += 1;
        ctx.request_repaint_after(std::time::Duration::from_millis(85));
        self.attempts >= 4
    }
}

pub fn stranded(ctx: &Context, screens: &[Screen]) -> bool {
    !screens.is_empty()
        && outer(ctx).is_some_and(|r| {
            let bar = Rect::from_min_size(r.min, vec2(r.width(), 40. * scale(ctx)));
            !screens.iter().any(|s| {
                let common = bar.intersect(s.work);
                common.width() >= 64. && common.height() >= 8.
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_slots_fit_offset_displays_and_round_to_common_edges() {
        for factor in [1., 1.25, 1.5] {
            for (x, y, w, h) in [
                (0., 32., 1921., 1007.),
                (-1440., -220., 1440., 872.),
                (130., -1200., 1600., 1160.),
            ] {
                let work = Rect::from_min_size(pos2(x, y), vec2(w, h));
                let s = Screen {
                    work,
                    primary: false,
                };
                let slots: Vec<_> = (0..SLOTS.len())
                    .map(|slot| {
                        s.target(slot, vec2(690., 520.) * factor, vec2(300., 195.) * factor)
                    })
                    .collect();
                for r in &slots {
                    assert!(work.contains_rect(*r));
                    assert!(r.is_positive());
                }
                for (a, b) in [(0, 1), (4, 5), (6, 7), (8, 9), (10, 11)] {
                    assert_eq!(slots[a].right(), slots[b].left());
                }
                assert_eq!(slots[2].bottom(), slots[3].top());
                assert_eq!(slots[4].bottom(), slots[6].top());
                assert_eq!(slots[5].bottom(), slots[7].top());
                assert!((work.center() - slots[12].center()).length() < 1.);
                assert_eq!(s.target(12, work.size() * 2., Vec2::ZERO), work);
            }
        }
    }
}
