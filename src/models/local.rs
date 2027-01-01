//! Vérification du moteur et des poids avant chaque génération locale.
use super::{engine, weights};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

const RUNTIME: &str = include_str!("../runtime.sha256");
pub const CANCELLED: &str = "Demande annulée.";

pub struct Prepared<S> {
    pub executable: PathBuf,
    pub args: Vec<String>,
    pub prompt: Vec<u8>,
    pub sheet: S,
    pub model: String,
    // Pin the inspected binaries and model parts throughout the child lifetime.
    _files: Vec<File>,
}

pub fn runtime(dir: &Path, cancelled: &dyn Fn() -> bool) -> Result<Vec<File>, &'static str> {
    const BAD: &str = "Moteur Relais absent ou non conforme au manifeste.";
    let mut files = Vec::new();
    let mut found = false;
    for entry in fs::read_dir(dir).map_err(|_| BAD)? {
        let path = entry.map_err(|_| BAD)?.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or(BAD)?
            .to_ascii_lowercase();
        if !name.ends_with(".dll") && !name.ends_with(".exe") {
            continue;
        }
        let key = format!("bin/{name}");
        let expected = RUNTIME
            .lines()
            .filter_map(|line| line.split_once("  "))
            .find(|(_, file)| *file == key)
            .ok_or(BAD)?
            .0;
        let meta = fs::symlink_metadata(&path).map_err(|_| BAD)?;
        let mut file = weights::open_regular(&path, &meta)
            .map_err(|_| BAD)?
            .ok_or(BAD)?;
        let mut digest = Sha256::new();
        weights::hash_stream(&mut file, &mut digest, cancelled).map_err(|_| BAD)?;
        if format!("{:x}", digest.finalize()) != expected {
            return Err(BAD);
        }
        found |= name == "llama-completion.exe";
        files.push(file);
    }
    if !found {
        return Err(BAD);
    }
    Ok(files)
}

pub trait Source {
    fn runtime_root(&self) -> &Path;
    fn weights_root(&self) -> &Path {
        self.runtime_root()
    }
}
impl Source for Path {
    fn runtime_root(&self) -> &Path {
        self
    }
}
impl Source for PathBuf {
    fn runtime_root(&self) -> &Path {
        self
    }
}

fn verified_pack(
    root: &(impl Source + ?Sized),
    id: Option<&str>,
    cancelled: &dyn Fn() -> bool,
) -> Result<(PathBuf, String, PathBuf, Vec<File>), &'static str> {
    let dir = weights::checked_directory(&root.runtime_root().join("bin"))?;
    let mut files = runtime(&dir, cancelled)?;
    let model = match id {
        Some(id) => id.to_owned(),
        None => weights::installation(root.weights_root())?.selected_id,
    };
    let (path, parts) = weights::verified(&model, &root.weights_root().join("models"), cancelled)?;
    files.extend(parts);
    Ok((dir, model, path, files))
}

pub fn prepare_input<S>(
    root: &(impl Source + ?Sized),
    id: Option<&str>,
    pipe: &str,
    cancelled: &dyn Fn() -> bool,
    system: &str,
    sheet: S,
    prompt: Vec<u8>,
) -> Result<Prepared<S>, &'static str> {
    let (dir, model, path, files) = verified_pack(root, id, cancelled)?;
    let args = plan(&model).arguments(
        path.to_str().ok_or("Chemin de modèle illisible.")?,
        system,
        pipe,
    )?;
    Ok(Prepared {
        executable: dir.join("llama-completion.exe"),
        args,
        prompt,
        sheet,
        model,
        _files: files,
    })
}

fn plan(id: &str) -> engine::Plan {
    engine::Plan {
        model: id.to_owned(),
        mode: "off".into(),
        depth: "fast".into(),
        temperature: Some(0.0),
        processors: std::thread::available_parallelism().map_or(1, |n| n.get() as u32),
        shared: true,
        graphics: false,
        tiles: false,
        draft: false,
        tokens: 350,
        tuning: None,
    }
}

/// Keep draining the pipe even when the answer exceeds the display budget.
pub fn read_answer(mut stream: impl Read) -> Result<String, &'static str> {
    const MAX: u64 = 65536;
    const BAD: &str = "Réponse absente ou illisible.";
    let mut bytes = vec![];
    stream
        .by_ref()
        .take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| BAD)?;
    if bytes.len() as u64 > MAX {
        let _ = io::copy(&mut stream, &mut io::sink());
        return Err("Réponse trop longue.");
    }
    let s = std::str::from_utf8(&bytes).map_err(|_| BAD)?.trim();
    let s = s.strip_suffix("[end of text]").unwrap_or(s).trim_end();
    if s.is_empty()
        || ["<think>", "</think>", "<|im_start|>", "<|im_end|>", "\0"]
            .iter()
            .any(|t| s.contains(t))
    {
        return Err(BAD);
    }
    Ok(s.to_owned())
}
