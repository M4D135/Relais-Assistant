//! Connecteurs choisis dans la fenêtre. Un canal privé par processus, aucun port.
use crate::session::{self, Call, Catalog, Event, INVALID, Result, STALE, Source, plan::Run};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::time::{Duration, Instant};

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Product {
    pub app: String,
    pub executable: PathBuf,
    pub sha256: String,
}
impl Product {
    fn validate(&self) -> Result<()> {
        let Self {
            app,
            executable,
            sha256,
        } = self;
        if app.is_empty()
            || app.len() > 40
            || !app
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            || !executable.is_absolute()
            || sha256.len() != 64
            || !sha256.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err(INVALID);
        }
        Ok(())
    }
}
// Un seul nom de transport WAPT par installation. Les appels et le journal
// conservent cet identifiant exact, y compris si le nom affiché diffère.
pub(crate) static WAPT_APP: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub(crate) fn opening_timeout(app: Option<&str>) -> Duration {
    if app.and_then(crate::support::product) == Some(crate::support::Product::Wapt) {
        Duration::from_secs(300)
    } else {
        Duration::from_secs(30)
    }
}
/// Associe un binaire vérifié sans le lancer. La configuration existante reste intacte.
pub fn bind_wapt(product: Product) -> Result<()> {
    let Product {
        app,
        executable,
        sha256,
    } = &product;
    product.validate()?;
    if app.eq_ignore_ascii_case("glpi-pilot") {
        return Err(INVALID);
    }
    let _verified = Connection::verified_file(&product)?;
    let value =
        serde_json::json!([{"app":app,"profile":"wapt","executable":executable,"sha256":sha256}]);
    let bytes = serde_json::to_vec_pretty(&value).map_err(|_| INVALID)?;
    if bytes.len() > 16384 {
        return Err(INVALID);
    }
    let path = std::env::current_exe()
        .map_err(|_| INVALID)?
        .with_file_name("connexions.json");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&path).map_err(
        |_| "Création impossible. Vérifiez le dossier et la présence de connexions.json.",
    )?;
    if file
        .write_all(&bytes)
        .and_then(|_| file.sync_all())
        .is_err()
    {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(INVALID);
    }
    Ok(())
}
pub fn products() -> Result<Vec<Product>> {
    configured("connexions.json")
}
pub(crate) fn configured(name: &str) -> Result<Vec<Product>> {
    let file = std::env::current_exe()
        .map_err(|_| INVALID)?
        .with_file_name(name);
    if !file.try_exists().map_err(|_| INVALID)? {
        return Ok(vec![]);
    }
    let bytes = std::fs::read(file).map_err(|_| INVALID)?;
    if bytes.len() > 16384 {
        return Err(INVALID);
    }
    #[derive(Deserialize)]
    #[serde(untagged, deny_unknown_fields)]
    enum Entry {
        Standard(Product),
        Profile {
            app: String,
            executable: PathBuf,
            sha256: String,
            profile: String,
        },
    }
    let entries: Vec<Entry> = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
    let mut alias = None;
    let mut items = Vec::new();
    for entry in entries {
        items.push(match entry {
            Entry::Standard(product) => product,
            Entry::Profile {
                app,
                executable,
                sha256,
                profile,
            } if name == "connexions.json"
                && profile == "wapt"
                && !app.eq_ignore_ascii_case("glpi-pilot")
                && alias.is_none() =>
            {
                alias = Some(app.clone());
                Product {
                    app,
                    executable,
                    sha256,
                }
            }
            _ => return Err(INVALID),
        });
    }
    if items.len() > 8 {
        return Err(INVALID);
    }
    for (i, p) in items.iter().enumerate() {
        p.validate()?;
        if items[..i].iter().any(|q| q.app == p.app) {
            return Err(INVALID);
        }
    }
    if let Some(alias) = alias {
        if items
            .iter()
            .any(|p| p.app != alias && p.app.eq_ignore_ascii_case("wapt"))
        {
            return Err(INVALID);
        }
        if WAPT_APP.get_or_init(|| alias.clone()) != &alias {
            return Err(INVALID);
        }
    }
    Ok(items)
}
#[derive(Debug, PartialEq, Eq)]
pub enum Update {
    Session,
    Draft(bool),
    Result,
    Refused,
}
pub struct Link {
    pub source: Source,
    pub pending: Option<u64>,
    pub catalog: Catalog,
    call: Option<u64>,
    since: Instant,
    pub connection: Connection,
}
pub struct Connection {
    child: Option<Child>,
    pub events: Receiver<Event>,
    pub output: SyncSender<Vec<u8>>,
}
impl Drop for Connection {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
impl Connection {
    #[cfg(test)]
    pub(crate) fn fixture() -> (Self, SyncSender<Event>, Receiver<Vec<u8>>) {
        let (tx, events) = mpsc::sync_channel(12);
        let (output, rx) = mpsc::sync_channel(4);
        (
            Self {
                child: None,
                events,
                output,
            },
            tx,
            rx,
        )
    }
    pub fn parent() -> Self {
        Self::new(None, std::io::stdin(), std::io::stdout())
    }
    pub fn launch(product: &Product) -> Result<Self> {
        let mut child = Self::spawn(product, "--relais-stdio-v1")?;
        let input = child.stdout.take().ok_or(INVALID)?;
        let output = child.stdin.take().ok_or(INVALID)?;
        Ok(Self::new(Some(child), input, output))
    }
    fn verified_file(product: &Product) -> Result<std::fs::File> {
        let path = &product.executable;
        #[cfg(windows)]
        if !matches!(path.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
        {
            return Err(INVALID);
        }
        let mut options = std::fs::File::options();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1);
        }
        let mut file = options.open(path).map_err(|_| INVALID)?;
        if !file.metadata().is_ok_and(|m| m.is_file())
            || path.symlink_metadata().map_err(|_| INVALID)?.is_symlink()
        {
            return Err(INVALID);
        }
        let mut digest = Sha256::new();
        std::io::copy(&mut file, &mut digest).map_err(|_| INVALID)?;
        if !format!("{:x}", digest.finalize()).eq_ignore_ascii_case(&product.sha256) {
            return Err("Le connecteur a changé. Vérifiez son origine et son empreinte.");
        }
        Ok(file)
    }
    pub(crate) fn spawn(product: &Product, mode: &str) -> Result<Child> {
        let _verified = Self::verified_file(product)?;
        let path = &product.executable;
        let mut command = Command::new(path);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        command.env_clear();
        for key in [
            "SystemRoot",
            "USERPROFILE",
            "LOCALAPPDATA",
            "APPDATA",
            "WINDIR",
            "ProgramData",
            "TMP",
            "TEMP",
            "HOME",
            "TMPDIR",
            "LANG",
        ] {
            if let Some(v) = std::env::var_os(key) {
                command.env(key, v);
            }
        }
        command
            .current_dir(path.parent().ok_or(INVALID)?)
            .arg(mode)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| INVALID)
    }
    fn new(
        child: Option<Child>,
        input: impl Read + Send + 'static,
        mut writer: impl Write + Send + 'static,
    ) -> Self {
        let (sender, events) = mpsc::sync_channel(4);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(input);
            while let Ok(event) = session::read(&mut reader) {
                if sender.send(event).is_err() {
                    break;
                }
            }
        });
        let (output, requests) = mpsc::sync_channel::<Vec<u8>>(1);
        std::thread::spawn(move || {
            for bytes in requests {
                if writer
                    .write_all(&bytes)
                    .and_then(|_| writer.write_all(b"\n"))
                    .and_then(|_| writer.flush())
                    .is_err()
                {
                    break;
                }
            }
        });
        Self {
            child,
            events,
            output,
        }
    }
}
impl Link {
    pub fn accept(connection: Connection, source: Source, expected: Option<&str>) -> Result<Self> {
        source.validate()?;
        if expected.is_some_and(|app| source.app != app) {
            return Err(INVALID);
        }
        Ok(Self {
            connection,
            source,
            pending: None,
            catalog: Catalog::default(),
            call: None,
            since: Instant::now(),
        })
    }
    pub fn busy(&self) -> bool {
        self.pending.is_some() || self.call.is_some()
    }
    pub fn live(&self, now: u64) -> bool {
        (self.catalog.revision == 0
            || (self.catalog.active(now)
                && (self.catalog.ready(now) || self.since.elapsed() < Duration::from_secs(30))))
            && (!self.busy() || self.since.elapsed() < Duration::from_secs(180))
    }
    fn send(&mut self, frame: Vec<u8>) -> Result<()> {
        if frame.len() >= 16384 || self.busy() || !self.live(session::now()) {
            return Err(STALE);
        }
        self.connection
            .output
            .try_send(frame)
            .map_err(|_| INVALID)?;
        self.since = Instant::now();
        Ok(())
    }
    pub(crate) fn dispatch(&mut self, call: &Call) -> Result<()> {
        if crate::support::product(&self.source.app) == Some(crate::support::Product::Glpi)
            && call.name == "tickets.search"
            && !call
                .args
                .get("query")
                .and_then(serde_json::Value::as_str)
                .is_some_and(crate::support::valid_query)
        {
            return Err("Sujet de ticket invalide ou trop long pour GLPI Pilot.");
        }
        let frame = call.line()?;
        self.catalog
            .reserve(call, self.source.revision, session::now())?;
        self.send(frame)?;
        self.call = Some(call.id);
        Ok(())
    }
    pub fn receive(&mut self, event: Event, run: Option<&mut Run>, now: u64) -> Result<Update> {
        if !self.live(now) {
            return Err(STALE);
        }
        if let Event::Result { value, .. } = &event
            && session::credential(&value.to_string())
        {
            return Err(INVALID);
        }
        match event {
            Event::Login { .. } | Event::Catalog { .. } if !self.busy() => {
                self.catalog.receive(self.source.revision, now, event)?;
                self.since = Instant::now();
                Ok(Update::Session)
            }
            Event::Receipt { .. } => self.receipt(event).map(Update::Draft),
            Event::Result {
                v: 1, id, revision, ..
            } if self.call == Some(id)
                && revision == self.source.revision
                && self.catalog.ready(now) =>
            {
                self.call = None;
                // A cancelled request can still receive its one outstanding reply.
                if let Some(run) = run.filter(|r| r.waiting(&self.source.app, id))
                    && run
                        .accept(&self.source.app, &self.catalog, now, event)
                        .is_err()
                {
                    return Ok(Update::Refused);
                }
                Ok(Update::Result)
            }
            _ => Err(STALE),
        }
    }
    pub fn prepare(&mut self, chat: &session::Conversation, text: &str, id: u64) -> Result<()> {
        if self.busy() {
            return Err("Un accusé de réception est encore attendu.");
        }
        let draft = chat.draft(&self.source, text, id)?;
        let frame = serde_json::to_vec(&draft).map_err(|_| INVALID)?;
        self.send(frame)?;
        self.pending = Some(id);
        Ok(())
    }
    pub fn receipt(&mut self, event: Event) -> Result<bool> {
        if let Event::Receipt {
            v: 1,
            id,
            revision,
            accepted,
        } = event
            && self.pending == Some(id)
            && self.source.revision == revision
        {
            self.pending = None;
            Ok(accepted)
        } else {
            Err(INVALID)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    #[derive(Clone, Default)]
    struct Capture(Arc<Mutex<Vec<u8>>>);
    impl Write for Capture {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    #[test]
    fn concurrent_connections_route_only_confirmed_text_and_require_distinct_receipts() {
        let mut chat = session::Conversation::default();
        let mut links = vec![];
        let mut outputs = vec![];
        for name in ["Alpha", "Beta"] {
            let source = Source {
                app: name.into(),
                revision: 2,
                reference: "ABC".into(),
                title: "Extrait".into(),
                excerpt: "secret de la source".into(),
                draft: true,
            };
            let mut input = serde_json::to_vec(&Event::Link {
                v: 1,
                source: source.clone(),
            })
            .unwrap();
            input.push(b'\n');
            let out = Capture::default();
            let connection = Connection::new(None, std::io::Cursor::new(input), out.clone());
            assert!(matches!(
                connection.events.recv().unwrap(),
                Event::Link { v: 1, .. }
            ));
            chat.sources.push(source.clone());
            links.push(Link::accept(connection, source, Some(name)).unwrap());
            outputs.push(out);
        }
        for (i, link) in links.iter_mut().enumerate() {
            link.prepare(&chat, &format!("seulement {i}"), i as u64 + 1)
                .unwrap();
            assert!(link.prepare(&chat, "doublon", 3).is_err());
        }
        for (i, link) in links.iter_mut().enumerate() {
            assert!(
                link.receipt(Event::Receipt {
                    v: 1,
                    id: 12,
                    revision: 2,
                    accepted: true
                })
                .is_err()
            );
            assert_eq!(
                link.receipt(Event::Receipt {
                    v: 1,
                    id: i as u64 + 1,
                    revision: 2,
                    accepted: i == 0
                }),
                Ok(i == 0)
            );
            assert!(
                link.receipt(Event::Receipt {
                    v: 1,
                    id: i as u64 + 1,
                    revision: 2,
                    accepted: true
                })
                .is_err()
            );
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
            while !outputs[i].0.lock().unwrap().ends_with(b"\n") {
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now()
            }
            let msg: serde_json::Value =
                serde_json::from_slice(&outputs[i].0.lock().unwrap()).unwrap();
            assert_eq!(msg["text"], format!("seulement {i}"));
            assert!(!msg.to_string().contains("secret"));
        }
    }
}
