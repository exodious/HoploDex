use std::borrow::Cow;
use std::io::{Cursor, Write};

use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageError, ImageReader, Limits};
use rusqlite::Row;
use serde::Serialize;

use crate::commands::CommandError;
use crate::models::record::RecordRef;

/// Small cached thumbnail dimension (001 research.md §4: "~200px JPEG") — list/
/// tile browse views read only this, never the full-resolution original,
/// so browse performance is independent of photo file size (Principle IV).
const THUMBNAIL_MAX_DIMENSION: u32 = 200;

/// The largest stored thumbnail HoploDex reads. Its own are 200 px JPEGs of a
/// few KiB; one in a database from elsewhere could be as long as a value may
/// be, and every browse tile that shows it asks for it (code scanning alert
/// untrusted-images/cwe-770/src-tauri/src/commands/photos.rs#get_photo_thumbnail).
/// [`PhotoSummary::COLUMNS`] repeats it.
pub const MAX_THUMBNAIL_BYTES: u64 = 1024 * 1024;

/// The type a photo's first bytes show, JPEG or PNG; its name and the type
/// it was sent with don't decide it, and anything else is refused before it is
/// read on or decoded (001 FR-007, amended 2026-11-04).
pub fn photo_type(name: &str, head: &[u8]) -> Result<&'static str, CommandError> {
    if head.starts_with(b"\xFF\xD8\xFF") {
        Ok("image/jpeg")
    } else if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Ok("image/png")
    } else {
        Err(CommandError::new("VALIDATION_ERROR", format!("{name} isn't a JPEG or PNG photo.")))
    }
}

/// The most pixels a photo may have on a side: zune-jpeg's own default, which
/// `image` would otherwise lift (code scanning alert
/// untrusted-images/cwe-789/src-tauri/src/models/photo.rs#generate_thumbnail).
const MAX_PHOTO_SIDE: u32 = 16_384;

/// The most pixels a photo may have to be added or shown: the 512 MiB
/// `image` decodes within, at the 4 bytes a pixel the web view holds a
/// decoded photo in. A photo's header says how many it has, and the record
/// page, the photo viewer and the slideshow read that before the web view
/// decodes anything ([`check_shown`]).
pub const MAX_PHOTO_PIXELS: u64 = 512 * 1024 * 1024 / 4;

/// The most pixels a JPEG zune-jpeg might decode through coefficient planes
/// may have. It keeps one `i16` per pixel and component for a progressive or
/// multi-scan JPEG before it decodes, outside `image`'s 512 MiB budget, so
/// four components at this size fill the same budget again (the same alert).
/// A larger JPEG is decoded from [`baseline_copy`], or refused.
const MAX_PLANAR_JPEG_PIXELS: u64 = 64 * 1024 * 1024;

/// The most scans a JPEG may have to be decoded (the owner's decision,
/// 2026-12-09). Real ones have one, or about ten when progressive; each can
/// cost a pass, and zune-jpeg caps them for a progressive one only.
pub(crate) const MAX_JPEG_SCANS: usize = 100;

/// A decoded photo as the file holds it, how its camera data says to turn it,
/// and its colour profile.
pub struct Picture {
    pub image: DynamicImage,
    pub orientation: Orientation,
    pub icc: Option<Vec<u8>>,
}

impl Picture {
    /// A small JPEG capped at `THUMBNAIL_MAX_DIMENSION` on its longest side,
    /// upright (040 FR-021), generated once at insert time (001 research.md §4)
    /// rather than on every browse render.
    pub fn thumbnail(&self) -> Result<Vec<u8>, CommandError> {
        let mut thumbnail = self.image.thumbnail(THUMBNAIL_MAX_DIMENSION, THUMBNAIL_MAX_DIMENSION);
        thumbnail.apply_orientation(self.orientation);
        let mut bytes = Vec::new();
        JpegEncoder::new_with_quality(&mut bytes, 80)
            .encode_image(&thumbnail)
            .map_err(|_| CommandError::new("INTERNAL_ERROR", "Failed to generate a thumbnail."))?;
        Ok(bytes)
    }
}

/// [`Picture::thumbnail`] of `original_bytes`.
pub fn generate_thumbnail(name: &str, original_bytes: &[u8]) -> Result<Vec<u8>, CommandError> {
    decode_picture(name, original_bytes)?.thumbnail()
}

