use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::{
    model::{EntityName, Identifier, Whitelist},
    repository::io::ScopedPath,
};

pub struct WhitelistRegistry {
    scope: ScopedPath,
    /// Serializes read-modify-write cycles on the whitelist file, so that
    /// concurrent API requests cannot overwrite each other's changes.
    write_lock: tokio::sync::Mutex<()>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "_v", rename_all = "lowercase")]
pub enum WhitelistRegistryPayload {
    V1(v1::WhitelistRegistryPayload),
}

pub type WhitelistConfiguration = HashMap<EntityName, Whitelist>;

mod v1 {
    use serde::{Deserialize, Serialize};
    use std::collections::HashMap;

    use crate::model::{EntityName, Whitelist};

    #[derive(Clone, Serialize, Deserialize)]
    pub struct WhitelistRegistryPayload {
        entities: HashMap<EntityName, Whitelist>,
    }

    impl From<WhitelistRegistryPayload> for super::WhitelistConfiguration {
        fn from(value: WhitelistRegistryPayload) -> Self {
            value.entities
        }
    }

    impl From<super::WhitelistConfiguration> for WhitelistRegistryPayload {
        fn from(value: super::WhitelistConfiguration) -> Self {
            WhitelistRegistryPayload { entities: value }
        }
    }
}

impl WhitelistRegistry {
    pub fn new(scope: ScopedPath) -> Self {
        Self {
            scope,
            write_lock: tokio::sync::Mutex::new(()),
        }
    }

    /// Reads the whitelist configuration.
    /// A missing whitelist file is treated as an empty configuration.
    pub async fn get(&self) -> anyhow::Result<WhitelistConfiguration> {
        let path = self.path();

        if !path.exists() {
            return Ok(WhitelistConfiguration::new());
        }

        Self::read(&path)
    }

    pub async fn allow_for_user(
        &self,
        user: EntityName,
        photos: HashSet<Identifier>,
    ) -> anyhow::Result<()> {
        self.modify_for_user(user, |pics| pics.extend(photos)).await
    }

    pub async fn revoke_for_user(
        &self,
        user: EntityName,
        photos: HashSet<Identifier>,
    ) -> anyhow::Result<()> {
        self.modify_for_user(user, |pics| pics.retain(|pic| !photos.contains(pic)))
            .await
    }

    async fn modify_for_user(
        &self,
        user: EntityName,
        modify: impl FnOnce(&mut HashSet<Identifier>),
    ) -> anyhow::Result<()> {
        let _guard = self.write_lock.lock().await;

        let path = self.path();
        let mut config = Self::read(&path)?;

        let Some(entry) = config.get_mut(&user) else {
            anyhow::bail!(
                "The specified entity is new to the whitelist configuration - you need to explicitly add this new entity. visit the whitelist file and add the entity"
            );
        };
        let Whitelist::Select { pics } = entry;
        modify(pics);

        let config = WhitelistRegistryPayload::V1(config.into());
        path.write(serde_json::to_vec_pretty(&config)?)?;

        Ok(())
    }

    fn read(path: &ScopedPath) -> anyhow::Result<WhitelistConfiguration> {
        let WhitelistRegistryPayload::V1(payload) =
            serde_json::from_slice(path.read_binary()?.as_slice())?;

        Ok(payload.into())
    }

    fn path(&self) -> ScopedPath {
        self.scope.join("_def/whitelist.json")
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::HashSet, str::FromStr as _};

    use super::*;

    const PHOTO_A: &str = "202601-01KY7C9TY66CRXTR78207RWH7A";
    const PHOTO_B: &str = "202601-01KY7C9TY66CRXTR78207RWH7B";

    fn registry(test_name: &str, initial: Option<serde_json::Value>) -> WhitelistRegistry {
        let dir = std::env::temp_dir()
            .join("iris-test-whitelist")
            .join(format!("{test_name}-{}", ulid::Ulid::new()));
        std::fs::create_dir_all(dir.join("_def")).unwrap();
        if let Some(initial) = initial {
            std::fs::write(
                dir.join("_def/whitelist.json"),
                serde_json::to_vec(&initial).unwrap(),
            )
            .unwrap();
        }

        WhitelistRegistry::new(ScopedPath::from_allowed_dir(&dir))
    }

    fn entity(name: &str) -> EntityName {
        EntityName::from_str(name).unwrap()
    }

    fn photos(ids: &[&str]) -> HashSet<Identifier> {
        ids.iter()
            .map(|id| Identifier::from_str(id).unwrap())
            .collect()
    }

    fn pics_of(config: &WhitelistConfiguration, name: &str) -> HashSet<Identifier> {
        let Some(Whitelist::Select { pics }) = config.get(&entity(name)) else {
            panic!("entity {name} not found");
        };
        pics.clone()
    }

    fn initial_with_alice() -> serde_json::Value {
        serde_json::json!({
            "_v": "v1",
            "entities": { "alice": { "type": "select", "pics": [PHOTO_A] } }
        })
    }

    #[tokio::test]
    async fn missing_file_is_read_as_empty() {
        let registry = registry("missing", None);

        assert!(registry.get().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn allow_adds_photos() {
        let registry = registry("allow", Some(initial_with_alice()));

        registry
            .allow_for_user(entity("alice"), photos(&[PHOTO_B]))
            .await
            .unwrap();

        let config = registry.get().await.unwrap();
        assert_eq!(pics_of(&config, "alice"), photos(&[PHOTO_A, PHOTO_B]));
    }

    #[tokio::test]
    async fn revoke_removes_only_given_photos_and_ignores_unknown() {
        let registry = registry("revoke", Some(initial_with_alice()));
        registry
            .allow_for_user(entity("alice"), photos(&[PHOTO_B]))
            .await
            .unwrap();

        registry
            .revoke_for_user(
                entity("alice"),
                photos(&[PHOTO_A, "202601-01KY7C9TY66CRXTR78207RWH7Z"]),
            )
            .await
            .unwrap();

        let config = registry.get().await.unwrap();
        assert_eq!(pics_of(&config, "alice"), photos(&[PHOTO_B]));
    }

    #[tokio::test]
    async fn unknown_entity_is_rejected() {
        let registry = registry("unknown", Some(initial_with_alice()));

        assert!(
            registry
                .revoke_for_user(entity("bob"), photos(&[PHOTO_A]))
                .await
                .is_err()
        );
    }
}
