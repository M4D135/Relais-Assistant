#![cfg_attr(all(windows, feature = "desktop"), windows_subsystem = "windows")]
use relais_assistant::{
    answer,
    session::{self, Question},
};
use std::io::{self, Write};

#[cfg(feature = "desktop")]
mod window;
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--ask"] {
        let result = session::read::<Question>(&mut io::stdin().lock())
            .and_then(|q| q.prompt(&[]))
            .and_then(|body| answer(body, &false.into()));
        let reply = match result {
            Ok(text) => serde_json::json!({"v":1,"answer":text}),
            Err(reason) => serde_json::json!({"v":1,"error":reason}),
        };
        let _ = writeln!(io::stdout().lock(), "{reply}");
        if reply.get("error").is_some() {
            std::process::exit(2)
        }
        return;
    }
    #[cfg(feature = "desktop")]
    if args.is_empty() || args == ["--link"] {
        if window::run(!args.is_empty()).is_err() {
            std::process::exit(1)
        }
        return;
    }
    std::process::exit(64)
}
