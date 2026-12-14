//! Allowlisted OS environment variables — the lowest-precedence resolution
//! layer. Values come from a once-per-run login-shell snapshot (GUI apps on
//! macOS don't inherit `~/.zshrc` exports); the per-workspace allowlist lives
//! in machine-local `workspace-settings.yaml` so it never git-syncs.

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

/// Full OS env snapshot, captured once per app run. Refresh = restart the app.
pub fn snapshot() -> &'static HashMap<String, String> {
    static SNAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    SNAP.get_or_init(|| capture_shell_env().unwrap_or_else(|| std::env::vars().collect()))
}

/// Snapshot values for the workspace's allowlisted names (its own plus the
/// general ones). An empty allowlist short-circuits so the shell capture never
/// runs unless the user opted in.
pub(super) fn allowlisted_vars(workspace_id: &str, app_data_dir: &Path) -> HashMap<String, String> {
    let allow = effective_allowlist(workspace_id, app_data_dir);
    if allow.is_empty() {
        return HashMap::new();
    }
    let snap = snapshot();
    allow
        .into_iter()
        .filter_map(|k| snap.get(&k).map(|v| (k, v.clone())))
        .collect()
}

pub(super) const SETTINGS_FILE: &str = "workspace-settings.yaml";

/// Lenient read of one field of the workspace's entry in
/// `workspace-settings.yaml` (canonical schema:
/// `src-tauri/src/commands/workspace/settings.rs`).
pub fn setting<T: serde::de::DeserializeOwned>(
    workspace_id: &str,
    app_data_dir: &Path,
    key: &str,
) -> Option<T> {
    use serde_yaml::Value;
    let text = std::fs::read_to_string(app_data_dir.join(SETTINGS_FILE)).ok()?;
    let root: Value = serde_yaml::from_str(&text).ok()?;
    let entry = root
        .get("workspaces")?
        .as_sequence()?
        .iter()
        .find(|e| e.get("id").and_then(Value::as_str) == Some(workspace_id))?;
    serde_yaml::from_value(entry.get(key)?.clone()).ok()
}

pub fn allowlist(workspace_id: &str, app_data_dir: &Path) -> Vec<String> {
    setting(workspace_id, app_data_dir, "systemEnvAllowlist").unwrap_or_default()
}

/// The workspace's names, then the general ones it doesn't list: the two add up.
pub(super) fn effective_allowlist(workspace_id: &str, app_data_dir: &Path) -> Vec<String> {
    let mut allow = allowlist(workspace_id, app_data_dir);
    for name in super::global::settings(app_data_dir).system_env_allowlist {
        if !allow.contains(&name) {
            allow.push(name);
        }
    }
    allow
}

/// What a send uses: the workspace's own choice, else settings → general's.
pub fn effective_skip_cert_check(workspace_id: &str, app_data_dir: &Path) -> bool {
    skip_cert_check(workspace_id, app_data_dir)
        .unwrap_or_else(|| super::global::settings(app_data_dir).skip_certificate_check)
}

/// This workspace's own choice on accepting invalid (expired, self-signed)
/// TLS certificates; `None` = as settings → general says. Machine-local on
/// purpose: a pulled repo can't turn it on.
pub fn skip_cert_check(workspace_id: &str, app_data_dir: &Path) -> Option<bool> {
    setting(workspace_id, app_data_dir, "skipCertificateCheck")
}

pub fn set_allowlist(
    workspace_id: &str,
    app_data_dir: &Path,
    names: &[String],
) -> Result<(), yuki_core::YukiError> {
    let names = names.iter().map(|n| n.as_str().into()).collect();
    set_setting(
        workspace_id,
        app_data_dir,
        "systemEnvAllowlist",
        Some(serde_yaml::Value::Sequence(names)),
    )
}

pub fn set_skip_cert_check(
    workspace_id: &str,
    app_data_dir: &Path,
    skip: Option<bool>,
) -> Result<(), yuki_core::YukiError> {
    set_setting(
        workspace_id,
        app_data_dir,
        "skipCertificateCheck",
        skip.map(Into::into),
    )
}

/// PEM files a workspace's sends present when a server asks for a client
/// certificate (mTLS). Machine-local: paths and keys never go to git.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Default)]
pub struct ClientCert {
    /// Exact host it's for (`api.example.com`); empty = any host without one
    /// of its own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub host: String,
    pub cert: std::path::PathBuf,
    /// `None`: the key is in the certificate file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<std::path::PathBuf>,
}

impl ClientCert {
    /// Certificate (chain) then key, as the HTTP client takes them.
    pub fn pem(&self) -> Result<Vec<u8>, String> {
        let read = |p: &Path| {
            std::fs::read(p).map_err(|e| format!("client certificate: {}: {e}", p.display()))
        };
        let mut pem = read(&self.cert)?;
        if let Some(key) = self.key.as_deref().filter(|k| *k != self.cert) {
            pem.push(b'\n');
            pem.extend(read(key)?);
        }
        Ok(pem)
    }

