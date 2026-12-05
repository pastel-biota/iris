use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::{
    model::{EntityName, Identifier, Whitelist},
    repository::io::ScopedPath,
};

pub struct WhitelistRegistry {
    scope: ScopedPath,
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
        Self { scope }
    }

    pub async fn get(&self) -> anyhow::Result<WhitelistConfiguration> {
        let path = self.path();

        let WhitelistRegistryPayload::V1(payload) =
            serde_json::from_slice(path.read_binary()?.as_slice())?;

        Ok(payload.into())
    }

    pub async fn allow_for_user(
        &self,
        user: EntityName,
        photos: HashSet<Identifier>,
    ) -> anyhow::Result<()> {
        let path = self.path();
        let WhitelistRegistryPayload::V1(payload) =
            serde_json::from_slice(path.read_binary()?.as_slice())?;
        let mut config: WhitelistConfiguration = payload.into();

        let Some(mut entry) = config.get_mut(&user) else {
            anyhow::bail!(
                "The specified entity is new to the whitelist configuration - you need to explicitly add this new entity. visit the whitelist file and add the entity"
            );
        };
        let Whitelist::Select { pics } = &mut entry;
        pics.extend(photos);

        let config = WhitelistRegistryPayload::V1(config.into());
        path.write(serde_json::to_vec_pretty(&config)?)?;

        Ok(())
    }

    fn path(&self) -> ScopedPath {
        self.scope.join("_def/whitelist.json")
    }
}
