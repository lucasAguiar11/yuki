//! Port forwards while the app runs: one entity in a global, so switching
//! workspace or closing a window keeps them up. Each is a supervised process
//! (`yuki_inbox::run_process`): up once the local port answers, and after it
//! has been up, restarted with backoff when it ends (a pod restart ends
//! kubectl's). Also each workspace's list (machine-local, `forward.rs`) and
//! the kube contexts/services the picker offers. ⌘Q stops them all (a dropped
//! `Tunnel` kills its process); closing the last window doesn't (the app keeps
//! running in the menu bar, `menubar.rs`).

use std::{
    collections::HashMap,
    net::{SocketAddr, TcpStream},
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::*;
use yuki_inbox::{Tunnel, TunnelEvent};
use yuki_mcp::resolve;

use crate::{
    backend::Backend,
    forward::{self, PortForward, Svc},
    inbox_tunnel::shell_path,
};

/// How long a start may take before it counts as failed (an EKS token fetch
/// alone takes a few seconds).
const START_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, PartialEq)]
pub enum State {
    Starting,
    Up,
    /// Was up, went down, starting again; what the process said last.
    Retrying(String),
    /// Never came up: wrong target, expired login, no VPN…
    Failed(String),
    /// Something else already listens on the local port.
    Busy(String),
}

pub struct Run {
    pub ws: String,
    pub def: PortForward,
    pub state: State,
    tunnel: Option<Tunnel>,
    _task: Task<()>,
}

/// `None` while loading.
pub type Loaded<T> = Option<Result<T, String>>;

pub struct Forwards {
    backend: Arc<Backend>,
    lists: HashMap<String, Option<Vec<PortForward>>>,
    saves: HashMap<String, Task<()>>,
    /// By local port: one process per port.
    pub runs: HashMap<u16, Run>,
    /// By kube context.
    pub services: HashMap<String, Loaded<Vec<Svc>>>,
}

pub struct ForwardsGlobal(pub Entity<Forwards>);

impl Global for ForwardsGlobal {}

pub fn init(backend: Arc<Backend>, cx: &mut App) {
    let e = cx.new(|_| Forwards {
        backend,
        lists: HashMap::new(),
        saves: HashMap::new(),
        runs: HashMap::new(),
        services: HashMap::new(),
    });
    cx.set_global(ForwardsGlobal(e));
}

pub fn entity(cx: &App) -> Entity<Forwards> {
    cx.global::<ForwardsGlobal>().0.clone()
}

/// Quit: kill every process now; nothing gets dropped once the app quits.
pub fn stop_all(cx: &mut App) {
    entity(cx).update(cx, |f, _| f.runs.clear());
}

impl Forwards {
    /// Every loaded workspace list, by workspace id.
    pub fn lists(&self) -> impl Iterator<Item = (&String, &[PortForward])> {
        self.lists
            .iter()
            .filter_map(|(ws, l)| Some((ws, l.as_deref()?)))
    }

    /// `None` until loaded (`load`).
    pub fn list(&self, ws: &str) -> Option<&[PortForward]> {
        self.lists.get(ws)?.as_deref()
    }

    pub fn load(&mut self, ws: &str, cx: &mut Context<Self>) {
        if self.lists.contains_key(ws) {
            return;
        }
        self.lists.insert(ws.into(), None);
        let (id, dir) = (ws.to_string(), self.backend.api.app_data_dir.clone());
        let read = cx.background_spawn(async move {
            resolve::workspace_setting::<Vec<PortForward>>(&id, &dir, forward::SETTING)
                .unwrap_or_default()
        });
        let ws = ws.to_string();
        cx.spawn(async move |this, cx| {
            let list = read.await;
            _ = this.update(cx, |f, cx| {
                f.lists.insert(ws, Some(list));
                cx.notify();
            });
        })
        .detach();
    }