/// The chunks of a PNG before its picture data, as `(type, data)`.
fn png_head_chunks(png: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    let mut at = 8_usize;
    std::iter::from_fn(move || {
        let head = png.get(at..at.checked_add(8)?)?;
        let length = u32::from_be_bytes(head[..4].try_into().ok()?) as usize;
        let kind: [u8; 4] = head[4..].try_into().ok()?;
        let data = png.get(at + 8..(at + 8).checked_add(length)?)?;
        at += 12 + length;
        (&kind != b"IDAT").then_some((kind, data))
    })
}

/// How a stored photo must be turned before the web view shows it: only a
/// still PNG whose rotation tag says so (issue #449). WebKitGTK ignores a
/// PNG's tag; a JPEG's, every web view applies.
pub fn display_turn(stored: &[u8]) -> Option<Orientation> {
    if !stored.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let mut turn = None;
    for (kind, data) in png_head_chunks(stored) {
        match &kind {
            b"acTL" => return None,
            b"eXIf" => turn = Orientation::from_exif_chunk(data),
            _ => {}
        }
    }
    turn.filter(|turn| *turn != Orientation::NoTransforms)
}

/// Rows of the display copy made between two looks at whether to go on.
const BAND_ROWS: usize = 64;

/// A PNG of `stored` turned as `turn` says, with no rotation tag: the same
/// pixels, depth and transparency, and the chunks that say how to read its
/// colors. `None` when it can't be decoded or written, or `keep_going` says to
/// stop. Written a band of rows at a time, so only the decoded picture and the
/// file being written are held.
pub fn turned_png(
    stored: &[u8],
    turn: Orientation,
    keep_going: &dyn Fn() -> bool,
) -> Option<Vec<u8>> {
    let image = decode_picture("photo", stored).ok()?.image;
    if !keep_going() {
        return None;
    }
    let (width, height) = (image.width() as usize, image.height() as usize);
    let color = image.color();
    let (channels, pixel) = (color.channel_count(), usize::from(color.bytes_per_pixel()));
    let deep = pixel / usize::from(channels) == 2;
    // Where the copy's pixel (x, y) is in the picture: origin + x*dx + y*dy.
    let (w, h) = (width as isize, height as isize);
    let (origin, dx, dy) = match turn.to_exif() {
        2 => (w - 1, -1, w),
        3 => (w * h - 1, -1, -w),
        4 => ((h - 1) * w, 1, -w),
        5 => (0, w, 1),
        6 => ((h - 1) * w, -w, 1),
        7 => (w * h - 1, -w, -1),
        8 => (w - 1, w, -1),
        _ => return None,
    };
    let (out_width, out_height) =
        if turn.to_exif() >= 5 { (height, width) } else { (width, height) };
    let row = out_width * pixel;
    let source = image.as_bytes();

    // Room for a file that doesn't compress at all, so it never grows by
    // doubling; memory not written to isn't used.
    let mut file =
        Vec::with_capacity(row * out_height + row * out_height / 1000 + out_height + 65536);
    let mut encoder = png::Encoder::new(&mut file, out_width as u32, out_height as u32);
    encoder.set_color(match channels {
        1 => png::ColorType::Grayscale,
        2 => png::ColorType::GrayscaleAlpha,
        3 => png::ColorType::Rgb,
        _ => png::ColorType::Rgba,
    });
    encoder.set_depth(if deep { png::BitDepth::Sixteen } else { png::BitDepth::Eight });
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().ok()?;
    for (kind, data) in png_head_chunks(stored) {
        let copied = match &kind {
            b"iCCP" | b"sRGB" | b"gAMA" | b"cHRM" | b"cICP" | b"mDCV" | b"cLLI" => true,
            // One byte a channel, so it may no longer fit.
            b"sBIT" => data.len() == usize::from(channels),
            _ => false,
        };
        if copied {
            writer.write_chunk(png::chunk::ChunkType(kind), data).ok()?;
        }
    }
    let mut stream = writer.stream_writer_with_size(1 << 20).ok()?;
    let mut band = vec![0; row * BAND_ROWS.min(out_height)];
    for top in (0..out_height).step_by(BAND_ROWS) {
        if !keep_going() {
            return None;
        }
        let rows = BAND_ROWS.min(out_height - top);
        let band = &mut band[..row * rows];
        // Down each column first: the picture's pixels are then read in order
        // when the copy is turned a quarter.
        for x in 0..out_width {
            for y in 0..rows {
                let from = (origin + x as isize * dx + (top + y) as isize * dy) as usize * pixel;
                let to = y * row + x * pixel;
                band[to..to + pixel].copy_from_slice(&source[from..from + pixel]);
            }
        }
        if deep && cfg!(target_endian = "little") {
            // PNG holds 16-bit samples big end first.
            band.as_chunks_mut::<2>().0.iter_mut().for_each(|sample| sample.swap(0, 1));
        }
        stream.write_all(band).ok()?;
    }
    stream.finish().ok()?;
    writer.finish().ok()?;
    Some(file)
}

