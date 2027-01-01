//! Le bureau référence les conversations par index. Aucune copie des messages ou des droits.
use crate::preferences::Preferences;
use crate::session::{INVALID, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    #[default]
    Single,
    Left,
    Right,
    Top,
    Bottom,
    Wide,
    Trio,
    Grid,
}
impl Layout {
    /// Rectangles normalisés de la disposition, le premier reçoit l’onglet déplacé.
    pub fn cells(self) -> &'static [[f32; 4]] {
        use Layout::*;
        match self {
            Single => &[[0., 0., 1., 1.]],
            Left => &[[0., 0., 0.5, 1.], [0.5, 0., 1., 1.]],
            Right => &[[0.5, 0., 1., 1.], [0., 0., 0.5, 1.]],
            Top => &[[0., 0., 1., 0.5], [0., 0.5, 1., 1.]],
            Bottom => &[[0., 0.5, 1., 1.], [0., 0., 1., 0.5]],
            Wide => &[[0., 0., 2. / 3., 1.], [2. / 3., 0., 1., 1.]],
            Trio => &[[0., 0., 0.5, 1.], [0.5, 0., 1., 0.5], [0.5, 0.5, 1., 1.]],
            Grid => &[
                [0., 0., 0.5, 0.5],
                [0.5, 0., 1., 0.5],
                [0., 0.5, 0.5, 1.],
                [0.5, 0.5, 1., 1.],
            ],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Panel {
    Conversations,
    Commands,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tab {
    Chat(usize),
    Catalog,
}

/// Placement demandé dans la session. Le système reste libre de déplacer la fenêtre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    pub tab: Tab,
    pub screen: Option<usize>,
    pub slot: Option<usize>,
}

impl Placement {
    pub fn new(tab: Tab) -> Self {
        Self {
            tab,
            screen: None,
            slot: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    Customize {
        settings: Preferences,
    },
    Save {},
    Restore {},
    SavePreset {
        slot: u8,
    },
    LoadPreset {
        slot: u8,
    },
    Overview {
        enabled: bool,
    },
    Project {
        panel: Panel,
        open: bool,
    },
    Select {
        index: usize,
    },
    Pin {
        index: usize,
    },
    Move {
        index: usize,
        to: usize,
    },
    Close {
        index: usize,
    },
    Arrange {
        layout: Layout,
        index: Option<usize>,
    },
    Undo {},
    Merge {},
    Float(Placement),
    Recall {
        tab: Option<Tab>,
    },
    Back {},
    Forward {},
    Detach {
        index: usize,
    },
    Attach {
        index: usize,
    },
}
#[derive(Clone, Serialize, PartialEq, Eq, Debug)]
pub struct Desktop {
    pub current: usize,
    pub settings: Preferences,
    pub projections: BTreeSet<Panel>,
    pub tabs: Vec<usize>,
    pub pinned: BTreeSet<usize>,
    pub layout: Layout,
    pub panes: Vec<usize>,
    pub detached: BTreeSet<usize>,
    pub windows: Vec<Placement>,
    #[serde(skip)]
    previous: Option<(Layout, Vec<usize>, usize)>,
    #[serde(skip)]
    back: Vec<usize>,
    #[serde(skip)]
    forward: Vec<usize>,
}
impl Default for Desktop {
    fn default() -> Self {
        Self {
            current: 0,
            settings: Preferences::default(),
            projections: BTreeSet::new(),
            tabs: vec![0],
            pinned: BTreeSet::new(),
            layout: Layout::Single,
            panes: vec![0],
            detached: BTreeSet::new(),
            windows: vec![],
            previous: None,
            back: vec![],
            forward: vec![],
        }
    }
}
impl Desktop {
    pub fn floating(&self, tab: Tab) -> bool {
        self.windows.iter().any(|w| w.tab == tab)
    }
    pub(crate) fn release(&mut self, index: usize) {
        self.detached.remove(&index);
        self.windows.retain(|w| w.tab != Tab::Chat(index));
    }
    pub(crate) fn recall_all(&mut self) {
        self.windows.clear();
        self.detached.clear();
        self.projections.clear();
    }
    pub fn can_undo(&self) -> bool {
        self.previous.is_some()
    }
    pub fn can_back(&self) -> bool {
        !self.back.is_empty()
    }
    pub fn can_forward(&self) -> bool {
        !self.forward.is_empty()
    }
    fn focus(&mut self, index: usize) {
        if !self.tabs.contains(&index) {
            self.tabs.push(index)
        }
        if !self.panes.contains(&index) {
            let slot = self.panes.iter().position(|&i| i == self.current).unwrap();
            self.panes[slot] = index;
        }
        self.current = index;
    }
    pub(crate) fn select(&mut self, index: usize) {
        if self.current != index {
            self.back.push(self.current);
            self.forward.clear();
            self.focus(index);
        }
    }
    pub fn apply(&mut self, change: Change, count: usize) -> Result<()> {
        use Change::*;
        let position = |index: usize| self.tabs.iter().position(|&i| i == index).ok_or(INVALID);
        match change {
            Customize { settings } => self.settings = settings.checked()?,
            Save {} => self.settings.save()?,
            Restore {} => self.settings = Preferences::restore()?,
            SavePreset { slot } => self.settings.save_preset(slot)?,
            LoadPreset { slot } => self.settings = Preferences::load_preset(slot)?,
            Overview { enabled } => {
                if enabled && self.layout != Layout::Single {
                    self.apply(
                        Arrange {
                            layout: Layout::Single,
                            index: None,
                        },
                        count,
                    )?;
                }
                self.settings.overview = enabled;
            }
            Project { panel, open } => {
                if open {
                    self.projections.insert(panel);
                } else {
                    self.projections.remove(&panel);
                }
            }
            Select { index } if index < count => self.select(index),
            Back {} => {
                let i = self.back.pop().ok_or(INVALID)?;
                self.forward.push(self.current);
                self.focus(i)
            }
            Forward {} => {
                let i = self.forward.pop().ok_or(INVALID)?;
                self.back.push(self.current);
                self.focus(i)
            }
            Pin { index } if index < count => {
                if let Ok(pos) = position(index) {
                    self.tabs.remove(pos);
                }
                let was_pinned = self.pinned.remove(&index);
                self.tabs.insert(self.pinned.len(), index);
                if !was_pinned {
                    self.pinned.insert(index);
                }
            }
            Move { index, to }
                if to < self.tabs.len()
                    && self.pinned.contains(&index) == (to < self.pinned.len()) =>
            {
                let pos = position(index)?;
                self.tabs.remove(pos);
                self.tabs.insert(to, index);
            }
            Close { index } if self.tabs.len() > 1 && !self.pinned.contains(&index) => {
                let pos = position(index)?;
                self.tabs.remove(pos);
                self.release(index);
                if self.current == index {
                    self.current = self.tabs[pos.min(self.tabs.len() - 1)]
                }
                if self.panes.contains(&index) {
                    self.layout = Layout::Single;
                    self.panes = vec![self.current]
                }
                self.previous = None;
            }
            Arrange { layout, index } => {
                let index = index.unwrap_or(self.current);
                position(index)?;
                let n = layout.cells().len();
                if self.tabs.len() < n {
                    return Err(INVALID);
                }
                let mut panes = vec![index];
                for &i in std::iter::once(&self.current)
                    .chain(&self.panes)
                    .chain(&self.tabs)
                {
                    if panes.len() == n {
                        break;
                    }
                    if !panes.contains(&i) {
                        panes.push(i)
                    }
                }
                self.previous = Some((self.layout, self.panes.clone(), self.current));
                self.layout = layout;
                self.panes = panes;
                self.current = index;
            }
            Undo {} => {
                (self.layout, self.panes, self.current) = self.previous.take().ok_or(INVALID)?
            }
            Merge {} => {
                self.apply(
                    Arrange {
                        layout: Layout::Single,
                        index: None,
                    },
                    count,
                )?;
                self.recall_all();
            }
            Float(w) => {
                if let Tab::Chat(index) = w.tab {
                    position(index)?;
                }
                if w.screen == Some(0) || w.slot.is_some_and(|s| s >= 13) {
                    return Err(INVALID);
                }
                if let Some(window) = self.windows.iter_mut().find(|p| p.tab == w.tab) {
                    if w.screen.is_some() || w.slot.is_some() {
                        *window = w;
                    }
                } else {
                    self.windows.push(w);
                }
            }
            Recall { tab: None } => self.recall_all(),
            Recall { tab: Some(tab) } if self.floating(tab) => {
                self.windows.retain(|w| w.tab != tab);
            }
            Detach { index } => {
                position(index)?;
                self.detached.insert(index);
            }
            Attach { index } if self.detached.remove(&index) => {}
            _ => return Err(INVALID),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Change::*, *};
    #[test]
    fn floating_windows_validate_targets_and_preserve_layout() {
        let mut d = Desktop::default();
        d.apply(Select { index: 1 }, 2).unwrap();
        d.apply(
            Arrange {
                layout: Layout::Left,
                index: None,
            },
            2,
        )
        .unwrap();
        let before = d.clone();
        let change = serde_json::from_str::<Change>(
            r#"{"action":"float","tab":{"chat":0},"screen":2,"slot":4}"#,
        )
        .unwrap();
        d.apply(change, 2).unwrap();
        d.apply(change, 2).unwrap();
        d.apply(Float(Placement::new(Tab::Catalog)), 2).unwrap();
        assert_eq!(d.windows.len(), 2);
        for invalid in [
            Placement::new(Tab::Chat(2)),
            Placement {
                tab: Tab::Catalog,
                screen: Some(0),
                slot: None,
            },
            Placement {
                tab: Tab::Chat(0),
                screen: None,
                slot: Some(13),
            },
        ] {
            assert!(d.apply(Float(invalid), 2).is_err());
        }
        d.apply(Recall { tab: None }, 2).unwrap();
        assert_eq!(d, before);
    }
    #[test]
    fn placement_is_reversible_and_never_duplicates_a_tab() {
        let mut d = Desktop::default();
        for index in 1..4 {
            d.apply(Select { index }, 4).unwrap()
        }
        d.apply(Back {}, 4).unwrap();
        assert_eq!(d.current, 2);
        d.apply(Forward {}, 4).unwrap();
        d.apply(Pin { index: 2 }, 4).unwrap();
        assert_eq!(d.tabs[0], 2);
        assert!(d.apply(Close { index: 2 }, 4).is_err());
        assert!(d.apply(Move { index: 1, to: 0 }, 4).is_err());
        d.apply(Move { index: 1, to: 1 }, 4).unwrap();
        for layout in [
            Layout::Left,
            Layout::Right,
            Layout::Top,
            Layout::Bottom,
            Layout::Wide,
            Layout::Trio,
            Layout::Grid,
        ] {
            let before = d.clone();
            d.apply(
                Arrange {
                    layout,
                    index: Some(1),
                },
                4,
            )
            .unwrap();
            assert_eq!(d.panes[0], 1);
            assert_eq!(
                d.panes.iter().collect::<BTreeSet<_>>().len(),
                layout.cells().len()
            );
            let area: f32 = layout
                .cells()
                .iter()
                .map(|[a, b, c, e]| (c - a) * (e - b))
                .sum();
            assert!((area - 1.).abs() < 1e-5);
            d.apply(Undo {}, 4).unwrap();
            assert_eq!(d, before);
        }
        d.apply(Detach { index: 1 }, 4).unwrap();
        d.apply(Merge {}, 4).unwrap();
        assert!(d.detached.is_empty());
        d.apply(Close { index: 1 }, 4).unwrap();
        assert!(!d.tabs.contains(&1));
        assert!(
            d.apply(
                Arrange {
                    layout: Layout::Grid,
                    index: None
                },
                4
            )
            .is_err()
        );
    }
}