    /// The one for `host`: its own first, else the first without a host.
    pub fn pick<'a>(certs: &'a [ClientCert], host: &str) -> Option<&'a ClientCert> {
        let own = certs
            .iter()
            .find(|c| c.host.trim().eq_ignore_ascii_case(host));
        own.or_else(|| certs.iter().find(|c| c.host.trim().is_empty()))
    }
}

pub fn client_certs(workspace_id: &str, app_data_dir: &Path) -> Vec<ClientCert> {
    setting(workspace_id, app_data_dir, "clientCertificates").unwrap_or_default()
}

/// Empty removes the key.
pub fn set_client_certs(
    workspace_id: &str,
    app_data_dir: &Path,
    certs: &[ClientCert],
) -> Result<(), yuki_core::YukiError> {
    let value = (!certs.is_empty())
        .then(|| serde_yaml::to_value(certs))
        .transpose()
        .map_err(|e| yuki_core::YukiError::Storage(e.to_string()))?;
    set_setting(workspace_id, app_data_dir, "clientCertificates", value)
}

/// A certificate ready to present: PEM (chain + key) and the certificate
/// file's name, for the timeline.
pub type ClientPem = (std::sync::Arc<Vec<u8>>, String);

/// What a send to `url` presents (see `ClientCert::pick`).
pub fn client_cert_for(
    workspace_id: &str,
    app_data_dir: &Path,
    url: &str,
) -> Result<Option<ClientPem>, String> {
    let certs = client_certs(workspace_id, app_data_dir);
    let host = yuki_http::url_host(url).unwrap_or_default();
    let Some(c) = ClientCert::pick(&certs, &host) else {
        return Ok(None);
    };
    let file = |p: &Path| {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    let name = match c.key.as_deref().filter(|k| *k != c.cert) {
        Some(key) => format!("{} + {}", file(&c.cert), file(key)),
        None => file(&c.cert),
    };
    Ok(Some((std::sync::Arc::new(c.pem()?), name)))
}

/// Sets (`None`: removes) one field of the workspace's entry.
pub fn set_setting(
    workspace_id: &str,
    app_data_dir: &Path,
    key: &str,
    value: Option<serde_yaml::Value>,
) -> Result<(), yuki_core::YukiError> {
    use serde_yaml::{Mapping, Value};
    edit_settings(app_data_dir, |map| {
        let list = map
            .entry("workspaces".into())
            .or_insert_with(|| Value::Sequence(vec![]));
        if !list.is_sequence() {
            *list = Value::Sequence(vec![]);
        }
        let list = list.as_sequence_mut().expect("just made a sequence");
        let pos = list
            .iter()
            .position(|e| e.get("id").and_then(Value::as_str) == Some(workspace_id));
        let entry = match pos {
            Some(ix) => &mut list[ix],
            None => {
                let mut m = Mapping::new();
                m.insert("id".into(), workspace_id.into());
                list.push(Value::Mapping(m));
                list.last_mut().expect("just pushed")
            }
        };
        if let Some(m) = entry.as_mapping_mut() {
            match value {
                Some(v) => m.insert(key.into(), v),
                None => m.remove(key),
            };
        }
    })
}

/// The file holds other machine-local settings (Voleeo's too), so it is
/// edited as a YAML tree: unknown keys stay.
pub(super) fn edit_settings(
    app_data_dir: &Path,
    edit: impl FnOnce(&mut serde_yaml::Mapping),
) -> Result<(), yuki_core::YukiError> {
    use serde_yaml::{Mapping, Value};
    let path = app_data_dir.join(SETTINGS_FILE);
    let mut root = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_yaml::from_str::<Value>(&t).ok())
        .filter(Value::is_mapping)
        .unwrap_or_else(|| Value::Mapping(Mapping::new()));
    edit(root.as_mapping_mut().expect("filtered to a mapping"));
    let text =
        serde_yaml::to_string(&root).map_err(|e| yuki_core::YukiError::Storage(e.to_string()))?;
    yuki_storage::write_atomic(path, text)
}