    /// Replace the list: runs whose forward changed or went stop, the file is
    /// written once edits settle.
    pub fn set_list(&mut self, ws: &str, list: Vec<PortForward>, cx: &mut Context<Self>) {
        self.runs.retain(|_, r| r.ws != ws || list.contains(&r.def));
        let value = (!list.is_empty())
            .then(|| serde_yaml::to_value(&list).ok())
            .flatten();
        self.lists.insert(ws.into(), Some(list));
        let (id, dir) = (ws.to_string(), self.backend.api.app_data_dir.clone());
        let save = cx.spawn(async move |_, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            let write = cx.background_executor().spawn(async move {
                resolve::set_workspace_setting(&id, &dir, forward::SETTING, value)
            });
            if let Err(e) = write.await {
                eprintln!("[forwards] {e}");
            }
        });
        self.saves.insert(ws.into(), save);
        cx.notify();
    }

    /// The run showing `def` of `ws`, if it's the one on its port.
    pub fn run_of(&self, ws: &str, def: &PortForward) -> Option<&Run> {
        self.runs
            .get(&def.local_port)
            .filter(|r| r.ws == ws && r.def == *def)
    }

    pub fn start(&mut self, ws: &str, def: &PortForward, cx: &mut Context<Self>) {
        if !def.complete() || self.runs.contains_key(&def.local_port) {
            return;
        }
        let (port, argv) = (def.local_port, def.argv());
        let rt = self.backend.rt.handle().clone();
        let task = cx.spawn(async move |this, cx| supervise(this, port, argv, rt, cx).await);
        self.runs.insert(
            port,
            Run {
                ws: ws.into(),
                def: def.clone(),
                state: State::Starting,
                tunnel: None,
                _task: task,
            },
        );
        cx.notify();
    }

    pub fn stop(&mut self, port: u16, cx: &mut Context<Self>) {
        if self.runs.remove(&port).is_some() {
            cx.notify();
        }
    }

    pub fn start_all(&mut self, ws: &str, cx: &mut Context<Self>) {
        let list = self.list(ws).map(<[_]>::to_vec).unwrap_or_default();
        for def in &list {
            self.start(ws, def, cx);
        }
    }

    pub fn stop_ws(&mut self, ws: &str, cx: &mut Context<Self>) {
        self.runs.retain(|_, r| r.ws != ws);
        cx.notify();
    }

    /// `kubectl get svc -A` of `context`, cached until `force`.
    pub fn load_services(&mut self, context: &str, force: bool, cx: &mut Context<Self>) {
        if !force && self.services.contains_key(context) {
            return;
        }
        self.services.insert(context.into(), None);
        let ctx = context.to_string();
        let get = cx.background_spawn({
            let ctx = ctx.clone();
            async move {
                let path = shell_path();
                let mut args = vec!["get", "svc", "-A", "-o", "json", "--request-timeout=15s"];
                if !ctx.is_empty() {
                    args.extend(["--context", &ctx]);
                }
                kubectl(&args, &path).and_then(|json| forward::services(&json))
            }
        });
        cx.spawn(async move |this, cx| {
            let svcs = get.await;
            _ = this.update(cx, |f, cx| {
                f.services.insert(ctx, Some(svcs));
                cx.notify();
            });
        })
        .detach();
    }
}

/// Every kube context, with the current one first-marked: `(name, current)`.
pub fn contexts(cx: &App) -> Task<Result<Vec<(String, bool)>, String>> {
    cx.background_spawn(async {
        let path = shell_path();
        let names = kubectl(&["config", "get-contexts", "-o", "name"], &path)?;
        let current = kubectl(&["config", "current-context"], &path).unwrap_or_default();
        Ok(names
            .lines()
            .filter(|l| !l.is_empty())
            .map(|n| (n.to_string(), n == current.trim()))
            .collect())
    })
}

/// Whether anything answers on 127.0.0.1:`port`. Blocking, but loopback
/// answers (or refuses) at once.
pub fn listening(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_ok()
}

