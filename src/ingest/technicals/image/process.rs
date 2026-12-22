use bytes::Bytes;
use chrono::{DateTime, FixedOffset};
use image::Rgb;

use crate::{
    model::{ImageMeta, Properties},
    services::{
        extract::{color, exif},
        image::decode,
    },
};

pub use crate::services::hash::retrieve_file_hash as get_hash;

pub struct ProcessedImage {
    pub shot_time: Option<DateTime<FixedOffset>>,
    pub image_property: Properties,
    pub averaged_color: Rgb<u8>,
    pub original_meta: ImageMeta,
}

#[derive(Debug, thiserror::Error)]
pub enum ProcessImageError {
    #[error("The file could not be decoded as an image: {0:#}")]
    Undecodable(anyhow::Error),
    #[error(transparent)]
    Anyhow(#[from] anyhow::Error),
}

pub async fn process_image(original_bytes: Bytes) -> Result<ProcessedImage, ProcessImageError> {
    let decoded = decode::decode_image(original_bytes.clone())
        .await
        .map_err(ProcessImageError::Undecodable)?;

    let exif_payloads = exif::read_exif(&original_bytes);

    let original_meta = decode::get_original_image_meta(&decoded.image, &decoded.format)?;
    let averaged_color = color::average_color(&decoded.image);

    Ok(ProcessedImage {
        shot_time: exif_payloads.shot_time,
        image_property: exif_payloads.props,
        averaged_color,
        original_meta,
    })
}