/// Spawn the user's login shell once and dump its env — the VS Code approach.
/// `-i` because zsh only sources `~/.zshrc` (where people export) when
/// interactive. Hard 5s timeout: a broken rc file must not stall a send.
#[cfg(unix)]
fn capture_shell_env() -> Option<HashMap<String, String>> {
    use std::io::Read;
    use std::process::{Command, Stdio};

    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
    let mut child = Command::new(&shell)
        .args(["-ilc", "env -0"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = out.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    match rx.recv_timeout(std::time::Duration::from_secs(5)) {
        Ok(buf) => {
            let _ = child.wait();
            let vars = parse_env_output(&buf);
            // Empty means the shell or `env -0` failed — treat as capture failure.
            (!vars.is_empty()).then_some(vars)
        }
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            None
        }
    }
}

/// Windows GUI apps inherit user env from the registry — process env suffices.
#[cfg(windows)]
fn capture_shell_env() -> Option<HashMap<String, String>> {
    None
}

/// NUL-separated `KEY=VALUE` entries. Non-identifier keys are dropped — rc
/// files that echo to stdout fuse junk into the first chunk; this filters it.
fn parse_env_output(buf: &[u8]) -> HashMap<String, String> {
    String::from_utf8_lossy(buf)
        .split('\0')
        .filter_map(|chunk| chunk.split_once('='))
        .filter(|(k, _)| super::vars::is_identifier(k))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nul_separated_pairs() {
        let out = parse_env_output(b"HOME=/Users/me\0PATH=/bin:/usr/bin\0EMPTY=\0");
        assert_eq!(out["HOME"], "/Users/me");
        assert_eq!(out["PATH"], "/bin:/usr/bin");
        assert_eq!(out["EMPTY"], "");
    }

    #[test]
    fn drops_rc_junk_and_invalid_keys() {
        let out = parse_env_output(b"welcome banner\nHOME=/Users/me\0REAL=1\0no-dash=x\0");
        assert!(!out.contains_key("HOME"), "junk-fused chunk dropped");
        assert_eq!(out["REAL"], "1");
        assert!(!out.contains_key("no-dash"));
    }

    #[test]
    fn reads_allowlist_for_matching_workspace() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("workspace-settings.yaml"),
            "workspaces:\n- id: ws1\n  activeEnvId: dev\n  systemEnvAllowlist:\n  - HOME\n  - API_KEY\n- id: ws2\n",
        )
        .unwrap();
        assert_eq!(allowlist("ws1", dir.path()), vec!["HOME", "API_KEY"]);
        assert!(allowlist("ws2", dir.path()).is_empty());
        assert!(allowlist("missing", dir.path()).is_empty());
    }

    #[test]
    fn set_allowlist_keeps_other_keys_and_workspaces() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("workspace-settings.yaml"),
            "theme: dark\nworkspaces:\n- id: ws1\n  activeEnvId: dev\n  systemEnvAllowlist:\n  - HOME\n- id: ws2\n",
        )
        .unwrap();
        set_allowlist("ws1", dir.path(), &["AWS_PROFILE".into()]).unwrap();
        set_allowlist("ws3", dir.path(), &["TOKEN".into()]).unwrap();
        assert_eq!(allowlist("ws1", dir.path()), vec!["AWS_PROFILE"]);
        assert_eq!(allowlist("ws3", dir.path()), vec!["TOKEN"]);
        let text = std::fs::read_to_string(dir.path().join("workspace-settings.yaml")).unwrap();
        assert!(text.contains("theme: dark") && text.contains("activeEnvId: dev"));
        assert!(text.contains("id: ws2"));
    }

    #[test]
    fn missing_settings_file_means_empty_allowlist() {
        let dir = tempfile::tempdir().unwrap();
        assert!(allowlist("ws1", dir.path()).is_empty());
    }

    #[test]
    fn client_cert_pem_joins_files_and_reads_a_combined_one_once() {
        let dir = tempfile::tempdir().unwrap();
        let (crt, key) = (dir.path().join("c.crt"), dir.path().join("c.key"));
        std::fs::write(&crt, "CERT").unwrap();
        std::fs::write(&key, "KEY").unwrap();
        let split = ClientCert {
            cert: crt.clone(),
            key: Some(key),
            ..Default::default()
        };
        assert_eq!(split.pem().unwrap(), b"CERT\nKEY");
        let same = ClientCert {
            cert: crt.clone(),
            key: Some(crt.clone()),
            ..Default::default()
        };
        assert_eq!(same.pem().unwrap(), b"CERT");
        let missing = ClientCert {
            cert: dir.path().join("gone.pem"),
            ..Default::default()
        };
        assert!(missing.pem().unwrap_err().contains("gone.pem"));

        set_client_certs("ws1", dir.path(), std::slice::from_ref(&split)).unwrap();
        assert_eq!(client_certs("ws1", dir.path()), [split]);
        set_client_certs("ws1", dir.path(), &[]).unwrap();
        assert!(client_certs("ws1", dir.path()).is_empty());
    }

    #[test]
    fn client_cert_pick_prefers_the_host_then_the_hostless_one() {
        let c = |host: &str, cert: &str| ClientCert {
            host: host.into(),
            cert: cert.into(),
            key: None,
        };
        let certs = [c("a.gov.br", "a"), c("", "any"), c(" B.gov.br ", "b")];
        let pick = |host| ClientCert::pick(&certs, host).map(|c| c.cert.to_str().unwrap());
        assert_eq!(pick("a.gov.br"), Some("a"));
        assert_eq!(pick("b.gov.br"), Some("b"));
        assert_eq!(pick("other.com"), Some("any"));
        assert_eq!(ClientCert::pick(&certs[..1], "other.com"), None);
    }
}
