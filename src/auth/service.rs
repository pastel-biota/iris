use crate::{
    auth::{config::Entity, context::AuthContext, password::Password, session::ValidSession},
    model::EntityName,
};

#[derive(thiserror::Error, Debug)]
pub enum LoginError {
    #[error("The username or password is not correct")]
    InvalidCredential,

    #[error(transparent)]
    GenericError(#[from] anyhow::Error),
}

pub async fn login_to_entity(
    ctx: &AuthContext,
    username: &EntityName,
    password: &Password,
) -> Result<String, LoginError> {
    let entity = ctx.config.entities.get(username).cloned();
    let hashed = entity.as_ref().map(|entity| match entity {
        Entity::User(user) => user.password.clone(),
        Entity::Federation(federation) => federation.password.clone(),
    });

    // bcrypt is deliberately slow (~hundreds of ms at cost 12): run it off the async
    // workers so a burst of login attempts cannot stall every other request.
    let password = password.clone();
    let verified = tokio::task::spawn_blocking(move || {
        super::password::verify_password(&password, hashed.as_ref())
    })
    .await
    .map_err(anyhow::Error::from)??;

    // An unknown user is verified against a dummy hash only to keep the timing uniform:
    // the result must never let it through, even if the dummy hash happens to match.
    let (true, Some(entity)) = (verified, entity) else {
        return Err(LoginError::InvalidCredential);
    };

    let session_key = ctx.state.sessions().new_session(entity)?;

    Ok(session_key)
}

pub async fn verify_session(
    ctx: &AuthContext,
    session_key: &str,
) -> anyhow::Result<Option<ValidSession>> {
    ctx.state.sessions().get_session(session_key)
}

#[cfg(test)]
mod tests {
    use std::str::FromStr as _;

    use super::{LoginError, login_to_entity, verify_session};
    use crate::{
        auth::{config::AuthConfig, context::AuthContext, password::Password},
        infra::sqlite::SqliteConnection,
        model::EntityName,
        repository::io::ScopedPath,
    };

    async fn auth_context() -> AuthContext {
        let dir = std::env::temp_dir().join(format!(
            "iris-auth-test-{}-{}",
            std::process::id(),
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let db = SqliteConnection::connect(&ScopedPath::from_allowed_dir(&dir))
            .await
            .unwrap();

        AuthContext::new(AuthConfig::default(), db)
    }

    /// An unknown user is checked against a dummy hash of "dummy": sending that password
    /// used to pass the check and panic while holding the session lock, poisoning it and
    /// locking everyone out until a restart.
    #[tokio::test]
    async fn unknown_user_with_the_dummy_password_is_rejected() {
        let ctx = auth_context().await;
        let username = EntityName::from_str("nobody").unwrap();
        let password = Password::from_string("dummy".to_string());

        let result = login_to_entity(&ctx, &username, &password).await;
        assert!(matches!(result, Err(LoginError::InvalidCredential)));

        // The session store is still usable afterwards.
        assert!(
            verify_session(&ctx, "no-such-session")
                .await
                .unwrap()
                .is_none()
        );
    }
}
