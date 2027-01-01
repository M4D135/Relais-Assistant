use relais_assistant::{
    answer,
    commands::{Request, console, help},
    controller::Assistant,
    journal::Origin,
    link::products,
    session::{self, INVALID, Question, STALE},
};
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, IsTerminal, Read, Write},
    process::ExitCode,
    sync::mpsc,
    time::Duration,
};

fn emit(reply: Value) -> io::Result<()> {
    let mut output = io::stdout().lock();
    let line = reply.to_string();
    if line.len() >= 16384 {
        return Err(io::Error::other("Réponse trop longue."));
    }
    writeln!(output, "{line}")?;
    output.flush()
}
fn reply(result: session::Result<Value>, once: bool) -> io::Result<u8> {
    let (code, body) = match result {
        Ok(value) if once && value["state"] == "review" => {
            (4, json!({"v":1,"ok":false,"code":4,"value":value}))
        }
        Ok(value) => (0, json!({"v":1,"ok":true,"code":0,"value":value})),
        Err(error) => {
            let code = match error {
                INVALID => 2,
                STALE => 3,
                _ => 5,
            };
            (code, json!({"v":1,"ok":false,"code":code,"error":error}))
        }
    };
    if body.to_string().len() >= 16384 {
        emit(json!({"v":1,"ok":false,"code":5,"error":"Réponse trop longue."}))?;
        return Ok(5);
    }
    if code != 0 {
        eprintln!("Relais · échec {code}");
    }
    emit(body)?;
    Ok(code)
}

fn session_loop(mut core: Assistant) -> io::Result<u8> {
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        loop {
            if io::stdin().is_terminal() {
                eprint!("relais> ");
            }
            let mut line = Vec::new();
            if matches!(
                input.by_ref().take(16385).read_until(b'\n', &mut line),
                Ok(0)
            ) {
                break;
            }
            if line.len() > 16384 || !line.ends_with(b"\n") {
                let _ = tx.send(None);
                break;
            }
            if tx.send(Some(console(&line))).is_err() {
                break;
            }
        }
    });
    loop {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(Some(Ok(request))) => {
                let quit = matches!(request, Request::Quit {});
                reply(core.request(request), false)?;
                if quit {
                    return Ok(0);
                }
            }
            Ok(Some(Err(e))) => {
                core.denied();
                reply(Err(e), false)?;
            }
            Ok(None) => return reply(Err(INVALID), false),
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(0),
            Err(mpsc::RecvTimeoutError::Timeout) => core.poll(),
        }
    }
}
fn run() -> io::Result<u8> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--relais-ia-v1"] {
        return reply(
            session::read(&mut io::stdin().lock()).and_then(relais_assistant::inference::serve),
            false,
        );
    }
    if args == ["bind-wapt"] {
        let result = session::read(&mut io::stdin().lock())
            .and_then(relais_assistant::link::bind_wapt)
            .map(|()| json!({"configured":true,"connected":false}));
        return reply(result, true);
    }
    if args == ["--ask"] {
        let result = session::read::<Question>(&mut io::stdin().lock())
            .and_then(|q| q.prompt(&[]))
            .and_then(|body| answer(body, &false.into()));
        return match result {
            Ok(text) => {
                emit(json!({"v":1,"answer":text}))?;
                Ok(0)
            }
            Err(reason) => {
                emit(json!({"v":1,"error":reason}))?;
                Ok(2)
            }
        };
    }
    #[cfg(feature = "desktop")]
    if args.is_empty() || args == ["--link"] {
        return Ok(u8::from(
            relais_assistant::window::run(!args.is_empty()).is_err(),
        ));
    }
    if args == ["--help"] || args == ["help"] || args == ["-h"] {
        return reply(Ok(help()), true);
    }
    let mut core = match products() {
        Ok(apps) => Assistant::new(apps),
        Err(e) => return reply(Err(e), true),
    };
    core.origin = Origin::Cli;
    let parts = args.iter().map(String::as_str).collect::<Vec<_>>();
    let request = match parts.as_slice() {
        ["session" | "--session"] => return session_loop(core),
        ["run"] => session::read(&mut io::stdin().lock()),
        ["plan"] => session::read::<session::plan::Plan>(&mut io::stdin().lock())
            .map(|p| Request::Plan { steps: p.steps }),
        ["products"] => Ok(Request::Products {}),
        ["catalog", app] => Ok(Request::Catalog {
            app: app.to_string(),
            offset: 0,
        }),
        ["call", app, name] | ["call", app, name, "--stdin"] => {
            let args = if parts.len() == 4 {
                session::read(&mut io::stdin().lock())
            } else {
                Ok(session::Args::new())
            };
            args.map(|args| Request::Call {
                app: app.to_string(),
                name: name.to_string(),
                args,
            })
        }
        _ => {
            eprintln!("Utilisez relais-assistant help.");
            emit(json!({"v":1,"ok":false,"code":64,"error":"Utilisez relais-assistant help."}))?;
            return Ok(64);
        }
    };
    reply(request.and_then(|r| core.once(r)), true)
}
fn main() -> ExitCode {
    ExitCode::from(run().unwrap_or(5))
}
