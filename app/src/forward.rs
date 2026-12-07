//! Port forwards, pure: a workspace's list (machine-local `portForwards` in
//! `workspace-settings.yaml`), the argv each one runs, and what discovery
//! reads back (`kubectl get svc -o json`, `lsof -F`). Running them:
//! `forwards.rs`; the panel: `forward_panel.rs`.

use serde::{Deserialize, Serialize};

pub const SETTING: &str = "portForwards";

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Via {
    #[default]
    Kubectl,
    Ssh,
}

#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortForward {
    #[serde(default, rename = "kind")]
    pub via: Via,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub local_port: u16,
    #[serde(default)]
    pub remote_port: u16,
    /// kubectl: empty = the current context.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub context: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub namespace: String,
    /// kubectl: `svc/x`, `pod/x` or `deploy/x`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub target: String,
    /// ssh: the host to log into (a `Host` of `~/.ssh/config` works).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub host: String,
    /// ssh: where the remote port is, seen from `host`; empty = localhost.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub remote_host: String,
}

/// One editable field; which ones a forward shows depends on its `Via`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Field {
    Name,
    Context,
    Namespace,
    Target,
    Host,
    RemoteHost,
    LocalPort,
    RemotePort,
}

impl PortForward {
    pub fn fields(&self) -> &'static [Field] {
        use Field::*;
        match self.via {
            Via::Kubectl => &[Name, Context, Namespace, Target, LocalPort, RemotePort],
            Via::Ssh => &[Name, Host, RemoteHost, LocalPort, RemotePort],
        }
    }

    pub fn get(&self, f: Field) -> String {
        let port = |p: u16| if p == 0 { String::new() } else { p.to_string() };
        match f {
            Field::Name => self.name.clone(),
            Field::Context => self.context.clone(),
            Field::Namespace => self.namespace.clone(),
            Field::Target => self.target.clone(),
            Field::Host => self.host.clone(),
            Field::RemoteHost => self.remote_host.clone(),
            Field::LocalPort => port(self.local_port),
            Field::RemotePort => port(self.remote_port),
        }
    }

    /// A port that doesn't parse is 0: the forward can't start until fixed.
    pub fn set(&mut self, f: Field, value: &str) {
        let v = value.trim().to_string();
        let port = || v.parse().unwrap_or(0);
        match f {
            Field::Name => self.name = v,
            Field::Context => self.context = v,
            Field::Namespace => self.namespace = v,
            Field::Target => self.target = v,
            Field::Host => self.host = v,
            Field::RemoteHost => self.remote_host = v,
            Field::LocalPort => self.local_port = port(),
            Field::RemotePort => self.remote_port = port(),
        }
    }

    pub fn complete(&self) -> bool {
        let to = match self.via {
            Via::Kubectl => &self.target,
            Via::Ssh => &self.host,
        };
        self.local_port > 0 && self.remote_port > 0 && !to.is_empty()
    }

    /// Bound to 127.0.0.1 only: nothing on the network reaches the cluster
    /// through this machine.
    pub fn argv(&self) -> Vec<String> {
        let (l, r) = (self.local_port, self.remote_port);
        let s = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        match self.via {
            Via::Kubectl => {
                let mut a = s(&["kubectl"]);
                if !self.context.is_empty() {
                    a.extend(["--context".into(), self.context.clone()]);
                }
                if !self.namespace.is_empty() {
                    a.extend(["-n".into(), self.namespace.clone()]);
                }
                a.extend(s(&["port-forward", "--address", "127.0.0.1"]));
                a.extend([self.target.clone(), format!("{l}:{r}")]);
                a
            }
            Via::Ssh => {
                // BatchMode: no password prompt to hang on (stdin is closed).
                let mut a = s(&["ssh", "-N", "-o", "BatchMode=yes"]);
                a.extend(s(&[
                    "-o",
                    "ExitOnForwardFailure=yes",
                    "-o",
                    "ServerAliveInterval=30",
                ]));
                let rh = self.remote_host_or_default();
                a.extend([
                    "-L".into(),
                    format!("127.0.0.1:{l}:{rh}:{r}"),
                    self.host.clone(),
                ]);
                a
            }
        }
    }

    fn remote_host_or_default(&self) -> &str {
        match self.remote_host.as_str() {
            "" => "localhost",
            h => h,
        }
    }

    /// `svc/x:50051`, `host ▸ db:5432`: where the local port leads.
    pub fn remote(&self) -> String {
        match self.via {
            Via::Kubectl => format!("{}:{}", self.target, self.remote_port),
            Via::Ssh => format!(
                "{} ▸ {}:{}",
                self.host,
                self.remote_host_or_default(),
                self.remote_port
            ),
        }
    }

    pub fn prod(&self) -> bool {
        is_prod(&self.context)
    }
}

