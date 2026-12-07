use std::{
    collections::VecDeque,
    io,
    process::Stdio,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

use tokio::{
    io::{AsyncBufReadExt as _, BufReader},
    process::Command,
    runtime::Handle,
    sync::mpsc::{unbounded_channel, UnboundedReceiver},
};

/// No install, no account: macOS ships `ssh`. `127.0.0.1`, not `localhost`:
/// the listener is IPv4 only.
pub const DEFAULT_TUNNEL: &str = "ssh -T -o StrictHostKeyChecking=accept-new \
-o ServerAliveInterval=30 -o ExitOnForwardFailure=yes -R 80:127.0.0.1:{port} nokey@localhost.run";

#[derive(Clone, Debug, PartialEq)]
pub enum TunnelEvent {
    Url(String),
    /// The command ended; its last output lines, or its exit status.
    Exited(String),
}

/// The running command. Dropping it kills the process right there, without
/// waiting on a task: quitting the app runs no task again.
pub struct Tunnel {
    pid: Option<u32>,
    reaped: Arc<AtomicBool>,
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        if let (Some(pid), false) = (self.pid, self.reaped.load(Ordering::Acquire)) {
            // SAFETY: a plain syscall. `reaped` flips right after the wait, so
            // the pid can't have been handed to another process yet.
            unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) };
        }
    }
}

// Commands run under `/bin/sh` with the caller's `path` for PATH: the app hands
// its user-shell snapshot's (`resolve::system_env_snapshot`), since a GUI
// launch's own PATH lacks Homebrew's `ngrok`/`cloudflared`.

