use crate::auth::extractor::ValidUserSession;
use crate::infra::api::types::{ClientError, SuccessfulResponse, success};
use crate::model::{EntityName, Identifier};
use std::collections::HashSet;
use std::sync::Arc;

use axum::{Json, extract::State, response::IntoResponse};
use http::StatusCode;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::api::error::ApiError;

pub fn whitelist_router(_ctx: Arc<crate::Context>) -> OpenApiRouter<Arc<crate::Context>> {
    OpenApiRouter::new().routes(routes!(put_whitelist))
}

#[derive(Debug, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct SetWhitelistParameters {
    photo: HashSet<Identifier>,
    entity: EntityName,
}

pub type SetWhitelistResponse = ();

#[utoipa::path(
    put,
    path = "/",
    request_body(content = SetWhitelistParameters, content_type = "application/json"),
    responses(
        (status = OK, description = "The user has been successfully logged in and the session is issued", body = SuccessfulResponse<SetWhitelistResponse>),
        (status = BAD_REQUEST, description = "The parameter/body was invalid", body = ClientError),
        (status = UNAUTHORIZED, description = "The provided credential is not valid", body = ClientError),
    )
)]
async fn put_whitelist(
    State(ctx): State<Arc<crate::Context>>,
    ValidUserSession(user): ValidUserSession,
    Json(param): Json<SetWhitelistParameters>,
) -> Result<impl IntoResponse, ApiError> {
    if !user.entity.admin() {
        return Err(ApiError::Forbidden(
            "You need to be admin for this operation".to_string(),
        ));
    }

    ctx.whitelist
        .allow_for_user(param.entity, param.photo)
        .await
        .map_err(ApiError::internal_during("configuring the whitelist"))?;

    Ok((StatusCode::OK, Json(success(()))).into_response())
}