/// Decodes `original_bytes` within HoploDex's limits. `name` names the photo in
/// a refusal, as `photo_type`'s does.
pub fn decode_picture(name: &str, original_bytes: &[u8]) -> Result<Picture, CommandError> {
    let reader = |bytes| {
        ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|_| CommandError::new("VALIDATION_ERROR", "Could not read the image file."))
    };
    let too_large = || {
        CommandError::new(
            "VALIDATION_ERROR",
            format!("{name} has more pixels than HoploDex reads."),
        )
    };
    let undecodable = || CommandError::new("VALIDATION_ERROR", "Could not decode the image file.");
    let decode_failed = |err: ImageError| match err {
        ImageError::Limits(_) => too_large(),
        _ => undecodable(),
    };
    let jpeg = original_bytes.starts_with(b"\xFF\xD8\xFF");
    // What zune-jpeg reads. The checks of the frame and the segments read the
    // original, which is what the page is shown.
    let readable: Cow<[u8]> =
        if jpeg { without_extended_xmp(original_bytes) } else { original_bytes.into() };
    let mut bytes = &*readable;
    let copy;
    // The header alone, as zune-jpeg itself reads a JPEG's: its decode reads
    // the same frame.
    let ((width, height), icc, orientation) = {
        let mut header = reader(bytes)?.into_decoder().map_err(decode_failed)?;
        (
            header.dimensions(),
            header.icc_profile().ok().flatten(),
            // Unreadable camera data leaves the picture as it is.
            header.orientation().unwrap_or(Orientation::NoTransforms),
        )
    };
    // A JPEG is refused unless the frame zune-jpeg reads is the one a strict
    // walk of its segments finds, which is also the one the page's decoder
    // reads, so the limits below judge the frame that is shown.
    if jpeg && jpeg_frame(original_bytes) != Some((width, height)) {
        return Err(undecodable());
    }
    let pixels = u64::from(width) * u64::from(height);
    if pixels > MAX_PHOTO_PIXELS {
        return Err(too_large());
    }
    if jpeg && pixels > MAX_PLANAR_JPEG_PIXELS {
        copy = baseline_copy(original_bytes).ok_or_else(too_large)?;
        bytes = &copy;
    }
    // The photo's own, and what is decoded: either may differ from the other.
    if jpeg && scan_count(original_bytes).max(scan_count(bytes)) > MAX_JPEG_SCANS {
        return Err(undecodable());
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_PHOTO_SIDE);
    limits.max_image_height = Some(MAX_PHOTO_SIDE);
    let mut reader = reader(bytes)?;
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder().map_err(decode_failed)?;
    // As `ImageReader::decode` does: the picture's own buffer counts toward the
    // limit.
    limits.reserve(decoder.total_bytes()).map_err(decode_failed)?;
    decoder.set_limits(limits).map_err(decode_failed)?;
    let image = DynamicImage::from_decoder(decoder).map_err(decode_failed)?;
    Ok(Picture { image, orientation, icc })
}

/// `file` (a JPEG, or a TIFF that may hold JPEG strips) with the name of every
/// Extended XMP segment spoiled, so that zune-jpeg skips them: 0.5 goes back
/// over all it has kept after each marker, which a file full of them makes take
/// minutes. No picture of it needs them, and what is stored is never this copy.
/// A byte of the copy can differ where the name is no segment's, so a check of
/// the file's structure reads the original.
pub(crate) fn without_extended_xmp(file: &[u8]) -> Cow<'_, [u8]> {
    const NAME: &[u8] = b"http://ns.adobe.com/xmp/extension/\0";
    let mut copy = Cow::Borrowed(file);
    let mut at = 0;
    while let Some(found) = file[at..].windows(NAME.len()).position(|w| w == NAME) {
        at += found;
        copy.to_mut()[at] = 0;
        at += NAME.len();
    }
    copy
}