/// Whether `program` is on `path`. Blocking: call it off the UI thread.
pub fn installed(program: &str, path: &str) -> bool {
    std::process::Command::new("/bin/sh")
        .args(["-c", &format!("command -v {program}")])
        .env("PATH", path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Run `command` (`{port}` replaced) with `path` for PATH. `exec` makes the
/// shell's pid the tunnel's: killing it leaves no orphan.
pub fn start(
    rt: &Handle,
    command: &str,
    port: u16,
    path: &str,
) -> io::Result<(Tunnel, UnboundedReceiver<TunnelEvent>)> {
    let line = format!("exec {}", command.replace("{port}", &port.to_string()));
    spawn(rt, &["-c", &line], path)
}

/// Run `argv` as given, no shell parsing of it: the shell only looks `argv[0]`
/// up on `path` and `exec`s it.
pub fn run(
    rt: &Handle,
    argv: &[String],
    path: &str,
) -> io::Result<(Tunnel, UnboundedReceiver<TunnelEvent>)> {
    let mut args = vec!["-c", r#"exec "$@""#, "sh"];
    args.extend(argv.iter().map(String::as_str));
    spawn(rt, &args, path)
}

fn spawn(
    rt: &Handle,
    sh_args: &[&str],
    path: &str,
) -> io::Result<(Tunnel, UnboundedReceiver<TunnelEvent>)> {
    let mut child = {
        let _guard = rt.enter();
        Command::new("/bin/sh")
            .args(sh_args)
            .env("PATH", path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?
    };
    let tunnel = Tunnel {
        pid: child.id(),
        reaped: Arc::default(),
    };
    let reaped = tunnel.reaped.clone();
    let mut out = BufReader::new(child.stdout.take().expect("piped")).split(b'\n');
    let mut err = BufReader::new(child.stderr.take().expect("piped")).split(b'\n');
    let (tx, rx) = unbounded_channel();
    rt.spawn(async move {
        let (mut out_open, mut err_open, mut found) = (true, true, false);
        let mut tail = VecDeque::new();
        let status = loop {
            let bytes = tokio::select! {
                l = out.next_segment(), if out_open => match l {
                    Ok(Some(b)) => b,
                    _ => { out_open = false; continue; }
                },
                l = err.next_segment(), if err_open => match l {
                    Ok(Some(b)) => b,
                    _ => { err_open = false; continue; }
                },
                s = child.wait(), if !out_open && !err_open => break s,
            };
            let line = String::from_utf8_lossy(&bytes).trim().to_string();
            if !found {
                if let Some(url) = public_url(&line) {
                    found = true;
                    let _ = tx.send(TunnelEvent::Url(url));
                    continue;
                }
            }
            push_tail(&mut tail, line);
        };
        reaped.store(true, Ordering::Release);
        let msg = if tail.is_empty() {
            status.map_or_else(|e| e.to_string(), |s| s.to_string())
        } else {
            Vec::from(tail).join("\n")
        };
        let _ = tx.send(TunnelEvent::Exited(msg));
    });
    Ok((tunnel, rx))
}

/// The lines an exit message keeps: the last few that say something. Skipped:
/// logfmt records (`t=… lvl=…`, ngrok's `--log stdout`, which repeats the
/// error escaped) and bare labels (`ERROR:` spacer lines).
fn push_tail(tail: &mut VecDeque<String>, line: String) {
    let bare_label = line.ends_with(':') && !line.contains(' ');
    if line.is_empty() || line.starts_with("t=") || bare_label {
        return;
    }
    tail.push_back(line);
    if tail.len() > 6 {
        tail.pop_front();
    }
}

/// The first `https://host` in `line` with nothing after the host. Banner and
/// terms links all carry a path (`https://admin.localhost.run/`,
/// `https://www.cloudflare.com/website-terms/`); the tunnel's own URL doesn't.
pub fn public_url(line: &str) -> Option<String> {
    line.match_indices("https://").find_map(|(i, _)| {
        let rest = &line[i..];
        let end = rest
            .find(|c: char| c.is_whitespace() || "|[]()<>\"',".contains(c))
            .unwrap_or(rest.len());
        let url = &rest[..end];
        let host = &url["https://".len()..];
        (host.contains('.') && !host.contains('/') && !host.ends_with('.')).then(|| url.into())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATH: &str = "/bin:/usr/bin";

    // Captured from `ssh -R 80:… nokey@localhost.run` (2026-12-04), in order.
    const LOCALHOST_RUN: &[&str] = &[
        "To set up and manage custom domains go to https://admin.localhost.run/",
        "More details on custom domains (and how to enable subdomains of your custom",
        "create a free tunnel without a key at [https://localhost.run/docs/faq#generating-an-ssh-key].",
        "https://localhost.run/docs/",
        "47a6e077a6ace1.app.lhr.life tunneled with tls termination, https://47a6e077a6ace1.app.lhr.life",
        "For a long-lived, stable domain, with priority bandwidth, get a custom domain plan at [https://admin.localhost.run/].",
    ];

    // cloudflared quick tunnel (documented format).
    const CLOUDFLARED: &[&str] = &[
        "2026-12-04T10:00:00Z INF Thank you for trying Cloudflare Tunnel. ... subject to the Cloudflare Online Services Terms of Use (https://www.cloudflare.com/website-terms/), and ... following: https://developers.cloudflare.com/cloudflare-one/connections/connect-apps",
        "2026-12-04T10:00:00Z INF Settings: map[ha-connections:1 protocol:quic url:http://127.0.0.1:8080]",
        "2026-12-04T10:00:01Z INF |  Your quick Tunnel has been created! Visit it at (it may take some time to be reachable):  |",
        "2026-12-04T10:00:01Z INF |  https://seasonal-deck-organisms-sf.trycloudflare.com                                      |",
    ];

    fn first(lines: &[&str]) -> Option<String> {
        lines.iter().find_map(|l| public_url(l))
    }

    #[test]
    fn public_url_localhost_run() {
        assert_eq!(
            first(LOCALHOST_RUN).as_deref(),
            Some("https://47a6e077a6ace1.app.lhr.life")
        );
    }

    #[test]
    fn public_url_cloudflared() {
        assert_eq!(
            first(CLOUDFLARED).as_deref(),
            Some("https://seasonal-deck-organisms-sf.trycloudflare.com")
        );
    }

    #[test]
    fn installed_looks_on_the_given_path() {
        assert!(installed("sh", PATH));
        assert!(!installed("sh", "/nonexistent"));
    }

    #[test]
    fn ngrok_failure_keeps_the_reason() {
        // Captured from ngrok 3.37 with a domain the free plan doesn't own.
        let out = [
            r#"t=2026-12-04T17:44:08-0300 lvl=crit msg="command failed" err="failed to start tunnel: Only paid plans…""#,
            "ERROR:  failed to start tunnel: Only paid plans may create endpoints with custom subdomains.",
            "ERROR:  This account is on the 'Free' plan.",
            "ERROR:",
            "ERROR:  ERR_NGROK_313",
            "ERROR:  https://ngrok.com/docs/errors/err_ngrok_313",
            "ERROR:",
            r#"t=2026-12-04T17:44:08-0300 lvl=warn msg="failed to check for update" obj=updater"#,
        ];
        let mut tail = VecDeque::new();
        for line in out {
            push_tail(&mut tail, line.to_string());
        }
        assert_eq!(
            Vec::from(tail),
            [
                "ERROR:  failed to start tunnel: Only paid plans may create endpoints with custom subdomains.",
                "ERROR:  This account is on the 'Free' plan.",
                "ERROR:  ERR_NGROK_313",
                "ERROR:  https://ngrok.com/docs/errors/err_ngrok_313",
            ]
        );
    }

    #[test]
    fn public_url_ngrok_logfmt() {
        let line = r#"t=2026-12-04T10:00:00-0300 lvl=info msg="started tunnel" obj=tunnels name=command_line addr=http://localhost:8080 url=https://ab12-177-69-0-84.ngrok-free.app"#;
        assert_eq!(
            public_url(line).as_deref(),
            Some("https://ab12-177-69-0-84.ngrok-free.app")
        );
    }

    async fn next(rx: &mut UnboundedReceiver<TunnelEvent>) -> TunnelEvent {
        tokio::time::timeout(std::time::Duration::from_secs(20), rx.recv())
            .await
            .expect("tunnel event in time")
            .expect("event")
    }

    #[tokio::test]
    async fn reports_url() {
        let cmd = "sh -c 'echo see https://docs.example.dev/x; echo up at https://abc.example.dev; exec sleep 30'";
        let (_tunnel, mut rx) = start(&Handle::current(), cmd, 1, PATH).unwrap();
        assert_eq!(
            next(&mut rx).await,
            TunnelEvent::Url("https://abc.example.dev".into())
        );
    }

    #[tokio::test]
    async fn reports_exit() {
        let cmd = "sh -c 'echo boom on {port} >&2; exit 3'";
        let (_tunnel, mut rx) = start(&Handle::current(), cmd, 4242, PATH).unwrap();
        assert_eq!(
            next(&mut rx).await,
            TunnelEvent::Exited("boom on 4242".into())
        );
    }

    #[tokio::test]
    async fn run_passes_args_untouched() {
        let argv = ["sh", "-c", "echo \"$1\" >&2; exit 1", "x", "a b; $HOME"].map(String::from);
        let (_t, mut rx) = run(&Handle::current(), &argv, PATH).unwrap();
        assert_eq!(
            next(&mut rx).await,
            TunnelEvent::Exited("a b; $HOME".into())
        );
    }

    #[tokio::test]
    async fn drop_kills_process() {
        let pid_file = std::env::temp_dir().join(format!("yuki-inbox-{}", std::process::id()));
        let cmd = format!(
            "sh -c 'echo $$ > {}; echo https://abc.example.dev; exec sleep 30'",
            pid_file.display()
        );
        let (tunnel, mut rx) = start(&Handle::current(), &cmd, 1, PATH).unwrap();
        next(&mut rx).await;
        let pid = std::fs::read_to_string(&pid_file).unwrap();
        let _ = std::fs::remove_file(&pid_file);
        drop(tunnel);
        // The kill is synchronous; the wait for the exit (which reaps) isn't.
        assert!(matches!(next(&mut rx).await, TunnelEvent::Exited(_)));
        let alive = std::process::Command::new("kill")
            .args(["-0", pid.trim()])
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success();
        assert!(!alive, "tunnel process {pid} survived");
    }
}
