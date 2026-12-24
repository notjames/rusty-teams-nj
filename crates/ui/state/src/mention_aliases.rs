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
}