/// How many scans zune-jpeg may find in `jpeg`: every `FF DA` up to the end of
/// its picture, so that none it decodes is missed. What follows that end (a
/// motion photo's video, a second picture) is not counted. A segment zune-jpeg
/// might not pass over as this does leaves the whole file counted.
pub(crate) fn scan_count(jpeg: &[u8]) -> usize {
    let (mut at, mut end) = (2, jpeg.len());
    // Whether a scan has begun, and whether this is its data.
    let (mut scanned, mut in_scan) = (false, false);
    while let Some(found) = jpeg.get(at..).and_then(|rest| rest.iter().position(|&b| b == 0xFF)) {
        at += found;
        let Some(&marker) = jpeg.get(at + 1) else { break };
        match marker {
            // A fill byte, then a data byte that is no marker.
            0xFF => at += 1,
            0x00 => at += 2,
            0xD0..=0xD7 if in_scan => at += 2,
            0xD9 if scanned => {
                end = at;
                break;
            }
            _ => {
                // zune-jpeg passes over these by their length wherever they
                // are, and over any other before the first scan.
                let sized = matches!(marker, 0xC4 | 0xDA | 0xDB | 0xDD | 0xE0..=0xEF | 0xFE);
                let length =
                    jpeg.get(at + 2..at + 4).map_or(0, |l| u16::from_be_bytes([l[0], l[1]]));
                // It reads an APP0 of length 6 one byte past its end.
                if (scanned && !sized) || (marker == 0xE0 && length == 6) {
                    break;
                }
                in_scan = marker == 0xDA;
                scanned |= in_scan;
                at += 2 + usize::from(length);
            }
        }
    }
    jpeg[..end].windows(2).filter(|pair| *pair == [0xFF, 0xDA]).count()
}

/// Refuses a stored photo whose header says it has more than
/// [`MAX_PHOTO_PIXELS`], or that can't be read, so that the page is never
/// handed one over the limit. Read from the header alone; nothing is decoded,
/// and a JPEG's size is the one [`jpeg_frame`] finds.
pub fn check_shown(original: &[u8]) -> Result<(), CommandError> {
    let dimensions = if original.starts_with(b"\xFF\xD8\xFF") {
        jpeg_frame(original)
    } else {
        ImageReader::new(Cursor::new(original))
            .with_guessed_format()
            .ok()
            .and_then(|reader| reader.into_dimensions().ok())
    };
    match dimensions {
        Some((width, height)) if u64::from(width) * u64::from(height) <= MAX_PHOTO_PIXELS => Ok(()),
        _ => Err(CommandError::photo_too_many_pixels(MAX_PHOTO_PIXELS)),
    }
}

/// A JPEG's size, `(width, height)`, from its first frame marker (SOF0 to
/// SOF15, less DHT, JPG and DAC), found as a decoder finds it: each segment
/// is passed over by the length it states, so what a comment or an APPn
/// segment holds is never read as a marker. `None` for a JPEG that reaches
/// its scan, its end or anything but a marker before a frame, or whose frame
/// is cut short or says a side of 0.
fn jpeg_frame(jpeg: &[u8]) -> Option<(u32, u32)> {
    if !jpeg.starts_with(b"\xFF\xD8") {
        return None;
    }
    let mut at = 2;
    loop {
        if *jpeg.get(at)? != 0xFF {
            return None;
        }
        // Any run of 0xFF fill bytes may come before a marker's code.
        while *jpeg.get(at + 1)? == 0xFF {
            at += 1;
        }
        let marker = jpeg[at + 1];
        at += 2;
        match marker {
            0x00 | 0xD8 | 0xD9 | 0xDA => return None,
            // Markers with no length: TEM and RST0 to RST7.
            0x01 | 0xD0..=0xD7 => continue,
            _ => {}
        }
        let length = usize::from(u16::from_be_bytes([*jpeg.get(at)?, *jpeg.get(at + 1)?]));
        if length < 2 {
            return None;
        }
        let body = jpeg.get(at + 2..at + length)?;
        if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
            // Precision (1 byte), height, width (2 bytes each), then components.
            let &[_, h1, h2, w1, w2, ..] = body else { return None };
            let (height, width) = (u16::from_be_bytes([h1, h2]), u16::from_be_bytes([w1, w2]));
            return (width > 0 && height > 0).then_some((width.into(), height.into()));
        }
        at += length;
    }
}

