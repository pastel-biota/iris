use crate::auth::extractor::ValidUserSession;
use crate::auth::session::ValidSession;
use crate::infra::api::types::{ClientError, SuccessfulResponse, success};
use crate::model::{EntityName, Identifier, Whitelist};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use axum::{Json, extract::State, response::IntoResponse};
use http::StatusCode;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::api::error::ApiError;

pub fn whitelist_router(_ctx: Arc<crate::Context>) -> OpenApiRouter<Arc<crate::Context>> {
    OpenApiRouter::new()
        .routes(routes!(get_whitelist, put_whitelist))
        .routes(routes!(revoke_whitelist))
}

fn ensure_admin(user: &ValidSession) -> Result<(), ApiError> {
    if user.entity.admin() {
        Ok(())
    } else {
        Err(ApiError::Forbidden(
            "You need to be admin for this operation".to_string(),
        ))
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct GetWhitelistResponse {
    /// The photos whitelisted for each entity.
    /// Only the entities registered in the whitelist configuration are listed.
    entities: HashMap<EntityName, Vec<Identifier>>,
}

/// Retrieve the whitelist configuration
///
/// Returns which photos are whitelisted for each entity. Requires an administrator session.
#[utoipa::path(
    get,
    path = "/",
    responses(
        (status = OK, description = "The current whitelist configuration", body = SuccessfulResponse<GetWhitelistResponse>),
        (status = UNAUTHORIZED, description = "The provided credential is not valid", body = ClientError),
        (status = FORBIDDEN, description = "The user is not an administrator", body = ClientError),
    )
)]
async fn get_whitelist(
    State(ctx): State<Arc<crate::Context>>,
    ValidUserSession(user): ValidUserSession,
) -> Result<impl IntoResponse, ApiError> {
    ensure_admin(&user)?;

    let config = ctx
        .whitelist
        .get()
        .await
        .map_err(ApiError::internal_during("reading the whitelist"))?;

    let entities = config
        .into_iter()
        .map(|(entity, whitelist)| {
            let Whitelist::Select { pics } = whitelist;
            let mut pics: Vec<Identifier> = pics.into_iter().collect();
            pics.sort_by_cached_key(|pic| pic.to_string());
            (entity, pics)
        })
        .collect();

    Ok((
        StatusCode::OK,
        Json(success(GetWhitelistResponse { entities })),
    )
        .into_response())
}

#[derive(Debug, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct SetWhitelistParameters {
    photo: HashSet<Identifier>,
    entity: EntityName,
}

pub type SetWhitelistResponse = ();

/// Add photos to the entity's whitelist
#[utoipa::path(
    put,
    path = "/",
    request_body(content = SetWhitelistParameters, content_type = "application/json"),
    responses(
        (status = OK, description = "The photos were added to the whitelist", body = SuccessfulResponse<SetWhitelistResponse>),
        (status = BAD_REQUEST, description = "The parameter/body was invalid", body = ClientError),
        (status = UNAUTHORIZED, description = "The provided credential is not valid", body = ClientError),
        (status = FORBIDDEN, description = "The user is not an administrator", body = ClientError),
    )
)]
async fn put_whitelist(
    State(ctx): State<Arc<crate::Context>>,
    ValidUserSession(user): ValidUserSession,
    Json(param): Json<SetWhitelistParameters>,
) -> Result<impl IntoResponse, ApiError> {
    ensure_admin(&user)?;

    ctx.whitelist
        .allow_for_user(param.entity, param.photo)
        .await
        .map_err(ApiError::internal_during("configuring the whitelist"))?;

    Ok((StatusCode::OK, Json(success(()))).into_response())
}

/// Remove photos from the entity's whitelist
///
/// Photos which are not in the entity's whitelist are ignored.
#[utoipa::path(
    post,
    path = "/revoke",
    request_body(content = SetWhitelistParameters, content_type = "application/json"),
    responses(
        (status = OK, description = "The photos were removed from the whitelist", body = SuccessfulResponse<SetWhitelistResponse>),
        (status = BAD_REQUEST, description = "The parameter/body was invalid", body = ClientError),
        (status = UNAUTHORIZED, description = "The provided credential is not valid", body = ClientError),
        (status = FORBIDDEN, description = "The user is not an administrator", body = ClientError),
    )
)]
async fn revoke_whitelist(
    State(ctx): State<Arc<crate::Context>>,
    ValidUserSession(user): ValidUserSession,
    Json(param): Json<SetWhitelistParameters>,
) -> Result<impl IntoResponse, ApiError> {
    ensure_admin(&user)?;

    ctx.whitelist
        .revoke_for_user(param.entity, param.photo)
        .await
        .map_err(ApiError::internal_during("configuring the whitelist"))?;

    Ok((StatusCode::OK, Json(success(()))).into_response())
}
