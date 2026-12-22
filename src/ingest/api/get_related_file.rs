use std::sync::Arc;

use axum::{
    body::Body,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
};

use crate::{
    Context,
    api::{error::ApiError, header::private_download},
    auth::extractor::ValidUserSession,
    infra::api::types::{BinaryBody, ClientError},
    model::Identifier,
};

/// Download a related file of the photo
///
/// Retrieves a file registered in the photo's `files` (the original image, RAW file, ...) as-is.
/// The file name is one of the keys of `files` in the photo metadata.
///
/// The files are not processed at all and may contain EXIF such as GPS coordinates,
/// so this endpoint requires an administrator session.
#[utoipa::path(
    get,
    path = "/{photo_id}/files/{file_name}",
    security(
        ("session_header" = []),
        ("session_cookie" = [])
    ),
    params(
        ("photo_id" = String, Path),
        ("file_name" = String, Path, description = "One of the keys of `files` in the photo metadata"),
    ),
    responses(
        (
            status = OK,
            description = "The file is found and its payload is returned as-is.",
            content_type = "application/octet-stream",
            body = BinaryBody,
        ),
        (status = BAD_REQUEST, description = "The parameter/body was invalid", body = ClientError),
        (status = UNAUTHORIZED, description = "The provided credential is not valid", body = ClientError),
        (status = FORBIDDEN, description = "The user is not an administrator", body = ClientError),
        (status = NOT_FOUND, description = "The photo or the file with the name is not found", body = ClientError),
    )
)]
pub async fn get_related_file(
    State(ctx): State<Arc<Context>>,
    ValidUserSession(session): ValidUserSession,
    Path((photo_id, file_name)): Path<(Identifier, String)>,
) -> Result<impl IntoResponse, ApiError> {
    if !session.entity.admin() {
        return Err(ApiError::Forbidden(
            "You need to be admin for this operation".to_string(),
        ));
    }

    let registry = ctx.registry.read().await;
    let photo = registry
        .load_photo(&photo_id)
        .await
        .map_err(ApiError::internal_during("reading the photo metafile"))?
        .ok_or(ApiError::NotFound(
            "the photo with the ID is not found".to_string(),
        ))?;

    let file = registry
        .load_related_file(&photo, &file_name)
        .await
        .map_err(ApiError::internal_during("reading the related file"))?
        .ok_or(ApiError::NotFound(
            "the photo was found, but the file with the name is not registered".to_string(),
        ))?;

    let headers = private_download(&file_name, file.len);

    Ok((StatusCode::OK, headers, Body::from_stream(file.stream)))
}