/// Why a forward ended, without kubectl's routine lines (`Forwarding from`,
/// and the `Handling connection for` the readiness probe itself causes).
pub fn reason(output: &str) -> String {
    output
        .lines()
        .map(str::trim)
        .filter(|l| {
            !l.is_empty()
                && !l.starts_with("Forwarding from")
                && !l.starts_with("Handling connection for")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// What a failed kubectl call says, for a person: klog records
/// (`E1207 18:08:37.4 45216 memcache.go:265] …`) repeat the plain summary line,
/// so they go when one is there. The last 3 lines.
pub fn kubectl_error(stderr: &str) -> String {
    let klog = |l: &str| {
        let b = l.as_bytes();
        b.len() > 5 && b"IWEF".contains(&b[0]) && b[1..5].iter().all(u8::is_ascii_digit)
    };
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let plain: Vec<&str> = lines.iter().copied().filter(|l| !klog(l)).collect();
    let lines = if plain.is_empty() { lines } else { plain };
    lines[lines.len().saturating_sub(3)..].join("\n")
}

pub fn is_prod(context: &str) -> bool {
    context.to_ascii_lowercase().contains("prod")
}

/// One port of a cluster service, as the picker lists it.
#[derive(Clone, PartialEq, Debug)]
pub struct Svc {
    pub namespace: String,
    pub name: String,
    pub port: u16,
    /// The port's name in the service (`grpc`, `http`); may be empty.
    pub port_name: String,
}

impl Svc {
    pub fn forward(&self, context: &str, local_port: u16, several: bool) -> PortForward {
        let name = if several && !self.port_name.is_empty() {
            format!("{}-{}", self.name, self.port_name)
        } else {
            self.name.clone()
        };
        PortForward {
            via: Via::Kubectl,
            name,
            local_port,
            remote_port: self.port,
            context: context.into(),
            namespace: self.namespace.clone(),
            target: format!("svc/{}", self.name),
            ..Default::default()
        }
    }

    pub fn is_in(&self, context: &str, list: &[PortForward]) -> bool {
        let target = format!("svc/{}", self.name);
        list.iter().any(|f| {
            f.via == Via::Kubectl
                && f.context == context
                && f.namespace == self.namespace
                && f.target == target
                && f.remote_port == self.port
        })
    }
}

/// TCP ports of every service in `kubectl get svc -A -o json`, by namespace
/// then name.
pub fn services(json: &str) -> Result<Vec<Svc>, String> {
    let root: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let mut out = vec![];
    for item in root["items"].as_array().into_iter().flatten() {
        let meta = &item["metadata"];
        let str_of = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
        for p in item["spec"]["ports"].as_array().into_iter().flatten() {
            let tcp = p["protocol"].as_str().is_none_or(|p| p == "TCP");
            let Some(port) = p["port"].as_u64().and_then(|n| u16::try_from(n).ok()) else {
                continue;
            };
            if tcp {
                out.push(Svc {
                    namespace: str_of(&meta["namespace"]),
                    name: str_of(&meta["name"]),
                    port,
                    port_name: str_of(&p["name"]),
                });
            }
        }
    }
    out.sort_by(|a, b| (&a.namespace, &a.name, a.port).cmp(&(&b.namespace, &b.name, b.port)));
    Ok(out)
}

/// The services' ports per name: two or more means the forward's name carries
/// the port's (`x-grpc`, `x-http`).
pub fn ports_of(all: &[Svc], svc: &Svc) -> usize {
    all.iter()
        .filter(|s| s.namespace == svc.namespace && s.name == svc.name)
        .count()
}

/// The remote port itself when free, else the next free one above it.
pub fn suggest_port(remote: u16, taken: impl Fn(u16) -> bool) -> u16 {
    (remote.max(1024)..=u16::MAX)
        .find(|p| !taken(*p))
        .unwrap_or(0)
}

/// `kubectl (pid 123)` from `lsof -nP -iTCP:<port> -sTCP:LISTEN -Fpc`.
pub fn owner(lsof: &str) -> Option<String> {
    let mut pid = None;
    for line in lsof.lines() {
        if let Some(p) = line.strip_prefix('p') {
            pid = Some(p);
        } else if let (Some(c), Some(p)) = (line.strip_prefix('c'), pid) {
            return Some(format!("{c} (pid {p})"));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{owner, reason, services, suggest_port, PortForward, Via};

    #[test]
    fn kubectl_error_keeps_the_plain_summary() {
        let err = "E1207 18:08:37.416625   45216 memcache.go:265] \"Unhandled Error\" err=\"refused\"\n\
                   E1207 18:08:37.417758   45216 memcache.go:265] \"Unhandled Error\" err=\"refused\"\n\
                   The connection to the server 127.0.0.1:6443 was refused - did you specify the right host or port?\n";
        assert_eq!(
            super::kubectl_error(err),
            "The connection to the server 127.0.0.1:6443 was refused - did you specify the right host or port?"
        );
        // Only klog lines: they're all there is to say.
        assert!(super::kubectl_error("E1207 1 x.go:1] boom").contains("boom"));
    }

    #[test]
    fn reason_drops_kubectl_routine_lines() {
        let out = "Forwarding from 127.0.0.1:50051 -> 50051\nHandling connection for 50051\nE1207 lost connection to pod";
        assert_eq!(reason(out), "E1207 lost connection to pod");
        assert_eq!(reason("Handling connection for 1\n"), "");
    }

    #[test]
    fn kubectl_argv_skips_empty_context_and_namespace() {
        let mut f = PortForward {
            target: "svc/api".into(),
            local_port: 31001,
            remote_port: 50051,
            ..Default::default()
        };
        assert_eq!(
            f.argv().join(" "),
            "kubectl port-forward --address 127.0.0.1 svc/api 31001:50051"
        );
        f.context = "homol".into();
        f.namespace = "ms".into();
        assert_eq!(
            f.argv().join(" "),
            "kubectl --context homol -n ms port-forward --address 127.0.0.1 svc/api 31001:50051"
        );
    }

    #[test]
    fn ssh_argv_binds_loopback_and_defaults_remote_host() {
        let f = PortForward {
            via: Via::Ssh,
            host: "bastion".into(),
            local_port: 5433,
            remote_port: 5432,
            ..Default::default()
        };
        let argv = f.argv();
        assert_eq!(
            argv[argv.len() - 2..],
            ["127.0.0.1:5433:localhost:5432", "bastion"]
        );
        assert!(argv.contains(&"BatchMode=yes".to_string()));
    }

    #[test]
    fn incomplete_until_ports_and_target() {
        let mut f = PortForward::default();
        f.set(super::Field::Target, "svc/x");
        f.set(super::Field::LocalPort, "31001");
        f.set(super::Field::RemotePort, "abc");
        assert!(!f.complete());
        f.set(super::Field::RemotePort, " 3000 ");
        assert!(f.complete());
    }

    #[test]
    fn services_keep_tcp_ports_sorted() {
        let json = r#"{"items":[
          {"metadata":{"namespace":"b","name":"web"},"spec":{"ports":[{"name":"http","port":3000,"protocol":"TCP"}]}},
          {"metadata":{"namespace":"a","name":"dns"},"spec":{"ports":[{"port":53,"protocol":"UDP"},{"name":"tcp","port":53}]}},
          {"metadata":{"namespace":"a","name":"headless"},"spec":{}}
        ]}"#;
        let s = services(json).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(
            (s[0].name.as_str(), s[0].port, s[0].port_name.as_str()),
            ("dns", 53, "tcp")
        );
        assert_eq!(s[1].name, "web");
        assert!(services("not json").is_err());
    }

    #[test]
    fn suggests_next_free_port() {
        assert_eq!(suggest_port(50051, |_| false), 50051);
        assert_eq!(suggest_port(3000, |p| p < 3002), 3002);
        // Privileged ports move above 1024.
        assert_eq!(suggest_port(80, |_| false), 1024);
    }

    #[test]
    fn owner_reads_lsof_fields() {
        assert_eq!(
            owner("p4242\nckubectl\n").as_deref(),
            Some("kubectl (pid 4242)")
        );
        assert_eq!(owner(""), None);
    }
}
