use serde::{Deserialize, Serialize};
use store::Store;

pub const MENTION_ALIASES_META_KEY: &str = "mention_aliases";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AliasPerson {
    pub user_id: String,
    pub display_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AliasTarget {
    Everyone,
    Channel,
    Team,
    People { members: Vec<AliasPerson> },
}

impl AliasTarget {
    pub fn summary(&self) -> String {
        match self {
            Self::Everyone => "Everyone (or Channel in channels)".to_owned(),
            Self::Channel => "Channel".to_owned(),
            Self::Team => "Team".to_owned(),
            Self::People { members } => members
                .iter()
                .map(|member| member.display_name.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MentionAlias {
    pub name: String,
    pub target: AliasTarget,
}

pub fn default_aliases() -> Vec<MentionAlias> {
    vec![MentionAlias {
        name: "here".to_owned(),
        target: AliasTarget::Everyone,
    }]
}

pub fn normalize_alias_name(raw: &str) -> String {
    raw.trim()
        .trim_start_matches('@')
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

pub fn load_mention_aliases(store: &Store) -> Vec<MentionAlias> {
    let Some(raw) = store.meta(MENTION_ALIASES_META_KEY).ok().flatten() else {
        return default_aliases();
    };
    serde_json::from_str::<Vec<MentionAlias>>(&raw).unwrap_or_else(|_| default_aliases())
}

pub fn save_mention_aliases(store: &Store, aliases: &[MentionAlias]) {
    let Ok(raw) = serde_json::to_string(aliases) else {
        return;
    };
    if let Err(error) = store.set_meta(MENTION_ALIASES_META_KEY, &raw) {
        log::warn!("saving {MENTION_ALIASES_META_KEY} failed: {error}");
    }
}

pub fn matching_aliases(aliases: &[MentionAlias], query: &str) -> Vec<MentionAlias> {
    let needle = normalize_alias_name(query);
    if needle.is_empty() {
        return Vec::new();
    }
    let mut exact = Vec::new();
    let mut prefix = Vec::new();
    let mut contains = Vec::new();
    for alias in aliases {
        let name = normalize_alias_name(&alias.name);
        if name.is_empty() {
            continue;
        }
        if name == needle {
            exact.push(alias.clone());
        } else if name.starts_with(&needle) {
            prefix.push(alias.clone());
        } else if name.contains(&needle) {
            contains.push(alias.clone());
        }
    }
    exact.extend(prefix);
    exact.extend(contains);
    exact
}

/// Executes a `/alias ...` composer command against `store` and returns a
/// short status notice for the user. Returns `None` if `input` is not a
/// `/alias` command.
pub fn apply_alias_command(
    store: &Store,
    input: &str,
    mentioned_people: &[AliasPerson],
) -> Option<String> {
    let trimmed = input.trim();
    let rest = if trimmed == "/alias" {
        ""
    } else if let Some(after) = trimmed.strip_prefix("/alias ") {
        after.trim()
    } else {
        return None;
    };

    let mut aliases = load_mention_aliases(store);
    if rest.is_empty() || rest.eq_ignore_ascii_case("list") {
        if aliases.is_empty() {
            return Some("No @mention aliases configured.".to_owned());
        }
        let summary = aliases
            .iter()
            .map(|a| format!("@{} → {}", a.name, a.target.summary()))
            .collect::<Vec<_>>()
            .join("; ");
        return Some(format!("Aliases: {summary}"));
    }

    let mut parts = rest.split_whitespace();
    let first = parts.next().unwrap_or_default();
    if matches!(first.to_ascii_lowercase().as_str(), "remove" | "rm" | "delete") {
        let Some(raw_name) = parts.next() else {
            return Some("Usage: /alias remove <name>".to_owned());
        };
        let name = normalize_alias_name(raw_name);
        if name.is_empty() {
            return Some("Usage: /alias remove <name>".to_owned());
        }
        let before = aliases.len();
        aliases.retain(|a| normalize_alias_name(&a.name) != name);
        if aliases.len() == before {
            return Some(format!("No alias named @{name}."));
        }
        save_mention_aliases(store, &aliases);
        return Some(format!("Removed alias @{name}."));
    }

    let name = normalize_alias_name(first);
    if name.is_empty() {
        return Some(
            "Usage: /alias <name> everyone|channel|team|@person... | /alias remove <name> | /alias list"
                .to_owned(),
        );
    }

    let target_arg = rest[first.len()..].trim();
    let target = match target_arg.to_ascii_lowercase().as_str() {
        "everyone" | "@everyone" => AliasTarget::Everyone,
        "channel" | "@channel" => AliasTarget::Channel,
        "team" | "@team" => AliasTarget::Team,
        _ if !mentioned_people.is_empty() => {
            let mut deduped = Vec::new();
            for person in mentioned_people {
                if !deduped
                    .iter()
                    .any(|p: &AliasPerson| p.user_id == person.user_id)
                {
                    deduped.push(person.clone());
                }
            }
            AliasTarget::People { members: deduped }
        }
        _ => {
            return Some(
                "Usage: /alias <name> everyone|channel|team|@person... | /alias remove <name> | /alias list"
                    .to_owned(),
            );
        }
    };

    let target_summary = target.summary();
    if let Some(existing) = aliases
        .iter_mut()
        .find(|a| normalize_alias_name(&a.name) == name)
    {
        existing.name = name.clone();
        existing.target = target;
    } else {
        aliases.push(MentionAlias {
            name: name.clone(),
            target,
        });
    }
    save_mention_aliases(store, &aliases);
    Some(format!("Saved alias @{name} → {target_summary}."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_include_here_to_everyone() {
        let store = Store::open_in_memory().unwrap();
        let aliases = load_mention_aliases(&store);
        assert_eq!(aliases, default_aliases());
        assert_eq!(aliases[0].name, "here");
        assert_eq!(aliases[0].target, AliasTarget::Everyone);
    }

    #[test]
    fn aliases_round_trip_through_store_meta() {
        let store = Store::open_in_memory().unwrap();
        let custom = vec![
            MentionAlias {
                name: "here".to_owned(),
                target: AliasTarget::Everyone,
            },
            MentionAlias {
                name: "sre".to_owned(),
                target: AliasTarget::People {
                    members: vec![
                        AliasPerson {
                            user_id: "u1".to_owned(),
                            display_name: "Alice".to_owned(),
                        },
                        AliasPerson {
                            user_id: "u2".to_owned(),
                            display_name: "Bob".to_owned(),
                        },
                    ],
                },
            },
        ];
        save_mention_aliases(&store, &custom);
        assert_eq!(load_mention_aliases(&store), custom);
    }

    #[test]
    fn matching_ranks_exact_before_prefix_before_substring() {
        let aliases = vec![
            MentionAlias {
                name: "myhere".to_owned(),
                target: AliasTarget::Everyone,
            },
            MentionAlias {
                name: "hereafter".to_owned(),
                target: AliasTarget::Channel,
            },
            MentionAlias {
                name: "here".to_owned(),
                target: AliasTarget::Everyone,
            },
        ];
        let matched: Vec<String> = matching_aliases(&aliases, "@HeRe")
            .into_iter()
            .map(|a| a.name)
            .collect();
        assert_eq!(matched, vec!["here", "hereafter", "myhere"]);
    }

    #[test]
    fn alias_command_creates_lists_updates_and_removes() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(apply_alias_command(&store, "hello world", &[]), None);

        let list = apply_alias_command(&store, "/alias list", &[]).unwrap();
        assert!(list.contains("@here"));

        let added = apply_alias_command(&store, "/alias squad team", &[]).unwrap();
        assert!(added.contains("@squad"));
        assert!(
            load_mention_aliases(&store)
                .iter()
                .any(|a| a.name == "squad" && a.target == AliasTarget::Team)
        );

        let people = vec![
            AliasPerson {
                user_id: "u1".to_owned(),
                display_name: "Alice".to_owned(),
            },
            AliasPerson {
                user_id: "u2".to_owned(),
                display_name: "Bob".to_owned(),
            },
        ];
        let oncall = apply_alias_command(&store, "/alias @oncall @Alice @Bob", &people).unwrap();
        assert!(oncall.contains("@oncall"));
        assert!(
            load_mention_aliases(&store).iter().any(|a| {
                a.name == "oncall"
                    && a.target
                        == AliasTarget::People {
                            members: people.clone(),
                        }
            })
        );

        let removed = apply_alias_command(&store, "/alias remove squad", &[]).unwrap();
        assert!(removed.contains("Removed alias @squad"));
        assert!(!load_mention_aliases(&store).iter().any(|a| a.name == "squad"));
    }
}
