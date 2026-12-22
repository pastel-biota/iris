use std::sync::Arc;

use axum::{
    Json,
    extract::{Multipart, State},
    http::StatusCode,
    response::IntoResponse,
};
use chrono::Utc;
use http::request::Parts;

use crate::{
    Context,
    api::error::ApiError,
    auth::extractor::ValidUserSession,
    event::Event,
    infra::api::types::{ClientError, FileForm, SuccessfulResponse, success},
    ingest::{
        api::scheme::PhotoScheme,
        technicals::{
            form::{FormFile, receive_form_file},
            image::{
                process::{ProcessImageError, get_hash, process_image},
                property::process_properties,
            },
        },
    },
    model::Identifier,
    repository::registry::NewPhotoParam,
    services::extract::exif::FALLBACK_OFFSET,
};

#[derive(Clone, Debug, serde::Serialize, utoipa::ToSchema)]
pub struct NewPhotoResponse {
    photo: PhotoScheme,
}

pub const MAX_BODY: usize = 100 * 1024 * 1024;

/// Registers a new photo
///
/// Upload a photo payload and register. This triggers the image processing.
/// Note that the response from this endpoint does not guarantee (and practically does not mean)
/// that the image has been generated. However representative_rgb is available, and the client can
/// use this value to show the placeholder for the uploaded photo, until the image is being
/// processed.
///
/// Information the image doesn't have (e.g. no EXIF) is registered as `null`.
///
/// You need to be logged in to use this endpoint.
#[utoipa::path(
    post,
    path = "/",
    security(
        ("session_header" = []),
        ("session_cookie" = [])
    ),
    request_body(content = FileForm, content_type = "multipart/form-data"),
    responses(
        (status = CREATED, description = "The photo was registered and the image processing was queued.", body = SuccessfulResponse<NewPhotoResponse>),
        (status = CONFLICT, description = "There already was a photo registered with the matching hash", body = ClientError),
        (status = BAD_REQUEST, description = "The parameter/body was invalid", body = ClientError),
    )
)]
pub async fn new_photo(
    State(ctx): State<Arc<Context>>,
    ValidUserSession(_): ValidUserSession,
    parts: Parts,
    mut multipart: Multipart,
) -> Result<impl IntoResponse, ApiError> {
    let Some(length) = parts
        .headers
        .get(http::header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<usize>().ok())
    else {
        return Err(ApiError::BadRequest(
            "Content-Length needs to be provided".to_owned(),
        ));
    };

    let file = match receive_form_file(&mut multipart, &ctx.ingest.sized_sream, length).await {
        Ok(file) => file,
        Err(err_response) => {
            return Ok(err_response);
        }
    };
    let FormFile { payload, file_name } = file;

    let Some(file_name) = file_name else {
        return Err(ApiError::BadRequest(
            "file name needs to be provided".into(),
        ));
    };

    let content = payload
        .read()
        .await
        .map_err(ApiError::internal_during("reading the body content"))?;
    let bytes = &content.bytes;

    tracing::info!("Beginning registeration");

    let sha256 = get_hash(bytes);

    {
        tracing::debug!("Retrieving registry for verifying the conflict");
        let registry = ctx.registry.read().await;
        tracing::debug!("Retrieved registry");

        if registry
            .image_exists_with_hash(&sha256)
            .await
            .map_err(ApiError::internal_during("checking the hash conflict"))?
        {
            return Err(ApiError::Conflict("hash conflicted".to_string()));
        }
    }

    let processed = match process_image(bytes.clone()).await {
        Ok(processed) => processed,
        Err(err @ ProcessImageError::Undecodable(_)) => {
            return Err(err).map_err(ApiError::passthrough(ApiError::BadRequest));
        }
        Err(err @ ProcessImageError::Anyhow(_)) => {
            return Err(err).map_err(ApiError::internal_during("processing the image"));
        }
    };
    let properties = process_properties(&ctx.service.property, processed.image_property)
        .map_err(ApiError::internal_during("processing the image properties"))?;

    // The year and month in the ID also decide the directory. Use today's when the image doesn't
    // tell when it was shot.
    let id_date = processed
        .shot_time
        .unwrap_or_else(|| Utc::now().with_timezone(&FALLBACK_OFFSET));
    let photo_id = Identifier::new(&id_date, &ulid::Ulid::new().to_string());

    let new_photo = NewPhotoParam {
        id: photo_id.clone(),
        original: processed.original_meta,
        original_sha256: sha256,
        shot_time: processed.shot_time,
        representative_rgb: processed.averaged_color.0,
        file_name_hint: file_name.clone(),
        properties,
    };

    // The handler is dropped when the client disconnects. Stopping halfway would leave a photo
    // without its original image, which can't be uploaded again either (the hash conflicts), so
    // see the registration through on its own task.
    let ctx = ctx.clone();
    let image = bytes.clone();
    let new_photo = tokio::spawn(async move {
        let new_photo = {
            let mut registry = ctx.registry.write().await;
            let new_photo = registry
                .new_photo(new_photo)
                .await
                .map_err(ApiError::internal_during("registering the photo"))?;
            registry
                .upload_original_image(&photo_id, &file_name, image.as_ref())
                .await
                .map_err(ApiError::internal_during("uploading the original image"))?;

            new_photo
        };

        ctx.event_tx
            .send(Event::PhotoRegistered { photo_id })
            .await
            .map_err(ApiError::internal_during("queueing the registration event"))?;

        Ok::<_, ApiError>(new_photo)
    })
    .await
    .map_err(ApiError::internal_during("registering the photo"))??;

    let response = NewPhotoResponse {
        photo: new_photo.into(),
    };

    Ok((StatusCode::CREATED, Json(success(response))).into_response())
}
