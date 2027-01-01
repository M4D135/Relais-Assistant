//! Uniquement des réglages de présentation bornés. Aucun chemin ou contenu de session.
use crate::session::{INVALID, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Columns {
    pub order: [usize; 4],
    pub visible: [bool; 4],
}
impl Default for Columns {
    fn default() -> Self {
        Self {
            order: [0, 1, 2, 3],
            visible: [true; 4],
        }
    }
}
impl Columns {
    pub fn widths(self, width: f32, weights: [f32; 4]) -> [f32; 4] {
        let sum: f32 = weights
            .iter()
            .enumerate()
            .filter(|(i, _)| self.visible[*i])
            .map(|(_, x)| x)
            .sum();
        std::array::from_fn(|i| {
            if self.visible[i] {
                width * weights[i] / sum.max(0.01)
            } else {
                0.
            }
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Preferences {
    pub overview: bool,
    pub order: [usize; 3],
    pub split: [u8; 2],
    pub conversations: Columns,
    pub commands: Columns,
    pub row_height: u8,
    pub tab_length: u8,
    pub catalog_slot: usize,
    pub theme: Theme,
    pub sidebar_right: bool,
    pub collapsed: bool,
    pub sidebar_width: u16,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            overview: true,
            order: [0, 1, 2],
            split: [50, 50],
            conversations: Columns::default(),
            commands: Columns::default(),
            row_height: 31,
            tab_length: 24,
            catalog_slot: 0,
            theme: Theme::System,
            sidebar_right: false,
            collapsed: false,
            sidebar_width: 214,
        }
    }
}
impl Preferences {
    pub fn checked(self) -> Result<Self> {
        let mut order = self.order;
        order.sort_unstable();
        if order != [0, 1, 2]
            || !self.split.iter().all(|n| (30..=70).contains(n))
            || !(24..=56).contains(&self.row_height)
            || !(12..=60).contains(&self.tab_length)
            || !(160..=440).contains(&self.sidebar_width)
            || self.catalog_slot > 100000
        {
            return Err(INVALID);
        }
        for (mut cols, required) in [(self.conversations, 1), (self.commands, 0)] {
            cols.order.sort_unstable();
            if cols.order != [0, 1, 2, 3] || !cols.visible[required] {
                return Err(INVALID);
            }
        }
        Ok(self)
    }
    fn file() -> Result<PathBuf> {
        Ok(std::env::current_exe()
            .map_err(|_| INVALID)?
            .with_file_name("affichage.json"))
    }
    pub fn restore() -> Result<Self> {
        Self::read(&Self::file()?)
    }
    fn read(path: &Path) -> Result<Self> {
        match path.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Ok(m) if m.is_file() && m.len() <= 4096 => {}
            _ => return Err(INVALID),
        }
        let bytes = fs::read(path).map_err(|_| INVALID)?;
        serde_json::from_slice::<Self>(&bytes)
            .map_err(|_| INVALID)?
            .checked()
    }
    fn preset(slot: u8) -> Result<PathBuf> {
        if !(1..=3).contains(&slot) {
            return Err(INVALID);
        }
        Ok(Self::file()?.with_file_name(format!("affichage-{slot}.json")))
    }
    pub(crate) fn load_preset(slot: u8) -> Result<Self> {
        let path = Self::preset(slot)?;
        if !path.try_exists().map_err(|_| INVALID)? {
            return Err("Aucune présentation enregistrée à cet emplacement.");
        }
        Self::read(&path)
    }
    pub(crate) fn save_preset(self, slot: u8) -> Result<()> {
        self.write(Self::preset(slot)?)
    }
    pub fn save(self) -> Result<()> {
        self.write(Self::file()?)
    }
    fn write(self, path: PathBuf) -> Result<()> {
        Self::read(&path)?;
        let bytes = serde_json::to_vec_pretty(&self.checked()?).map_err(|_| INVALID)?;
        replace(&path, &bytes)
    }
}

/// Écrire dans le même dossier puis remplacer la version précédente en une opération.
pub(crate) fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    let temp = path.with_file_name(format!(".affichage-{}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&temp)
        .map_err(|_| "Impossible de créer le fichier de préférences.")?;
    let write = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    if write.and_then(|_| fs::rename(&temp, path)).is_err() {
        let _ = fs::remove_file(temp);
        return Err("Impossible d’enregistrer la disposition.");
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout_limits_include_the_compact_and_large_desktops() {
        for (sidebar_width, row_height, valid) in [
            (160, 24, true),
            (440, 56, true),
            (159, 24, false),
            (441, 24, false),
            (214, 23, false),
            (214, 57, false),
        ] {
            assert_eq!(
                Preferences {
                    sidebar_width,
                    row_height,
                    ..Default::default()
                }
                .checked()
                .is_ok(),
                valid
            )
        }
    }
    #[test]
    fn only_layout_can_survive_a_restart() {
        let mut p = Preferences {
            order: [1, 2, 0],
            split: [38, 67],
            ..Default::default()
        };
        p.commands.visible[2] = false;
        let s = serde_json::to_string(&p).unwrap();
        assert_eq!(
            serde_json::from_str::<Preferences>(&s)
                .unwrap()
                .checked()
                .unwrap(),
            p
        );
        assert!(serde_json::from_str::<Preferences>(r#"{"account":"Démo"}"#).is_err());
        assert_eq!(p.commands.widths(100., [1.; 4])[2], 0.);
        for bad in [
            Preferences {
                order: [0, 0, 1],
                ..p
            },
            Preferences {
                split: [0, 50],
                ..p
            },
            Preferences { row_height: 0, ..p },
        ] {
            assert!(bad.checked().is_err())
        }
        p.commands.visible[0] = false;
        assert!(p.checked().is_err())
    }
}