/// A copy of `jpeg` that zune-jpeg 0.5 decodes without coefficient planes,
/// or `None`. It holds only what decoding needs, each segment exactly as
/// long as it says: the tables (DQT, DHT, DRI), Adobe's 14-byte APP14, one
/// baseline or extended sequential frame (SOF0, SOF1), and a first scan
/// holding every component (its `mcu.rs`, `all_components_in_first_scan`),
/// then the rest of the file as it is. The other APPn and COM segments are
/// left out: zune-jpeg reads some of them its own way (an APP0 of length 6
/// runs into the next segment), and a marker hidden where it lands would be
/// one this walk never saw. Anything else, fill bytes included, is `None`.
fn baseline_copy(jpeg: &[u8]) -> Option<Vec<u8>> {
    let mut copy = jpeg.get(..2)?.to_vec();
    let mut at = 2;
    let mut components = None;
    loop {
        let &[0xFF, marker, high, low] = jpeg.get(at..at + 4)? else { return None };
        let end = at + 2 + usize::from(u16::from_be_bytes([high, low]));
        let body = jpeg.get(at + 4..end)?;
        let keep = match marker {
            0xDB => tables_fill(body, |head, _| match head >> 4 {
                0 => Some(64),
                1 => Some(128),
                _ => None,
            }),
            0xC4 => tables_fill(body, |_, rest| {
                let counts = rest.get(..16)?;
                Some(16 + counts.iter().map(|&n| usize::from(n)).sum::<usize>())
            }),
            0xDD => body.len() == 2,
            0xEE => body.len() == 12 && body.starts_with(b"Adobe"),
            0xC0 | 0xC1 if components.is_none() => {
                components = body.get(5).copied();
                components.is_some_and(|n| n > 0 && body.len() == 6 + 3 * usize::from(n))
            }
            0xDA => {
                let scan = body.first().copied();
                let whole = body.len() == 4 + 2 * usize::from(scan?);
                return (whole && components.is_some() && scan == components).then(|| {
                    copy.extend_from_slice(&jpeg[at..]);
                    copy
                });
            }
            0xE0..=0xEF | 0xFE => {
                at = end;
                continue;
            }
            _ => return None,
        };
        if !keep {
            return None;
        }
        copy.extend_from_slice(&jpeg[at..end]);
        at = end;
    }
}

/// Whether `body` is a run of tables, each one byte of `head` and then the
/// `size(head, rest)` bytes that follow it, with nothing left over.
fn tables_fill(mut body: &[u8], size: impl Fn(u8, &[u8]) -> Option<usize>) -> bool {
    while let Some((&head, rest)) = body.split_first() {
        match size(head, rest).and_then(|n| rest.get(n..)) {
            Some(after) => body = after,
            None => return false,
        }
    }
    true
}

/// Full `Photo` row, including `original_bytes` — used internally for
/// export (001 FR-018) and thumbnail regeneration, never serialized directly to
/// the frontend (see `PhotoSummary`, which omits the potentially large
/// original bytes).
#[derive(Debug, Clone)]
pub struct Photo {
    pub id: i64,
    pub owner: RecordRef,
    pub original_bytes: Vec<u8>,
    pub original_filename: String,
    pub mime_type: String,
    pub thumbnail_bytes: Vec<u8>,
    pub sort_order: i64,
    pub created_at: String,
}

impl Photo {
    pub fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            owner: RecordRef::from_owner_row(row)?,
            original_bytes: row.get("original_bytes")?,
            original_filename: row.get("original_filename")?,
            mime_type: row.get("mime_type")?,
            thumbnail_bytes: row.get("thumbnail_bytes")?,
            sort_order: row.get("sort_order")?,
            created_at: row.get("created_at")?,
        })
    }
}

/// A photo and whose it is, and nothing else of it: how the slideshow learns
/// which photos there are (030 research.md §2).
#[derive(Debug, Clone, Serialize)]
pub struct PhotoRef {
    pub id: i64,
    pub owner: RecordRef,
}

/// The frontend-facing DTO for a photo — omits `original_bytes` (only ever
/// needed server-side for export) to keep `list_photos`/`add_photo`
/// payloads small.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoSummary {
    pub id: i64,
    pub owner: RecordRef,
    pub original_filename: String,
    pub mime_type: String,
    pub thumbnail_bytes: Vec<u8>,
    pub sort_order: i64,
    pub created_at: String,
}

impl PhotoSummary {
    /// The columns [`PhotoSummary::from_row`] reads: every one but the
    /// original, so a list or a thumbnail never reads it, and a photo larger
    /// than any connection reads (one stored before 001 FR-007's limit,
    /// amended 2026-11-21) still lists. A thumbnail over
    /// [`MAX_THUMBNAIL_BYTES`], or one that isn't a BLOB, reads as empty,
    /// unread: SQLite has a BLOB's type and length without its bytes.
    pub const COLUMNS: &str = "id, firearm_id, accessory_id, original_filename, mime_type, \
        CASE WHEN typeof(thumbnail_bytes) <> 'blob' THEN X'' \
        WHEN length(thumbnail_bytes) <= 1048576 THEN thumbnail_bytes ELSE X'' END AS thumbnail_bytes, \
        sort_order, created_at";

