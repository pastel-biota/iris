use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::{auth::password::HashedPassword, model::EntityName};

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AuthConfig {
    pub entities: HashMap<EntityName, Entity>,
    pub unrestricted_instance: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Entity {
    User(UserEntity),
    Federation(FederationEntity),
}

impl Entity {
    pub fn name(&self) -> &EntityName {
        match self {
            Entity::User(entity) => &entity.name,
            Entity::Federation(entity) => &entity.name,
        }
    }

    pub fn admin(&self) -> bool {
        match self {
            Entity::User(entity) => entity.administrator,
            Entity::Federation(_) => false,
        }
    }

    pub fn has_full_image_access(&self) -> bool {
        match self {
            Entity::User(entity) => entity.has_full_image_access,
            Entity::Federation(entity) => entity.has_full_image_access,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UserEntity {
    pub name: EntityName,
    pub password: HashedPassword,
    #[serde(default)]
    pub has_full_image_access: bool,
    #[serde(default)]
    pub administrator: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FederationEntity {
    pub name: EntityName,
    pub password: HashedPassword,
    #[serde(default)]
    pub has_full_image_access: bool,
}

pub fn serialize_new_user(name: EntityName, password: HashedPassword) -> anyhow::Result<String> {
    let mut config = AuthConfig::default();

    config.entities.insert(
        name.clone(),
        Entity::User(UserEntity {
            name,
            password,
            has_full_image_access: false,
            administrator: false,
        }),
    );

    Ok(toml::to_string(&config)?)
}
