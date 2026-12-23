use serde::{Deserialize, Serialize};
use store::Store;

/// Reserved `drafts.conversation_id` for an unsent new-chat message.
pub const NEW_CHAT_DRAFT_ID: &str = "__new_chat_draft__";

const NEW_CHAT_DRAFT_META_KEY: &str = "new_chat_draft";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewChatDraftPerson {
    pub user_id: String,
    pub name: String,
    #[serde(default)]
    pub mail: Option<String>,
    #[serde(default)]
    pub organization: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewChatDraftMeta {
    #[serde(default)]
    pub people: Vec<NewChatDraftPerson>,
    #[serde(default)]
    pub group_name: String,
}

impl NewChatDraftMeta {
    pub fn is_empty(&self) -> bool {
        self.people.is_empty() && self.group_name.trim().is_empty()
    }

    pub fn title(&self) -> String {
        let group = self.group_name.trim();
        if !group.is_empty() {
            return group.to_owned();
        }
        if !self.people.is_empty() {
            return self
                .people
                .iter()
                .map(|person| person.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
        }
        app_base::ui_locale::tr("new_chat.starting_title")
    }
}

pub fn load_new_chat_draft(store: &Store) -> Option<NewChatDraftMeta> {
    let raw = store.meta(NEW_CHAT_DRAFT_META_KEY).ok().flatten()?;
    if raw.trim().is_empty() {
        return None;
    }
    let meta: NewChatDraftMeta = serde_json::from_str(&raw).ok()?;
    (!meta.is_empty()).then_some(meta)
}

pub fn save_new_chat_draft(store: &Store, meta: &NewChatDraftMeta) {
    if meta.is_empty() {
        let _ = store.set_meta(NEW_CHAT_DRAFT_META_KEY, "");
        return;
    }
    if let Ok(json) = serde_json::to_string(meta) {
        let _ = store.set_meta(NEW_CHAT_DRAFT_META_KEY, &json);
    }
}

pub fn clear_new_chat_draft(store: &Store) {
    let _ = store.set_meta(NEW_CHAT_DRAFT_META_KEY, "");
    let _ = store.delete_draft(NEW_CHAT_DRAFT_ID);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_and_clears_new_chat_draft_meta() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(load_new_chat_draft(&store), None);

        let meta = NewChatDraftMeta {
            people: vec![
                NewChatDraftPerson {
                    user_id: "u1".into(),
                    name: "Ada Lovelace".into(),
                    mail: Some("ada@example.com".into()),
                    organization: None,
                },
                NewChatDraftPerson {
                    user_id: "u2".into(),
                    name: "Grace Hopper".into(),
                    mail: None,
                    organization: Some("Navy".into()),
                },
            ],
            group_name: String::new(),
        };
        assert_eq!(meta.title(), "Ada Lovelace, Grace Hopper");
        save_new_chat_draft(&store, &meta);
        assert_eq!(load_new_chat_draft(&store), Some(meta));

        clear_new_chat_draft(&store);
        assert_eq!(load_new_chat_draft(&store), None);
    }

    #[test]
    fn group_name_takes_precedence_for_title() {
        let meta = NewChatDraftMeta {
            people: vec![NewChatDraftPerson {
                user_id: "u1".into(),
                name: "Ada Lovelace".into(),
                mail: None,
                organization: None,
            }],
            group_name: "Release Crew".into(),
        };
        assert_eq!(meta.title(), "Release Crew");
    }
}
