use std::{
    collections::{HashMap, HashSet},
    fmt::Display,
};

use chrono::{DateTime, FixedOffset};
use image::ImageFormat;
use json_patch::jsonptr::Pointer;
use serde::{Deserialize, Serialize};

use crate::model::{Identifier, PhotoOrigin, TagIdentifier};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PhotoMeta {
    pub origin: PhotoOrigin,
    pub original: Option<ImageMeta>,
    pub images: HashMap<String, ImageMeta>,
    pub tags: Vec<TagIdentifier>,
    pub original_sha256: String,
    pub properties: Properties,
    /// `None` when the original image doesn't tell when it was shot (e.g. no EXIF).
    pub shot_time: Option<DateTime<FixedOffset>>,
    pub representative_rgb: [u8; 3],

    // FIXME: Sqlite index saves this type directly
    #[serde(default)]
    pub files: HashMap<String, PhotoRelatedFile>,
    #[serde(default)]
    pub file_name_hint: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PhotoRelatedFile {
    pub file_name: String,
    pub role: HashSet<PhotoRelatedFileRole>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Hash, PartialEq, Eq, utoipa::ToSchema)]
pub enum PhotoRelatedFileRole {
    Original,
    RAW,
}

impl PhotoRelatedFileRole {
    pub fn from_ext(extension: &str) -> Option<PhotoRelatedFileRole> {
        let extension = extension.to_lowercase();
        match extension.as_str() {
            // FUJIFILM RAW
            "raf" => return Some(PhotoRelatedFileRole::RAW),
            // Canon RAW
            "cr3" | "cr2" | "crw" => return Some(PhotoRelatedFileRole::RAW),
            // Pixel RAW
            "dng" => return Some(PhotoRelatedFileRole::RAW),
            _ => {}
        }

        let format = ImageFormat::from_extension(extension)?;
        match format {
            ImageFormat::Png
            | ImageFormat::Jpeg
            | ImageFormat::Gif
            | ImageFormat::WebP
            | ImageFormat::Avif => Some(PhotoRelatedFileRole::Original),
            _ => todo!(),
        }
    }
}

#[derive(Debug, Hash, Eq)]
pub struct ControlledField {
    pub pointer: &'static Pointer,
    pub reason: &'static str,
}

impl ControlledField {
    pub const fn new(pointer: &'static str, reason: &'static str) -> Self {
        Self {
            pointer: Pointer::from_static(pointer),
            reason,
        }
    }
}

impl Display for ControlledField {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.pointer, self.reason)
    }
}

impl PartialEq for ControlledField {
    fn eq(&self, other: &Self) -> bool {
        self.pointer == other.pointer
    }
}

pub const CONTROLLED_FIELDS: &[ControlledField] = &[
    ControlledField::new(
        "/origin",
        "This field contains ID and the photo's ownership, which is immutable",
    ),
    ControlledField::new(
        "/original",
        "This field contains the uploaded photo's image metadata, which is immutable",
    ),
    ControlledField::new(
        "/images",
        "This field contains generated image's metadata, which is immutable",
    ),
    ControlledField::new(
        "/original_sha256",
        "This field contains SHA256 hash of the uploaded photo's image, which is immutable",
    ),
    ControlledField::new(
        "/files",
        "This field points at the photo's files on the disk, which only Iris may register",
    ),
    ControlledField::new(
        "/file_name_hint",
        "This field records the uploaded file's name, which only Iris may set",
    ),
];

impl PhotoMeta {
    pub fn id(&self) -> &Identifier {
        self.origin.id()
    }

    /// The UNIX time to order the photos by: when it was shot, or when it was registered if the
    /// shot time is unknown.
    pub fn sort_time_unix(&self) -> i64 {
        self.shot_time
            .map(|time| time.timestamp())
            .or_else(|| self.id().issued_at().map(|time| time.timestamp()))
            .unwrap_or_default()
    }

    pub fn controlled_field(pointer: &Pointer) -> Option<&'static ControlledField> {
        CONTROLLED_FIELDS
            .iter()
            .find(|ptr| pointer.starts_with(ptr.pointer))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImageMeta {
    pub width: u32,
    pub height: u32,
    pub extension: String,
    pub mime: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Properties {
    pub gps_lat_lng: Option<(f64, f64)>,
    pub machine: Option<String>,
    pub lens: Option<String>,
    pub f_number: Option<f64>,
    pub shutter_speed: Option<NormalizedRational>,
    pub shutter_speed_controlled: Option<bool>,
    pub iso: Option<u64>,
    pub focal: Option<f64>,
    pub orientation: Option<Orientation>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NormalizedRational(pub f32);

#[derive(Debug)]
pub struct Rational(pub i32, pub i32);

impl Rational {
    pub fn to_f64(&self) -> f64 {
        let Rational(denom, num) = self;
        (*num as f64) / (*denom as f64)
    }

    pub fn normalize_to_one(&self) -> NormalizedRational {
        let Rational(denom, num) = self;

        let new_num = (*denom as f32) / (*num as f32);
        NormalizedRational(new_num)
    }
}

#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize)]
pub struct Orientation {
    pub rotation: Rotation,
    pub flip: bool,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rotation {
    #[default]
    Upright,
    UpsideDown,
    CounterClockwise,
    Clockwise,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo_meta() -> PhotoMeta {
        serde_json::from_str(include_str!("./service/test-photo-meta.json")).unwrap()
    }

    #[test]
    fn photos_are_ordered_by_the_shot_time() {
        let photo = photo_meta();

        assert_eq!(photo.sort_time_unix(), photo.shot_time.unwrap().timestamp());
    }

    #[test]
    fn photos_without_the_shot_time_are_ordered_by_the_registered_time() {
        let mut photo = photo_meta();
        photo.shot_time = None;

        // 01M1614WZK85XX9W0X24HCP5BR
        let ulid = ulid::Ulid::from_string("01M1614WZK85XX9W0X24HCP5BR").unwrap();
        assert_eq!(photo.sort_time_unix(), (ulid.timestamp_ms() / 1000) as i64);
    }

    #[test]
    fn unknown_shot_time_and_machine_round_trip_as_null() {
        let mut photo = photo_meta();
        photo.shot_time = None;
        photo.properties.machine = None;

        let json = serde_json::to_value(&photo).unwrap();
        assert!(json["shot_time"].is_null());
        assert!(json["properties"]["machine"].is_null());

        let photo: PhotoMeta = serde_json::from_value(json).unwrap();
        assert!(photo.shot_time.is_none());
        assert!(photo.properties.machine.is_none());
    }
}