/// stdout, or the last lines of stderr. Blocking.
fn kubectl(args: &[&str], path: &str) -> Result<String, String> {
    let out = std::process::Command::new("/bin/sh")
        .args(["-c", r#"exec "$@""#, "sh", "kubectl"])
        .args(args)
        .env("PATH", path)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    Err(forward::kubectl_error(&String::from_utf8_lossy(
        &out.stderr,
    )))
}

fn port_owner(port: u16) -> String {
    let out = std::process::Command::new("/usr/sbin/lsof")
        .args(["-nP", &format!("-iTCP:{port}"), "-sTCP:LISTEN", "-Fpc"])
        .output();
    out.ok()
        .and_then(|o| forward::owner(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_else(|| t!("another process").into_owned())
}

fn set(this: &WeakEntity<Forwards>, port: u16, state: State, cx: &mut AsyncApp) -> bool {
    this.update(cx, |f, cx| {
        let Some(r) = f.runs.get_mut(&port) else {
            return false;
        };
        r.state = state;
        cx.notify();
        true
    })
    .unwrap_or(false)
}

async fn probe(port: u16, cx: &mut AsyncApp) -> bool {
    cx.background_executor()
        .spawn(async move { listening(port) })
        .await
}

/// Start, wait for the port, watch for the end, start again (backoff 1 s →
/// 30 s) — only once it has been up: a forward that never came up has a
/// mistake to fix, not a pod to wait for.
async fn supervise(
    this: WeakEntity<Forwards>,
    port: u16,
    argv: Vec<String>,
    rt: tokio::runtime::Handle,
    cx: &mut AsyncApp,
) {
    let path = cx.background_executor().spawn(async { shell_path() }).await;
    let (mut ever_up, mut attempt) = (false, 0usize);
    loop {
        if probe(port, cx).await {
            let owner = cx
                .background_executor()
                .spawn(async move { port_owner(port) })
                .await;
            set(&this, port, State::Busy(owner), cx);
            return;
        }
        let mut rx = match yuki_inbox::run_process(&rt, &argv, &path) {
            Ok((tunnel, rx)) => {
                let kept = this.update(cx, |f, _| {
                    f.runs
                        .get_mut(&port)
                        .map(|r| r.tunnel = Some(tunnel))
                        .is_some()
                });
                if !matches!(kept, Ok(true)) {
                    return;
                }
                rx
            }
            Err(e) => {
                set(&this, port, State::Failed(e.to_string()), cx);
                return;
            }
        };
        let started = Instant::now();
        let mut ended = None;
        loop {
            match rx.try_recv() {
                Ok(TunnelEvent::Exited(msg)) => {
                    ended = Some(msg);
                    break;
                }
                Ok(TunnelEvent::Url(_)) => continue,
                Err(_) => {}
            }
            if probe(port, cx).await {
                break;
            }
            if started.elapsed() > START_TIMEOUT {
                ended = Some(t!("nothing answered on the local port").into_owned());
                break;
            }
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
        }
        let msg = match ended {
            Some(msg) => msg,
            None => {
                ever_up = true;
                let up_at = Instant::now();
                if !set(&this, port, State::Up, cx) {
                    return;
                }
                let msg = loop {
                    match rx.recv().await {
                        Some(TunnelEvent::Exited(m)) => break m,
                        Some(TunnelEvent::Url(_)) => {}
                        None => break String::new(),
                    }
                };
                // A long run earns a quick first retry again.
                if up_at.elapsed() > Duration::from_secs(60) {
                    attempt = 0;
                }
                msg
            }
        };
        let msg = match forward::reason(&msg) {
            m if m.is_empty() => t!("the process ended").into_owned(),
            m => m,
        };
        // Ends the process if it still runs (a start timeout).
        _ = this.update(cx, |f, _| f.runs.get_mut(&port).map(|r| r.tunnel = None));
        if !ever_up {
            set(&this, port, State::Failed(msg), cx);
            return;
        }
        if !set(&this, port, State::Retrying(msg), cx) {
            return;
        }
        let secs = [1, 2, 4, 8, 16, 30][attempt.min(5)];
        attempt += 1;
        cx.background_executor()
            .timer(Duration::from_secs(secs))
            .await;
    }
}
