//! A Conventional Commits subject for the uncommitted changes, offered by the
//! git panel while the message box is empty:
//! `feat(payments): add refund; update login`. Type: `docs` for notes only,
//! `feat` when something is new, else `chore`. Scope: the folder every change
//! shares (`env` for environments), none when they're spread out.

use yuki_core::{GitChange, GitFileChange, GitNodeKind};

use crate::{backend::WorkspaceData, workspace::Yuki};

/// Names listed per verb before `+N more`.
const NAMES: usize = 3;
const VERBS: [&str; 3] = ["add", "update", "remove"];

struct Item {
    verb: &'static str,
    name: String,
    scope: Option<String>,
    notes: bool,
}

impl Yuki {
    pub fn commit_suggestion(&self) -> String {
        self.git.view.as_ref().map_or_else(String::new, |v| {
            subject(&items(&v.changes, self.data.as_ref()))
        })
    }
}

fn items(changes: &[GitFileChange], data: Option<&WorkspaceData>) -> Vec<Item> {
    let folder = |id: Option<&str>| {
        let f = data?.folders.iter().find(|f| Some(f.id.as_str()) == id)?;
        Some(f.name.clone())
    };
    changes
        .iter()
        .filter_map(|c| {
            let verb = match c.change {
                GitChange::Added | GitChange::Untracked => "add",
                GitChange::Modified | GitChange::Renamed => "update",
                GitChange::Deleted => "remove",
                GitChange::Conflicted => return None,
            };
            let notes = c.path.ends_with(".md");
            // Notes ride along with their request/folder when that changed too.
            if notes
                && changes
                    .iter()
                    .any(|o| o.node_id == c.node_id && !o.path.ends_with(".md"))
            {
                return None;
            }
            let id = c.node_id.as_deref();
            let (name, scope) = match c.node_kind {
                GitNodeKind::Request => {
                    let r =
                        data.and_then(|d| d.requests.iter().find(|r| Some(r.id.as_str()) == id));
                    let parent = r.map_or(c.parent_id.as_deref(), |r| r.folder_id.as_deref());
                    (r.map(|r| r.name.clone()), folder(parent))
                }
                GitNodeKind::Folder => {
                    let name = folder(id).or_else(|| c.name.clone());
                    (name.clone(), name)
                }
                GitNodeKind::Env => {
                    let e = data
                        .and_then(|d| d.environments.iter().find(|e| Some(e.id.as_str()) == id));
                    (e.map(|e| e.name.clone()), Some("env".into()))
                }
                GitNodeKind::Workspace => (Some("workspace".into()), None),
                GitNodeKind::Jar => (Some("cookies".into()), None),
                _ => (None, None),
            };
            let name = name
                .or_else(|| c.name.clone())
                .unwrap_or_else(|| c.path.clone());
            Some(Item {
                verb,
                name: if notes { format!("{name} notes") } else { name },
                scope,
                notes,
            })
        })
        .collect()
}

fn subject(items: &[Item]) -> String {
    let Some(first) = items.first() else {
        return String::new();
    };
    let kind = if items.iter().all(|i| i.notes) {
        "docs"
    } else if items.iter().any(|i| i.verb == "add") {
        "feat"
    } else {
        "chore"
    };
    let scope = match &first.scope {
        Some(s) if items.iter().all(|i| i.scope.as_ref() == Some(s)) => {
            let words: Vec<_> = s.split_whitespace().collect();
            format!("({})", words.join("-").to_lowercase())
        }
        _ => String::new(),
    };
    let parts: Vec<String> = VERBS
        .iter()
        .filter_map(|&verb| {
            let mut names: Vec<&str> = vec![];
            for i in items.iter().filter(|i| i.verb == verb) {
                if !names.contains(&i.name.as_str()) {
                    names.push(&i.name);
                }
            }
            let more = names.len().saturating_sub(NAMES);
            names.truncate(NAMES);
            (!names.is_empty()).then(|| match more {
                0 => format!("{verb} {}", names.join(", ")),
                n => format!("{verb} {} +{n} more", names.join(", ")),
            })
        })
        .collect();
    format!("{kind}{scope}: {}", parts.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(verb: &'static str, name: &str, scope: Option<&str>) -> Item {
        Item {
            verb,
            name: name.into(),
            scope: scope.map(Into::into),
            notes: name.ends_with(" notes"),
        }
    }

    #[test]
    fn shared_folder_is_the_scope_and_new_items_make_it_a_feat() {
        let pay = Some("Itaú Cobrança");
        let items = [
            item("update", "login", pay),
            item("add", "refund", pay),
            item("update", "login", pay),
        ];
        assert_eq!(
            subject(&items),
            "feat(itaú-cobrança): add refund; update login"
        );
    }

    #[test]
    fn spread_changes_drop_the_scope_and_long_lists_are_cut() {
        let items = [
            item("remove", "old", Some("a")),
            item("update", "one", Some("a")),
            item("update", "two", Some("b")),
            item("update", "three", None),
            item("update", "four", None),
        ];
        assert_eq!(
            subject(&items),
            "chore: update one, two, three +1 more; remove old"
        );
    }

    #[test]
    fn notes_only_is_docs() {
        let items = [item("update", "login notes", Some("auth"))];
        assert_eq!(subject(&items), "docs(auth): update login notes");
        assert_eq!(subject(&[]), "");
    }
}
