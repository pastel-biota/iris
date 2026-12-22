use std::io::Cursor;

use anyhow::{Context, bail};

use chrono::{DateTime, FixedOffset, NaiveDateTime};
use exif::{Exif, In, Tag, Value};

use crate::model::{Orientation, Properties, Rational, Rotation};

/// Used when the camera didn't write the timezone (common when the timezone setting isn't
/// configured in-camera).
pub const FALLBACK_OFFSET: FixedOffset = FixedOffset::east_opt(9 * 60 * 60).unwrap();

/// Anything the image doesn't have, or has in a broken form, is `None`.
#[derive(Default)]
pub struct ExifPayload {
    pub props: Properties,
    pub shot_time: Option<DateTime<FixedOffset>>,
}

/// Reads the EXIF from the image. An image without (readable) EXIF is not an error: every field is
/// `None` then.
pub fn read_exif(bytes: &[u8]) -> ExifPayload {
    match exif::Reader::new().read_from_container(&mut Cursor::new(bytes)) {
        Ok(exif) => exif_to_image_property(&ExifData(exif)),
        Err(err) => {
            tracing::info!("Registering the image without EXIF: {err}");
            ExifPayload::default()
        }
    }
}

struct ExifData(Exif);

impl ExifData {
    pub fn get_ascii(&self, tag: Tag) -> Option<&str> {
        let Value::Ascii(ref exif_ascii) = self.0.get_field(tag, In::PRIMARY)?.value else {
            return None;
        };

        let array = exif_ascii.first()?;
        str::from_utf8(array.as_slice()).ok()
    }

    pub fn get_indexed(&self, tag: Tag) -> Option<u32> {
        self.0.get_field(tag, In::PRIMARY)?.value.get_uint(0)
    }

    pub fn get_rational(&self, tag: Tag) -> anyhow::Result<Option<Rational>> {
        let Some(field) = self.0.get_field(tag, In::PRIMARY) else {
            return Ok(None);
        };

        match field.value {
            Value::Rational(ref exif_rational) => {
                let Some(exif_rational) = exif_rational.first() else {
                    return Ok(None);
                };
                Ok(Some(Rational(
                    exif_rational
                        .denom
                        .try_into()
                        .context("Rational value from EXIF is out of range")?,
                    exif_rational
                        .num
                        .try_into()
                        .context("Rational value from EXIF is out of range")?,
                )))
            }
            Value::SRational(ref exif_rational) => {
                let Some(exif_rational) = exif_rational.first() else {
                    return Ok(None);
                };
                Ok(Some(Rational(exif_rational.denom, exif_rational.num)))
            }
            _ => Ok(None),
        }
    }

    #[allow(unused)]
    pub fn display_report(&self) {
        for field in self.0.fields() {
            println!("\x1b[38;5;5m{}\x1b[m [{}]", field.tag, field.tag.1);
            println!("   {}", field.display_value());
            println!("   \x1b[38;5;245m{:?}\x1b[m", field.value);
        }
    }
}

fn exif_to_image_property(exif: &ExifData) -> ExifPayload {
    let gps_lat = readable(gps_degree(
        exif,
        Tag::GPSLatitude,
        Tag::GPSLatitudeRef,
        ("S", "N"),
    ));
    let gps_long = readable(gps_degree(
        exif,
        Tag::GPSLongitude,
        Tag::GPSLongitudeRef,
        ("W", "E"),
    ));

    // 0/0 is a way to write "unknown", which results in NaN or infinity.
    let number = |tag| {
        readable(exif.get_rational(tag))
            .map(|value| value.to_f64())
            .filter(|value| value.is_finite())
    };

    ExifPayload {
        shot_time: time_value(exif, Tag::DateTime, Tag::OffsetTime)
            .or_else(|| time_value(exif, Tag::DateTimeOriginal, Tag::OffsetTimeOriginal)),
        props: Properties {
            machine: machinery(exif, Tag::Make, Tag::Model),
            lens: machinery(exif, Tag::LensMake, Tag::LensModel),
            orientation: get_orientation(exif),
            gps_lat_lng: gps_lat.zip(gps_long),
            f_number: number(Tag::FNumber),
            shutter_speed: readable(exif.get_rational(Tag::ExposureTime))
                .map(|value| value.normalize_to_one())
                .filter(|value| value.0.is_finite()),
            shutter_speed_controlled: exif.get_indexed(Tag::ExposureMode).map(|mode| mode == 1),
            iso: exif
                .get_indexed(Tag::PhotographicSensitivity)
                .map(Into::into),
            focal: number(Tag::FocalLength),
        },
    }
}

/// Treats a malformed value as if it was not there, leaving a log.
fn readable<T>(value: anyhow::Result<Option<T>>) -> Option<T> {
    value.unwrap_or_else(|err| {
        tracing::warn!("Ignoring a malformed EXIF value: {err:#}");
        None
    })
}

fn time_value(exif: &ExifData, date_time: Tag, offset_time: Tag) -> Option<DateTime<FixedOffset>> {
    // YYYY:MM:DD hh:mm:ss
    let timestamp = exif.get_ascii(date_time)?;
    // Unset clocks are written as blanks or zeros, which don't parse either.
    let time = NaiveDateTime::parse_from_str(timestamp.trim(), "%Y:%m:%d %H:%M:%S").ok()?;
    let offset = exif
        .get_ascii(offset_time)
        .and_then(|offset| offset.trim().parse::<FixedOffset>().ok())
        .unwrap_or(FALLBACK_OFFSET);

    time.and_local_timezone(offset).single()
}