    pub fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            owner: RecordRef::from_owner_row(row)?,
            original_filename: row.get("original_filename")?,
            mime_type: row.get("mime_type")?,
            thumbnail_bytes: row.get("thumbnail_bytes")?,
            sort_order: row.get("sort_order")?,
            created_at: row.get("created_at")?,
        })
    }
}

impl From<Photo> for PhotoSummary {
    fn from(photo: Photo) -> Self {
        Self {
            id: photo.id,
            owner: photo.owner,
            original_filename: photo.original_filename,
            mime_type: photo.mime_type,
            thumbnail_bytes: photo.thumbnail_bytes,
            sort_order: photo.sort_order,
            created_at: photo.created_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::baseline_copy;

    const SOI: [u8; 2] = [0xFF, 0xD8];
    /// An APP0 of length 6, which zune-jpeg 0.5 reads one byte past.
    const APP0: [u8; 8] = [0xFF, 0xE0, 0x00, 0x06, b'J', b'F', b'I', b'F'];
    /// A COM whose body is a scan of one component, as one hides a marker.
    const HIDDEN_SCAN: [u8; 14] =
        [0xFF, 0xFE, 0x00, 0x0C, 0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00];
    /// A DHT of one table with one 1-bit code.
    const DHT: [u8; 22] =
        [0xFF, 0xC4, 0x00, 0x14, 0x00, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x05];

    fn frame(marker: u8) -> Vec<u8> {
        vec![0xFF, marker, 0x00, 0x11, 8, 0, 16, 0, 16, 3, 1, 0x11, 0, 2, 0x11, 0, 3, 0x11, 0]
    }

    fn scan(components: u8) -> Vec<u8> {
        let mut scan = vec![0xFF, 0xDA, 0x00, 6 + 2 * components, components];
        for component in 1..=components {
            scan.extend([component, 0]);
        }
        scan.extend([0, 0x3F, 0, 0x12, 0x34, 0xFF, 0xD9]);
        scan
    }

    fn jpeg(parts: &[&[u8]]) -> Vec<u8> {
        parts.concat()
    }

    #[test]
    fn a_single_scan_baseline_jpeg_is_copied_with_only_what_decoding_needs() {
        let (sof, sos) = (frame(0xC0), scan(3));
        let copy = baseline_copy(&jpeg(&[&SOI, &APP0, &HIDDEN_SCAN, &DHT, &sof, &sos]));
        assert_eq!(copy, Some(jpeg(&[&SOI, &DHT, &sof, &sos])), "the APP0 and COM are left out");
        assert!(baseline_copy(&jpeg(&[&SOI, &frame(0xC1), &sos])).is_some());
    }

    #[test]
    fn anything_else_has_no_copy() {
        let (sof, sos) = (frame(0xC0), scan(3));
        let none =
            |parts: &[&[u8]], why: &str| assert_eq!(baseline_copy(&jpeg(parts)), None, "{why}");
        none(&[&SOI, &frame(0xC2), &sos], "progressive");
        none(&[&SOI, &frame(0xCA), &sos], "arithmetic progressive");
        none(&[&SOI, &sof, &scan(1)], "a first scan of one component");
        none(&[&SOI, &sof, &sof, &sos], "a second frame");
        none(&[&SOI, &[0xFF, 0x00], &sof, &sos], "a stuffed FF 00 before a marker");
        none(&[&SOI, &[0xFF], &sof, &sos], "a fill byte");
        none(&[&SOI, &[0xFF, 0xD0], &sof, &sos], "a marker without a length");
        none(&[&SOI, &[0x00], &sof, &sos], "a byte between segments");
        none(&[&SOI, &sof], "no scan");
        let mut long = DHT.to_vec();
        long[3] += 1;
        long.push(0);
        none(&[&SOI, &long, &sof, &sos], "a DHT longer than its table");
        none(&[&SOI, &[0xFF, 0xDB, 0x00, 0x03, 0x20], &sof, &sos], "a DQT of an unknown precision");
        none(
            &[&SOI, &[0xFF, 0xEE, 0x00, 0x06, b'A', b'd', b'o', b'b'], &sof, &sos],
            "a short APP14",
        );
    }
}
