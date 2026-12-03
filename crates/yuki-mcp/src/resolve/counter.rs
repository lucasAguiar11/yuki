//! Counters: variables a request bumps by one before it resolves
//! (`RequestSettings::increment`), so the first request of a scenario starts a
//! new run that the requests after it read.

use yuki_core::{Environment, EnvironmentKind, EnvironmentVariable, YukiError};
use yuki_storage::{EnvironmentStore, RequestStore};

/// `"009"` → `"010"`, keeping the zero padding (`"99"` → `"100"`); `None`
/// unless the value is all ASCII digits.
pub fn next(value: &str) -> Option<String> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut digits = value.as_bytes().to_vec();
    for d in digits.iter_mut().rev() {
        if *d == b'9' {
            *d = b'0';
        } else {
            *d += 1;
            return String::from_utf8(digits).ok();
        }
    }
    String::from_utf8(digits).ok().map(|d| format!("1{d}"))
}

/// Bump each of `names` where a send of a request in `folder_id` reads it:
/// the nearest folder defining it, else the environment `env_id`, else the
/// global one — and save that scope. `envs` is updated in place for the
/// resolution that follows. A value that isn't a plain number (a secret's
/// ciphertext included) is left alone.
pub fn bump(
    names: &[String],
    folder_id: Option<&str>,
    env_id: Option<&str>,
    envs: &mut [Environment],
    requests: &RequestStore,
    environments: &EnvironmentStore,
    ws_id: &str,
) -> Result<(), YukiError> {
    if names.is_empty() {
        return Ok(());
    }
    let folders = requests.list_folders(ws_id)?;
    let mut chain = super::vars::ancestor_chain_root_first(folder_id, &folders);
    chain.reverse();
    let defines =
        |vars: &[EnvironmentVariable], name: &str| vars.iter().any(|v| v.enabled && v.key == name);
    for name in names {
        if let Some(f) = chain.iter_mut().find(|f| defines(&f.variables, name)) {
            if step(&mut f.variables, name) {
                requests.update_folder_variables(ws_id, &f.id, f.variables.clone())?;
            }
            continue;
        }
        let env = env_id
            .and_then(|id| envs.iter().position(|e| e.id == id))
            .filter(|&i| defines(&envs[i].variables, name))
            .or_else(|| {
                envs.iter()
                    .position(|e| e.kind == EnvironmentKind::Global)
                    .filter(|&i| defines(&envs[i].variables, name))
            });
        if let Some(i) = env {
            if step(&mut envs[i].variables, name) {
                environments.save(&envs[i])?;
            }
        }
    }
    Ok(())
}

/// +1 on the row a send reads (the last enabled one named `name`).
fn step(vars: &mut [EnvironmentVariable], name: &str) -> bool {
    let Some(v) = vars.iter_mut().rev().find(|v| v.enabled && v.key == name) else {
        return false;
    };
    next(&v.value).map(|n| v.value = n).is_some()
}

#[cfg(test)]
mod tests {
    use super::next;

    #[test]
    fn keeps_the_padding_and_grows_past_nines() {
        assert_eq!(next("001").as_deref(), Some("002"));
        assert_eq!(next("009").as_deref(), Some("010"));
        assert_eq!(next("099").as_deref(), Some("100"));
        assert_eq!(next("999").as_deref(), Some("1000"));
        assert_eq!(next("0").as_deref(), Some("1"));
        assert_eq!(
            next("18446744073709551615").as_deref(),
            Some("18446744073709551616")
        );
        assert_eq!(next(""), None);
        assert_eq!(next("PARC3"), None);
        assert_eq!(next("-1"), None);
        assert_eq!(next("enc:v1:abc"), None);
    }
}