fn get_orientation(exif: &ExifData) -> Option<Orientation> {
    Some(match exif.get_indexed(Tag::Orientation)? {
        1 => Orientation {
            rotation: Rotation::Upright,
            flip: false,
        },
        2 => Orientation {
            rotation: Rotation::Upright,
            flip: true,
        },
        3 => Orientation {
            rotation: Rotation::UpsideDown,
            flip: false,
        },
        4 => Orientation {
            rotation: Rotation::UpsideDown,
            flip: true,
        },
        5 => Orientation {
            rotation: Rotation::CounterClockwise,
            flip: true,
        },
        6 => Orientation {
            rotation: Rotation::Clockwise,
            flip: false,
        },
        7 => Orientation {
            rotation: Rotation::Clockwise,
            flip: true,
        },
        8 => Orientation {
            rotation: Rotation::CounterClockwise,
            flip: false,
        },
        _ => return None,
    })
}

fn machinery(exif: &ExifData, vendor: Tag, model: Tag) -> Option<String> {
    let vendor = exif.get_ascii(vendor).map(str::trim);
    let model = exif
        .get_ascii(model)
        .map(str::trim)
        .filter(|model| !model.is_empty())?;

    if let Some(vendor) = vendor
        && !model.contains(vendor)
    {
        Some(format!("{vendor} {model}"))
    } else {
        Some(model.to_string())
    }
}

fn gps_degree(
    exif: &ExifData,
    value: Tag,
    refs: Tag,
    (minus, plus): (&str, &str),
) -> anyhow::Result<Option<f64>> {
    let Some(field) = exif.0.get_field(value, In::PRIMARY) else {
        return Ok(None);
    };

    let Value::Rational(components) = &field.value else {
        bail!("GPS Latitude was not in the expected form");
    };

    let [deg, min, sec] = components.as_slice() else {
        bail!("GPS Latitude was not in the expected form");
    };

    let Some(refs) = exif.get_ascii(refs) else {
        return Ok(None);
    };

    let sign = if refs == minus {
        -1.0
    } else if refs == plus {
        1.0
    } else {
        bail!(
            "The reference for the signature was not provided in the expected form: {refs} (expected {minus}/{plus} for -/+)"
        );
    };

    let long_abs = deg.to_f64() + min.to_f64() / 60.0 + sec.to_f64() / 3600.0;

    Ok(Some(long_abs * sign))
}

#[cfg(test)]
mod tests {
    use exif::{Field, experimental::Writer};

    use super::*;

    fn ascii(tag: Tag, value: &str) -> Field {
        Field {
            tag,
            ifd_num: In::PRIMARY,
            value: Value::Ascii(vec![value.as_bytes().to_vec()]),
        }
    }

    fn rational(tag: Tag, num: u32, denom: u32) -> Field {
        Field {
            tag,
            ifd_num: In::PRIMARY,
            value: Value::Rational(vec![exif::Rational { num, denom }]),
        }
    }

    /// The fields as a TIFF, which is what EXIF is.
    fn image_with(fields: &[Field]) -> Vec<u8> {
        let mut writer = Writer::new();
        fields.iter().for_each(|field| writer.push_field(field));

        let mut bytes = Cursor::new(Vec::new());
        writer.write(&mut bytes, false).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn image_without_exif_has_no_information() {
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(1, 1)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();

        let ExifPayload { props, shot_time } = read_exif(png.get_ref());

        assert!(shot_time.is_none());
        assert!(props.machine.is_none());
        assert!(props.lens.is_none());
        assert!(props.f_number.is_none());
        assert!(props.orientation.is_none());
    }

    #[test]
    fn missing_fields_do_not_affect_the_others() {
        let ExifPayload { props, shot_time } = read_exif(&image_with(&[
            ascii(Tag::Model, "X-T4"),
            rational(Tag::FocalLength, 35, 1),
        ]));

        assert_eq!(props.machine.as_deref(), Some("X-T4"));
        assert_eq!(props.focal, Some(35.0));
        assert!(props.f_number.is_none());
        assert!(props.shutter_speed.is_none());
        assert!(shot_time.is_none());
    }

    #[test]
    fn malformed_values_are_treated_as_missing() {
        let ExifPayload { props, shot_time } = read_exif(&image_with(&[
            ascii(Tag::Model, "X-T4"),
            ascii(Tag::DateTime, "0000:00:00 00:00:00"),
            rational(Tag::FNumber, 0, 0),
            rational(Tag::ExposureTime, 0, 0),
        ]));

        assert_eq!(props.machine.as_deref(), Some("X-T4"));
        assert!(shot_time.is_none());
        assert!(props.f_number.is_none());
        assert!(props.shutter_speed.is_none());
    }

    #[test]
    fn shot_time_uses_the_written_offset() {
        let payload = read_exif(&image_with(&[
            ascii(Tag::DateTime, "2026:12:22 12:00:00"),
            ascii(Tag::OffsetTime, "+01:00"),
        ]));

        assert_eq!(
            payload.shot_time.unwrap().to_rfc3339(),
            "2026-12-22T12:00:00+01:00"
        );
    }

    #[test]
    fn shot_time_falls_back_to_the_original_time_and_the_default_offset() {
        let payload = read_exif(&image_with(&[ascii(
            Tag::DateTimeOriginal,
            "2026:12:22 12:00:00",
        )]));

        assert_eq!(
            payload.shot_time.unwrap().to_rfc3339(),
            "2026-12-22T12:00:00+09:00"
        );
    }
}
