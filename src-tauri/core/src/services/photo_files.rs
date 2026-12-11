//! What of a picked photo is stored (040 FR-009 to FR-020). The file's own
//! JPEG segments or PNG chunks are walked, and bytes are cut or overwritten
//! where they sit, so no picture is re-compressed (040 research.md §3 to §6).
//! Only a smaller copy is encoded anew (040 research.md §7).
//!
//! The bytes are untrusted: every read is a checked slice, an offset is
//! followed only inside its own segment, and what location is announced but
//! can't be followed refuses the photo (040 research.md §10).

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Write};
use std::ops::Range;

use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, ImageEncoder, imageops::FilterType};
use quick_xml::events::Event;
use quick_xml::name::{QName, ResolveResult};
use quick_xml::reader::NsReader;

use crate::models::database::PhotoDetails;
use crate::models::photo::Picture;

/// A photo whose location or details can't be removed safely (040 FR-020).
#[derive(Debug)]
pub struct Unremovable;

type Result<T, E = Unremovable> = std::result::Result<T, E>;

/// The longest side of a smaller copy, and of a photo stored as it is under
/// "Smaller copies" (040 FR-012, FR-013).
pub const MAX_COPY_SIDE: u32 = 3200;

/// The largest still stored as it is under "Smaller copies": 1.5 MiB.
pub const MAX_COPY_BYTES: usize = 1_572_864;

const COPY_QUALITY: u8 = 85;

/// What one PNG's compressed text may inflate to, all of it together. A block
/// past that is taken to hold location, and a copy doesn't carry it
/// (040 FR-023).
const MAX_INFLATED: usize = 1_048_576;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const EXIF: &[u8] = b"Exif\0\0";
const XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const EXTENDED_XMP: &[u8] = b"http://ns.adobe.com/xmp/extension/\0";
/// The GUID, the whole length and this part's offset, before its bytes.
const EXTENDED_HEADER: usize = 32 + 4 + 4;
const PHOTOSHOP: &[u8] = b"Photoshop 3.0\0";
const XMP_KEYWORD: &[u8] = b"XML:com.adobe.xmp";

/// What would be stored of a picked file.
pub struct Still {
    pub bytes: Vec<u8>,
    /// The picture's length as picked, without any video: what 1.5 MiB is
    /// measured on (040 FR-012).
    pub picked_len: usize,
}

/// `file`, a JPEG or a PNG that has decoded, without anything appended to it
/// but its own further still pictures, and with its details as `details` says.
pub fn still(file: &[u8], details: PhotoDetails) -> Result<Still> {
    if file.starts_with(PNG_SIGNATURE) {
        png_still(file, details)
    } else {
        jpeg_still(file, details)
    }
}

fn all_zero(bytes: &[u8]) -> bool {
    bytes.iter().all(|&b| b == 0)
}

fn be16(bytes: &[u8], at: usize) -> Option<usize> {
    let b = bytes.get(at..at.checked_add(2)?)?;
    Some(usize::from(u16::from_be_bytes([b[0], b[1]])))
}

fn be32(bytes: &[u8], at: usize) -> Option<usize> {
    let b = bytes.get(at..at.checked_add(4)?)?;
    usize::try_from(u32::from_be_bytes([b[0], b[1], b[2], b[3]])).ok()
}

fn contains(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|w| w == needle)
}

/// Whether text that can't be walked speaks of a location. NULs are left out,
/// so that UTF-16 and UTF-32 are read too.
fn mentions_location(text: &[u8]) -> bool {
    let plain: Vec<u8> = text.iter().filter(|&&b| b != 0).map(|b| b.to_ascii_lowercase()).collect();
    [b"gps".as_slice(), b"city", b"state", b"country", b"location"]
        .iter()
        .any(|word| contains(&plain, word))
}

// ---------------------------------------------------------------------------
// JPEG
// ---------------------------------------------------------------------------

/// One marker segment: from its `FF` to its end, a scan's data included.
struct Segment {
    marker: u8,
    range: Range<usize>,
}

impl Segment {
    /// Its payload, after the marker and the length.
    fn body(&self) -> Range<usize> {
        (self.range.start + 4).min(self.range.end)..self.range.end
    }
}

/// The segments of the picture `jpeg` starts with, and where it ends: after
/// its end marker, or with the file when it has none. Bytes between segments
/// are passed over, as decoders do.
fn jpeg_walk(jpeg: &[u8]) -> (Vec<Segment>, usize) {
    let len = jpeg.len();
    let mut segments = Vec::new();
    let mut at = 2.min(len);
    while let Some(found) = jpeg[at..].iter().position(|&b| b == 0xFF) {
        let mut code = at + found + 1;
        while jpeg.get(code) == Some(&0xFF) {
            code += 1;
        }
        let Some(&marker) = jpeg.get(code) else { break };
        let start = code - 1;
        match marker {
            0xD9 => {
                segments.push(Segment { marker, range: start..code + 1 });
                return (segments, code + 1);
            }
            0x00 | 0x01 | 0xD0..=0xD8 => {
                at = code + 1;
                continue;
            }
            _ => {}
        }
        let length = be16(jpeg, code + 1).unwrap_or(0).max(2);
        let mut end = (code + 1 + length).min(len);
        if marker == 0xDA {
            // The scan's data runs to the next marker that is not a restart.
            loop {
                let Some(next) = jpeg[end..].iter().position(|&b| b == 0xFF) else {
                    end = len;
                    break;
                };
                end += next;
                match jpeg.get(end + 1) {
                    Some(0x00 | 0xD0..=0xD7) => end += 2,
                    Some(0xFF) => end += 1,
                    Some(_) => break,
                    None => {
                        end = len;
                        break;
                    }
                }
            }
        }
        segments.push(Segment { marker, range: start..end });
        at = end;
    }
    (segments, len)
}

/// A further still picture the file lists, and where its index entry is.
struct MpEntry {
    /// The entry's 16 bytes, in the file.
    at: usize,
    start: usize,
    size: usize,
    big: bool,
}

/// The pictures after the first that a multi-picture segment (CIPA DC-007)
/// lists. Its offsets count from its own TIFF header, which is returned too.
fn mp_entries(file: &[u8], segments: &[Segment]) -> Option<(usize, Vec<MpEntry>)> {
    let segment =
        segments.iter().find(|s| s.marker == 0xE2 && file[s.body()].starts_with(b"MPF\0"))?;
    let base = segment.body().start + 4;
    let tiff = file.get(base..segment.range.end)?;
    let order = Order::of(tiff)?;
    let ifd = order.u32(tiff, 4)?;
    let mut entries = Vec::new();
    for index in 0..order.u16(tiff, ifd)?.min(64) {
        let field = ifd + 2 + index * 12;
        if order.u16(tiff, field)? != 0xB002 {
            continue;
        }
        let table = order.u32(tiff, field + 8)?;
        let count = order.u32(tiff, field + 4)? / 16;
        for picture in 1..count.min(32) {
            let at = table + picture * 16;
            let size = order.u32(tiff, at + 4)?;
            let offset = order.u32(tiff, at + 8)?;
            entries.push(MpEntry {
                at: base + at,
                start: base.checked_add(offset)?,
                size,
                big: order.big,
            });
        }
        break;
    }
    Some((base, entries))
}

/// Where the further stills lie: those the multi-picture index or the XMP
/// container directory lists, by start, each with its own picture's length.
/// Nothing else after the first picture is a still (040 research.md §6).
fn further_stills(file: &[u8], segments: &[Segment], end: usize) -> BTreeMap<usize, usize> {
    let mut starts: Vec<usize> = Vec::new();
    if let Some((_, entries)) = mp_entries(file, segments) {
        starts.extend(entries.iter().map(|e| e.start));
    }
    for segment in segments.iter().filter(|s| s.marker == 0xE1) {
        let Some(packet) = file[segment.body()].strip_prefix(XMP) else { continue };
        let Some(found) = walk_xmp(packet) else { continue };
        let Some(first) = found.items.first() else { continue };
        let mut at = end.saturating_add(first.padding);
        for item in &found.items[1..] {
            if item.mime.starts_with("image/") {
                starts.push(at);
            }
            at = at.saturating_add(item.length).saturating_add(item.padding);
        }
    }
    starts.sort_unstable();
    let mut stills = BTreeMap::new();
    let mut after = end;
    for start in starts {
        if start < after || !file.get(start..).is_some_and(|s| s.starts_with(b"\xFF\xD8\xFF")) {
            continue;
        }
        let length = jpeg_walk(&file[start..]).1;
        stills.insert(start, length);
        after = start + length;
    }
    stills
}

fn jpeg_still(file: &[u8], details: PhotoDetails) -> Result<Still> {
    let (segments, end) = jpeg_walk(file);
    let stills = further_stills(file, &segments, end);

    // The picked pictures, nothing between them but zeros.
    let mut bytes = file[..end].to_vec();
    let mut starts = BTreeMap::new();
    let mut after = end;
    for (&start, &length) in &stills {
        if all_zero(&file[after..start]) {
            bytes.extend_from_slice(&file[after..start]);
        }
        starts.insert(start, bytes.len());
        bytes.extend_from_slice(&file[start..start + length]);
        after = start + length;
    }
    if all_zero(&file[after..]) {
        bytes.extend_from_slice(&file[after..]);
    }
    let picked_len = bytes.len();

    if details == PhotoDetails::Remove {
        return Ok(Still { bytes: jpeg_without_details(file, &segments), picked_len });
    }

    jpeg_blank(&mut bytes[..end], details)?;
    for (start, &new) in &starts {
        let length = stills[start];
        jpeg_blank(&mut bytes[new..new + length], details)?;
    }

    // The index, rewritten only where what it says is no longer so.
    if bytes.len() < file.len()
        && let Some((base, entries)) = mp_entries(file, &segments)
    {
        for entry in entries {
            let (offset, size) = match starts.get(&entry.start) {
                Some(&new) => {
                    let length = stills[&entry.start];
                    let kept = entry.size <= length
                        || file
                            .get(entry.start + length..entry.start.saturating_add(entry.size))
                            .is_some_and(all_zero);
                    (new - base, if kept { entry.size } else { length })
                }
                None => (0, 0),
            };
            let word = |n: usize| {
                let n = u32::try_from(n).unwrap_or(0);
                if entry.big { n.to_be_bytes() } else { n.to_le_bytes() }
            };
            if let Some(slot) = bytes.get_mut(entry.at + 4..entry.at + 12) {
                slot[..4].copy_from_slice(&word(size));
                slot[4..].copy_from_slice(&word(offset));
            }
        }
    }
    Ok(Still { bytes, picked_len })
}

/// The segments that draw the picture, and the rotation if it is turned
/// (040 research.md §4). A further still is not carried at all.
fn jpeg_without_details(file: &[u8], segments: &[Segment]) -> Vec<u8> {
    let mut out = file[..2].to_vec();
    let mut turned = orientation_segment(exif_orientation(file, segments));
    for segment in segments {
        let body = &file[segment.body()];
        let whole = &file[segment.range.clone()];
        match segment.marker {
            // JFIF, without its thumbnail.
            0xE0 if body.starts_with(b"JFIF\0") && body.len() >= 12 => {
                out.extend([0xFF, 0xE0, 0, 16]);
                out.extend_from_slice(&body[..12]);
                out.extend([0, 0]);
                continue;
            }
            0xE2 if body.starts_with(b"ICC_PROFILE\0") => {}
            0xEE if body.starts_with(b"Adobe") && body.len() >= 12 => {}
            0xC0..=0xCF | 0xD9 | 0xDA..=0xDF => {}
            _ => continue,
        }
        // JFIF stays first; the rotation goes before everything else.
        out.append(&mut turned);
        out.extend_from_slice(whole);
    }
    out
}

fn exif_orientation(file: &[u8], segments: &[Segment]) -> u8 {
    segments
        .iter()
        .filter(|s| s.marker == 0xE1)
        .find_map(|s| file[s.body()].strip_prefix(EXIF))
        .and_then(Orientation::from_exif_chunk)
        .map_or(1, Orientation::to_exif)
}

/// A TIFF holding the rotation `orientation` and nothing else.
fn orientation_tiff(orientation: u8) -> Vec<u8> {
    let mut tiff = b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
    tiff.extend([orientation, 0, 0, 0, 0, 0, 0]);
    tiff
}

fn orientation_segment(orientation: u8) -> Vec<u8> {
    if orientation <= 1 {
        return Vec::new();
    }
    jpeg_segment(0xE1, &[EXIF, &orientation_tiff(orientation)])
}

/// A segment of `parts`, which are far within a segment's length.
fn jpeg_segment(marker: u8, parts: &[&[u8]]) -> Vec<u8> {
    let length: usize = parts.iter().map(|p| p.len()).sum::<usize>() + 2;
    let mut out = vec![0xFF, marker];
    out.extend(u16::try_from(length).unwrap_or(u16::MAX).to_be_bytes());
    for part in parts {
        out.extend_from_slice(part);
    }
    out
}

/// An APP11 box of the kind content credentials (C2PA) are kept in, which can
/// say where, and is blanked whole (040 FR-017).
fn is_jumbf(body: &[u8]) -> bool {
    body.starts_with(b"JP") && body.get(12..16) == Some(b"jumb")
}

/// Blanks, in the picture `jpeg`, the note that a video follows and, under
/// "Remove location only", every location. Nothing moves.
fn jpeg_blank(jpeg: &mut [u8], details: PhotoDetails) -> Result<()> {
    let location = details == PhotoDetails::RemoveLocation;
    let (segments, _) = jpeg_walk(jpeg);
    // Extended XMP and Photoshop data may be split over several segments, so
    // each is put together, blanked and taken apart again.
    let mut extended: BTreeMap<(Vec<u8>, usize), Range<usize>> = BTreeMap::new();
    let mut photoshop: Vec<Range<usize>> = Vec::new();
    for segment in &segments {
        let range = segment.body();
        let body = &jpeg[range.clone()];
        match segment.marker {
            0xE1 if body.starts_with(EXIF) && location => {
                let tiff = range.start + EXIF.len()..range.end;
                let mut budget = 2 * tiff.len();
                blank_tiff(&mut jpeg[tiff], 0, &mut budget)?;
            }
            0xE1 if body.starts_with(XMP) => {
                blank_xmp(&mut jpeg[range.start + XMP.len()..range.end], location)?;
            }
            0xE1 if body.starts_with(EXTENDED_XMP) && location => {
                let header = range.start + EXTENDED_XMP.len();
                let data = header + EXTENDED_HEADER;
                if data <= range.end {
                    let guid = jpeg[header..header + 32].to_vec();
                    let offset = be32(jpeg, header + 36).ok_or(Unremovable)?;
                    if extended.insert((guid, offset), data..range.end).is_some() {
                        return Err(Unremovable);
                    }
                } else {
                    return Err(Unremovable);
                }
            }
            0xED if body.starts_with(PHOTOSHOP) && location => {
                photoshop.push(range.start + PHOTOSHOP.len()..range.end);
            }
            0xEB if location && is_jumbf(body) => jpeg[range].fill(0),
            _ => {}
        }
    }
    let mut guids: BTreeMap<&[u8], Vec<Range<usize>>> = BTreeMap::new();
    for ((guid, _), range) in &extended {
        guids.entry(guid).or_default().push(range.clone());
    }
    for ranges in guids.values() {
        blank_split(jpeg, ranges, |packet| blank_xmp(packet, true))?;
    }
    blank_split(jpeg, &photoshop, |data| {
        let mut budget = 2 * data.len();
        blank_photoshop(data, &mut budget)
    })
}

/// Runs `blank` over the bytes of `ranges` put together, and puts them back.
fn blank_split(
    file: &mut [u8],
    ranges: &[Range<usize>],
    blank: impl FnOnce(&mut [u8]) -> Result<()>,
) -> Result<()> {
    if ranges.is_empty() {
        return Ok(());
    }
    let mut whole: Vec<u8> = ranges.iter().flat_map(|r| file[r.clone()].iter().copied()).collect();
    blank(&mut whole)?;
    let mut at = 0;
    for range in ranges {
        file[range.clone()].copy_from_slice(&whole[at..at + range.len()]);
        at += range.len();
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Camera data (TIFF), IPTC and Photoshop resources
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Order {
    big: bool,
}

impl Order {
    fn of(tiff: &[u8]) -> Option<Self> {
        match tiff.get(..4)? {
            b"MM\0*" => Some(Self { big: true }),
            b"II*\0" => Some(Self { big: false }),
            _ => None,
        }
    }

    fn u16(self, tiff: &[u8], at: usize) -> Option<usize> {
        let b = tiff.get(at..at.checked_add(2)?)?;
        let b = [b[0], b[1]];
        Some(usize::from(if self.big { u16::from_be_bytes(b) } else { u16::from_le_bytes(b) }))
    }

    fn u32(self, tiff: &[u8], at: usize) -> Option<usize> {
        let b = tiff.get(at..at.checked_add(4)?)?;
        let b = [b[0], b[1], b[2], b[3]];
        usize::try_from(if self.big { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) }).ok()
    }

    /// The entries of the directory at `ifd`, all inside the TIFF.
    fn entries(self, tiff: &[u8], ifd: usize) -> Option<Vec<Entry>> {
        let count = self.u16(tiff, ifd)?;
        tiff.get(ifd..ifd.checked_add(2 + count * 12)?)?;
        (0..count)
            .map(|index| {
                let at = ifd + 2 + index * 12;
                Some(Entry {
                    at,
                    tag: self.u16(tiff, at)?,
                    kind: self.u16(tiff, at + 2)?,
                    count: self.u32(tiff, at + 4)?,
                })
            })
            .collect()
    }

    /// Where an entry's value lies, when its length is known and inside.
    fn value(self, tiff: &[u8], entry: &Entry) -> Option<Range<usize>> {
        let size = match entry.kind {
            1 | 2 | 6 | 7 => 1,
            3 | 8 => 2,
            4 | 9 | 11 | 13 => 4,
            5 | 10 | 12 => 8,
            _ => return None,
        };
        let length = entry.count.checked_mul(size)?;
        let start = if length <= 4 { entry.at + 8 } else { self.u32(tiff, entry.at + 8)? };
        let range = start..start.checked_add(length)?;
        tiff.get(range.clone()).map(|_| range)
    }
}

struct Entry {
    at: usize,
    tag: usize,
    kind: usize,
    count: usize,
}

/// Blanks every location in camera data: the GPS directory, with the values it
/// points to, XMP and IPTC kept in a tag, and the embedded preview's own.
/// `depth` is how many previews deep this is. `budget` is what may still be
/// read of values, which a crafted file can point at the same bytes over and
/// over: twice the length of the camera data (040 FR-024).
fn blank_tiff(tiff: &mut [u8], depth: u8, budget: &mut usize) -> Result<()> {
    let order = Order::of(tiff).ok_or(Unremovable)?;
    let first = order.u32(tiff, 4).ok_or(Unremovable)?;
    let mut directories = vec![first];
    let mut seen = HashSet::new();
    let mut preview = (None, None);
    while let Some(ifd) = directories.pop() {
        if ifd == 0 || !seen.insert(ifd) {
            continue;
        }
        // One left unread could say where (040 FR-020).
        if seen.len() > 8 {
            return Err(Unremovable);
        }
        // The first directory says where the location is, so it must be read.
        let Some(entries) = order.entries(tiff, ifd) else {
            if ifd == first {
                return Err(Unremovable);
            }
            continue;
        };
        let next = order.u32(tiff, ifd + 2 + entries.len() * 12);
        directories.extend(next);
        for entry in &entries {
            match entry.tag {
                0x8825 => {
                    let at = order.u32(tiff, entry.at + 8).ok_or(Unremovable)?;
                    blank_gps(tiff, order, at, budget)?;
                }
                0x8769 => directories.extend(order.u32(tiff, entry.at + 8)),
                0x0201 => preview.0 = order.u32(tiff, entry.at + 8),
                0x0202 => preview.1 = order.u32(tiff, entry.at + 8),
                700 | 33723 | 34377 => {
                    let value = order.value(tiff, entry).ok_or(Unremovable)?;
                    spend(budget, value.len())?;
                    let value = &mut tiff[value];
                    match entry.tag {
                        700 => blank_xmp(value, true)?,
                        33723 => blank_iptc(value)?,
                        _ => blank_photoshop(value, budget)?,
                    }
                }
                _ => {}
            }
        }
    }
    if let (Some(start), Some(length)) = preview
        && depth == 0
        && let Some(preview) = tiff.get_mut(start..start.saturating_add(length).min(tiff.len()))
        && preview.starts_with(b"\xFF\xD8\xFF")
    {
        for segment in jpeg_walk(preview).0 {
            let range = segment.body();
            if segment.marker == 0xE1 && preview[range.clone()].starts_with(EXIF) {
                blank_tiff(&mut preview[range.start + EXIF.len()..range.end], 1, budget)?;
            } else if segment.marker == 0xE1 && preview[range.clone()].starts_with(XMP) {
                blank_xmp(&mut preview[range.start + XMP.len()..range.end], true)?;
            } else if segment.marker == 0xEB && is_jumbf(&preview[range.clone()]) {
                preview[range].fill(0);
            }
        }
    }
    Ok(())
}

fn spend(budget: &mut usize, bytes: usize) -> Result<()> {
    *budget = budget.checked_sub(bytes).ok_or(Unremovable)?;
    Ok(())
}

/// Empties the GPS directory at `ifd`: zeros over it and its values.
fn blank_gps(tiff: &mut [u8], order: Order, ifd: usize, budget: &mut usize) -> Result<()> {
    if ifd == 0 {
        return Ok(());
    }
    let entries = order.entries(tiff, ifd).ok_or(Unremovable)?;
    let mut ranges = Vec::new();
    for entry in &entries {
        let value = order.value(tiff, entry).ok_or(Unremovable)?;
        spend(budget, value.len())?;
        ranges.push(value);
    }
    let end = ifd + 2 + entries.len() * 12;
    ranges.push(ifd..(end + 4).min(tiff.len()));
    for range in ranges {
        tiff[range].fill(0);
    }
    Ok(())
}

/// Blanks IPTC's location datasets: content location, city, sub-location,
/// province or state, and country.
fn blank_iptc(data: &mut [u8]) -> Result<()> {
    let mut at = 0;
    while data.get(at) == Some(&0x1C) {
        let (Some(&record), Some(&dataset)) = (data.get(at + 1), data.get(at + 2)) else {
            return Err(Unremovable);
        };
        let mut length = be16(data, at + 3).ok_or(Unremovable)?;
        let mut start = at + 5;
        if length & 0x8000 != 0 {
            let bytes = length & 0x7FFF;
            let long = data.get(start..start + bytes).ok_or(Unremovable)?;
            if bytes > 4 {
                return Err(Unremovable);
            }
            length = long.iter().fold(0, |n, &b| n << 8 | usize::from(b));
            start += bytes;
        }
        let end = start.checked_add(length).ok_or(Unremovable)?;
        let value = data.get_mut(start..end).ok_or(Unremovable)?;
        if record == 2 && matches!(dataset, 26 | 27 | 90 | 92 | 95 | 100 | 101) {
            value.fill(b' ');
        }
        at = end;
    }
    // Only padding may follow the last dataset.
    if data.get(at..).is_some_and(all_zero) { Ok(()) } else { Err(Unremovable) }
}

/// Blanks location in Photoshop's image resources: IPTC, camera data and XMP.
fn blank_photoshop(data: &mut [u8], budget: &mut usize) -> Result<()> {
    let mut at = 0;
    while data.get(at..at + 4) == Some(b"8BIM") {
        let id = be16(data, at + 4).ok_or(Unremovable)?;
        // A Pascal string, padded with its length byte to an even length.
        let name = usize::from(*data.get(at + 6).ok_or(Unremovable)?);
        let size_at = at + 6 + (name + 1).next_multiple_of(2);
        let size = be32(data, size_at).ok_or(Unremovable)?;
        let start = size_at + 4;
        let end = start.checked_add(size).ok_or(Unremovable)?;
        let value = data.get_mut(start..end).ok_or(Unremovable)?;
        match id {
            0x0404 => blank_iptc(value)?,
            0x0422 | 0x0423 => blank_tiff(value, 1, budget)?,
            0x0424 => blank_xmp(value, true)?,
            _ => {}
        }
        at = start + size.next_multiple_of(2);
    }
    if data.get(at..).is_none_or(all_zero) { Ok(()) } else { Err(Unremovable) }
}

// ---------------------------------------------------------------------------
// XMP
// ---------------------------------------------------------------------------

const PHOTOSHOP_NS: &str = "http://ns.adobe.com/photoshop/1.0/";
const IPTC_CORE_NS: &str = "http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/";
const IPTC_EXT_NS: &str = "http://iptc.org/std/Iptc4xmpExt/2008-02-29/";
const CAMERA_NS: &str = "http://ns.google.com/photos/1.0/camera/";
const CONTAINER_NS: &str = "http://ns.google.com/photos/1.0/container/";
const ITEM_NS: &str = "http://ns.google.com/photos/1.0/container/item/";
const GAIN_MAP_NS: &str = "http://ns.adobe.com/hdr-gain-map/1.0/";
const DEPTH_NS: &str = "http://ns.google.com/photos/1.0/depthmap/";
const IMAGE_NS: &str = "http://ns.google.com/photos/1.0/image/";
const RDF_NS: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";

fn is_location(namespace: &str, name: &str) -> bool {
    name.get(..3).is_some_and(|start| start.eq_ignore_ascii_case("gps"))
        || match namespace {
            PHOTOSHOP_NS => matches!(name, "City" | "State" | "Country"),
            IPTC_CORE_NS => matches!(name, "Location" | "CountryCode"),
            IPTC_EXT_NS => matches!(name, "LocationCreated" | "LocationShown"),
            _ => false,
        }
}

/// What speaks of the further pictures, which a smaller copy doesn't have.
fn is_of_further_pictures(namespace: &str, name: &str) -> bool {
    matches!(namespace, GAIN_MAP_NS | DEPTH_NS | IMAGE_NS)
        || (namespace == CONTAINER_NS && name == "Directory")
}

#[derive(Default)]
struct Item {
    mime: String,
    length: usize,
    padding: usize,
}

impl Item {
    fn set(&mut self, name: &str, value: &str) {
        match name {
            "Mime" => value.clone_into(&mut self.mime),
            "Length" => self.length = value.parse().unwrap_or(usize::MAX),
            "Padding" => self.padding = value.parse().unwrap_or(usize::MAX),
            _ => {}
        }
    }
}

/// What a walk of a packet found, as ranges of it.
#[derive(Default)]
struct Found {
    /// Whole attributes and elements that say where.
    location: Vec<Range<usize>>,
    /// Values that say a video follows, to be made 0.
    flags: Vec<Range<usize>>,
    /// What says where in the file a video is.
    video: Vec<Range<usize>>,
    further: Vec<Range<usize>>,
    items: Vec<Item>,
}

/// An element that has started and not ended.
struct Open {
    start: usize,
    namespace: &'static str,
    name: String,
    video: bool,
}

/// One attribute's whole range, name, and value's range.
struct Attribute<'a> {
    whole: Range<usize>,
    name: &'a str,
    value: Range<usize>,
}

/// The attributes of the tag that starts at `at`.
fn attributes(tag: &str, at: usize) -> Option<Vec<Attribute<'_>>> {
    let bytes = tag.as_bytes();
    let space = |b: u8| b.is_ascii_whitespace();
    let skip = |mut i: usize, f: &dyn Fn(u8) -> bool| {
        while bytes.get(i).is_some_and(|&b| f(b)) {
            i += 1;
        }
        i
    };
    // Past `<` and the element's name.
    let mut i = skip(1, &|b| !space(b) && b != b'/' && b != b'>');
    let mut found = Vec::new();
    loop {
        i = skip(i, &space);
        if matches!(bytes.get(i), None | Some(b'/' | b'>')) {
            return Some(found);
        }
        let start = i;
        i = skip(i, &|b| !space(b) && b != b'=');
        let name = tag.get(start..i)?;
        i = skip(i, &space);
        if bytes.get(i) != Some(&b'=') {
            return None;
        }
        i = skip(i + 1, &space);
        let quote = *bytes.get(i).filter(|&&b| b == b'"' || b == b'\'')?;
        let value = i + 1;
        let end = value + bytes.get(value..)?.iter().position(|&b| b == quote)?;
        found.push(Attribute {
            whole: at + start..at + end + 1,
            name,
            value: at + value..at + end,
        });
        i = end + 1;
    }
}

/// The namespace, if it is one looked for here, and else "". Never a copy: a
/// packet can declare one of megabytes and use it on every element.
fn namespace_of(result: &ResolveResult<'_>) -> &'static str {
    const KNOWN: [&str; 10] = [
        PHOTOSHOP_NS,
        IPTC_CORE_NS,
        IPTC_EXT_NS,
        CAMERA_NS,
        CONTAINER_NS,
        ITEM_NS,
        GAIN_MAP_NS,
        DEPTH_NS,
        IMAGE_NS,
        RDF_NS,
    ];
    match result {
        ResolveResult::Bound(namespace) => {
            KNOWN.into_iter().find(|&known| known == namespace.0).unwrap_or_default()
        }
        _ => "",
    }
}

/// `None` when the packet isn't UTF-8 XML that can be walked.
fn walk_xmp(packet: &[u8]) -> Option<Found> {
    let end = packet.iter().rposition(|&b| b != 0).map_or(0, |last| last + 1);
    let whole = std::str::from_utf8(&packet[..end]).ok()?;
    let text = whole.strip_prefix('\u{feff}').unwrap_or(whole);
    let shift = whole.len() - text.len();
    let mut reader = NsReader::from_str(text);
    let mut found = Found::default();
    let mut open: Vec<Open> = Vec::new();
    let mut item: Option<Item> = None;
    loop {
        let before = usize::try_from(reader.buffer_position()).ok()?;
        let event = reader.read_event().ok()?;
        let after = usize::try_from(reader.buffer_position()).ok()?;
        let (element, empty) = match &event {
            Event::Eof => break,
            // One could define entities that hide what a walk looks for.
            Event::DocType(_) => return None,
            Event::Start(element) => (element, false),
            Event::Empty(element) => (element, true),
            Event::Text(_) => {
                let value = text.get(before..after)?.trim();
                if let Some(parent) = open.last() {
                    let range = shift + before..shift + after;
                    if parent.namespace == CAMERA_NS
                        && matches!(parent.name.as_str(), "MotionPhoto" | "MicroVideo")
                        && value == "1"
                    {
                        let at = range.start + text[before..after].find('1')?;
                        found.flags.push(at..at + 1);
                    }
                    if parent.namespace == ITEM_NS {
                        // Not a copy of the name, which can be megabytes long
                        // and have many texts.
                        let video = parent.name == "Mime" && value.starts_with("video/");
                        if let Some(item) = &mut item {
                            item.set(&parent.name, value);
                        }
                        if video {
                            open.iter_mut().for_each(|o| o.video = true);
                        }
                    }
                }
                continue;
            }
            Event::End(_) => {
                let closed = open.pop()?;
                let range = shift + closed.start..shift + after;
                if closed.namespace == CONTAINER_NS && closed.name == "Item" {
                    found.items.extend(item.take());
                }
                if closed.namespace == RDF_NS && closed.name == "li" && closed.video {
                    found.video.push(range.clone());
                }
                if is_location(closed.namespace, &closed.name) {
                    found.location.push(range.clone());
                }
                if is_of_further_pictures(closed.namespace, &closed.name) {
                    found.further.push(range);
                }
                continue;
            }
            _ => continue,
        };
        let (namespace, local) = reader.resolver().resolve_element(element.name());
        let (namespace, name) = (namespace_of(&namespace), local.as_ref().to_owned());
        let is_item = namespace == CONTAINER_NS && name == "Item";
        if is_item {
            item = Some(Item::default());
        }
        let tag = text.get(before..after)?;
        let mut video = false;
        for Attribute { whole: range, name: key, value } in attributes(tag, before)? {
            let (ns, local) = reader.resolver().resolve_attribute(QName(key));
            let (ns, local) = (namespace_of(&ns), local.as_ref());
            let held = text.get(value.clone())?;
            let range = shift + range.start..shift + range.end;
            let value = shift + value.start..shift + value.end;
            if is_location(ns, local) {
                found.location.push(range.clone());
            }
            if is_of_further_pictures(ns, local) {
                found.further.push(range.clone());
            }
            if ns == CAMERA_NS {
                if matches!(local, "MotionPhoto" | "MicroVideo") && held == "1" {
                    found.flags.push(value);
                } else if local == "MicroVideoOffset" {
                    found.video.push(range);
                }
            }
            if ns == ITEM_NS {
                if let Some(item) = &mut item {
                    item.set(local, held);
                }
                video |= local == "Mime" && held.starts_with("video/");
            }
        }
        if video {
            open.iter_mut().for_each(|o| o.video = true);
        }
        if empty {
            let range = shift + before..shift + after;
            if is_item {
                found.items.extend(item.take());
                // One outside a list is blanked by itself.
                if video && !open.iter().any(|o| o.namespace == RDF_NS && o.name == "li") {
                    found.video.push(range.clone());
                }
            }
            if is_location(namespace, &name) {
                found.location.push(range.clone());
            }
            if is_of_further_pictures(namespace, &name) {
                found.further.push(range);
            }
        } else {
            open.push(Open { start: before, namespace, name, video });
            if open.len() > 64 {
                return None;
            }
        }
    }
    open.is_empty().then_some(found)
}

/// Blanks, where it sits, what a packet says of a video and, with `location`,
/// of a place. One that can't be walked is refused only if it speaks of a place
/// that was to be removed.
fn blank_xmp(packet: &mut [u8], location: bool) -> Result<()> {
    let Some(found) = walk_xmp(packet) else {
        return if location && mentions_location(packet) { Err(Unremovable) } else { Ok(()) };
    };
    for range in found.flags {
        packet[range].fill(b'0');
    }
    let places = if location { found.location } else { Vec::new() };
    for range in found.video.into_iter().chain(places) {
        packet[range].fill(b' ');
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// PNG
// ---------------------------------------------------------------------------

struct Chunk {
    kind: [u8; 4],
    /// From its length to its checksum.
    range: Range<usize>,
}

impl Chunk {
    fn data(&self) -> Range<usize> {
        self.range.start + 8..self.range.end - 4
    }
}

/// The chunks up to `IEND`, and where that ends.
fn png_walk(png: &[u8]) -> (Vec<Chunk>, usize) {
    let mut chunks = Vec::new();
    let mut at = PNG_SIGNATURE.len();
    while let (Some(length), Some(kind)) = (be32(png, at), png.get(at + 4..at + 8)) {
        let Some(end) = at.checked_add(length + 12).filter(|&end| end <= png.len()) else { break };
        let kind = [kind[0], kind[1], kind[2], kind[3]];
        chunks.push(Chunk { kind, range: at..end });
        at = end;
        if &kind == b"IEND" {
            break;
        }
    }
    (chunks, at)
}

fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut body = kind.to_vec();
    body.extend_from_slice(data);
    let mut crc = flate2::Crc::new();
    crc.update(&body);
    let mut out = u32::try_from(data.len()).unwrap_or(0).to_be_bytes().to_vec();
    out.extend(body);
    out.extend(crc.sum().to_be_bytes());
    out
}

/// A text chunk's keyword, whether its text is compressed, and where the text
/// starts in the chunk's data.
fn text_chunk(kind: &[u8; 4], data: &[u8]) -> Option<(Vec<u8>, bool, usize)> {
    let name_end = data.iter().position(|&b| b == 0)?;
    let keyword = data[..name_end].to_vec();
    match kind {
        b"tEXt" => Some((keyword, false, name_end + 1)),
        b"zTXt" => (data.len() >= name_end + 2).then_some((keyword, true, name_end + 2)),
        b"iTXt" => {
            let compressed = *data.get(name_end + 1)? != 0;
            let mut at = name_end + 3;
            // The language and the translated keyword.
            for _ in 0..2 {
                at += data.get(at..)?.iter().position(|&b| b == 0)? + 1;
            }
            Some((keyword, compressed, at))
        }
        _ => None,
    }
}

/// `compressed` inflated, out of `budget`; `None` when it is longer than what
/// is left, or can't be inflated.
fn inflate(compressed: &[u8], budget: &mut usize) -> Option<Vec<u8>> {
    if *budget == 0 {
        return None;
    }
    let mut out = Vec::new();
    let read =
        flate2::read::ZlibDecoder::new(compressed).take(*budget as u64 + 1).read_to_end(&mut out);
    let fits = out.len() <= *budget;
    *budget = budget.saturating_sub(out.len());
    (read.is_ok() && fits).then_some(out)
}

/// A hex profile as ImageMagick writes one in a text chunk ("Raw profile type
/// exif"), blanked where it sits.
fn blank_hex_profile(text: &mut [u8]) -> Result<()> {
    // After the profile's name and its length, each on a line.
    let mut start = 0;
    for _ in 0..3 {
        start += text
            .get(start..)
            .and_then(|t| t.iter().position(|&b| b == b'\n'))
            .ok_or(Unremovable)?
            + 1;
    }
    let digits: Vec<usize> =
        (start..text.len()).filter(|&i| !text[i].is_ascii_whitespace()).collect();
    let nibble = |b: u8| char::from(b).to_digit(16);
    let mut bytes = Vec::with_capacity(digits.len() / 2);
    for pair in digits.chunks(2) {
        let [high, low] = pair else { return Err(Unremovable) };
        let (Some(high), Some(low)) = (nibble(text[*high]), nibble(text[*low])) else {
            return Err(Unremovable);
        };
        bytes.push((high * 16 + low) as u8);
    }
    let mut budget = 2 * bytes.len();
    if bytes.starts_with(EXIF) {
        blank_tiff(&mut bytes[EXIF.len()..], 1, &mut budget)?;
    } else if bytes.starts_with(b"MM\0*") || bytes.starts_with(b"II*\0") {
        blank_tiff(&mut bytes, 1, &mut budget)?;
    } else if bytes.starts_with(b"8BIM") {
        blank_photoshop(&mut bytes, &mut budget)?;
    } else if bytes.starts_with(PHOTOSHOP) {
        blank_photoshop(&mut bytes[PHOTOSHOP.len()..], &mut budget)?;
    } else if bytes.starts_with(b"\x1c") {
        blank_iptc(&mut bytes)?;
    } else if bytes.starts_with(XMP) {
        blank_xmp(&mut bytes[XMP.len()..], true)?;
    } else {
        blank_xmp(&mut bytes, true)?;
    }
    for (pair, byte) in digits.chunks(2).zip(bytes) {
        let hex = format!("{byte:02x}");
        text[pair[0]] = hex.as_bytes()[0];
        text[pair[1]] = hex.as_bytes()[1];
    }
    Ok(())
}

/// Blanks a text chunk's text: the note of a video and, with `location`, every
/// place.
fn blank_text(keyword: &[u8], text: &mut [u8], location: bool) -> Result<()> {
    if keyword == XMP_KEYWORD {
        blank_xmp(text, location)
    } else if location && keyword.starts_with(b"Raw profile type ") {
        blank_hex_profile(text)
    } else if location && contains(&keyword.to_ascii_lowercase(), b"gps") {
        text.fill(b' ');
        Ok(())
    } else {
        Ok(())
    }
}

/// A chunk as it is stored with its details kept or its location removed;
/// `None` leaves it out.
fn png_blank<'a>(
    file: &'a [u8],
    chunk: &Chunk,
    location: bool,
    budget: &mut usize,
) -> Result<Option<Cow<'a, [u8]>>> {
    let whole = &file[chunk.range.clone()];
    let mut data = file[chunk.data()].to_vec();
    match &chunk.kind {
        b"eXIf" if location => {
            let mut budget = 2 * data.len();
            blank_tiff(&mut data, 0, &mut budget)?;
        }
        // Content credentials, which can say where (040 FR-017).
        b"caBX" if location => return Ok(None),
        b"tEXt" | b"zTXt" | b"iTXt" => {
            let Some((keyword, compressed, at)) = text_chunk(&chunk.kind, &data) else {
                return if location && mentions_location(&data) {
                    Err(Unremovable)
                } else {
                    Ok(Some(whole.into()))
                };
            };
            if compressed {
                // It can't be edited where it sits, so one that says where is
                // left out whole.
                let says_where = location
                    && (keyword == XMP_KEYWORD
                        || keyword.starts_with(b"Raw profile type ")
                        || contains(&keyword.to_ascii_lowercase(), b"gps"))
                    && inflate(&data[at..], budget).is_none_or(|text| {
                        let mut blanked = text.clone();
                        blank_text(&keyword, &mut blanked, true).is_err() || blanked != text
                    });
                return Ok((!says_where).then(|| whole.into()));
            }
            blank_text(&keyword, &mut data[at..], location)?;
        }
        _ => return Ok(Some(whole.into())),
    }
    Ok(Some(if data == file[chunk.data()] {
        whole.into()
    } else {
        png_chunk(&chunk.kind, &data).into()
    }))
}

/// The chunks that draw the picture (040 research.md §5).
const DRAWING: [&[u8; 4]; 20] = [
    b"IHDR", b"PLTE", b"IDAT", b"IEND", b"tRNS", b"cHRM", b"gAMA", b"iCCP", b"sBIT", b"sRGB",
    b"cICP", b"mDCV", b"cLLI", b"bKGD", b"hIST", b"pHYs", b"sPLT", b"acTL", b"fcTL", b"fdAT",
];

fn png_still(file: &[u8], details: PhotoDetails) -> Result<Still> {
    let (chunks, end) = png_walk(file);
    let trailing = if all_zero(&file[end..]) { &file[end..] } else { &[] };
    let picked_len = end + trailing.len();
    let mut bytes = PNG_SIGNATURE.to_vec();
    let mut budget = MAX_INFLATED;
    for chunk in &chunks {
        if details == PhotoDetails::Remove {
            if chunk.kind == *b"eXIf" {
                let turned = Orientation::from_exif_chunk(&file[chunk.data()])
                    .map_or(1, Orientation::to_exif);
                if turned > 1 {
                    bytes.extend(png_chunk(b"eXIf", &orientation_tiff(turned)));
                }
            } else if DRAWING.contains(&&chunk.kind) {
                bytes.extend_from_slice(&file[chunk.range.clone()]);
            }
        } else if let Some(stored) =
            png_blank(file, chunk, details == PhotoDetails::RemoveLocation, &mut budget)?
        {
            bytes.extend_from_slice(&stored);
        }
    }
    if details != PhotoDetails::Remove {
        bytes.extend_from_slice(trailing);
    }
    Ok(Still { bytes, picked_len })
}

// ---------------------------------------------------------------------------
// Smaller copies
// ---------------------------------------------------------------------------

/// A JPEG of `picture`, upright, at most [`MAX_COPY_SIDE`] on its long side,
/// with transparency on white, its colour profile and, unless `details`
/// removes them, the date, camera and captions of `still`, whose location has
/// been dealt with already (040 FR-013, FR-016 to FR-019).
pub fn smaller_copy(
    still: &[u8],
    picture: Picture,
    details: PhotoDetails,
) -> image::ImageResult<Vec<u8>> {
    let Picture { mut image, orientation, icc } = picture;
    if image.width().max(image.height()) > MAX_COPY_SIDE {
        image = image.resize(MAX_COPY_SIDE, MAX_COPY_SIDE, FilterType::CatmullRom);
    }
    image.apply_orientation(orientation);
    let gray = !image.color().has_color();
    let flat = if image.color().has_alpha() {
        let mut rgba = image.to_rgba8();
        for pixel in rgba.pixels_mut() {
            let alpha = u32::from(pixel[3]);
            for channel in 0..3 {
                pixel[channel] =
                    ((u32::from(pixel[channel]) * alpha + 255 * (255 - alpha) + 127) / 255) as u8;
            }
        }
        let rgb = DynamicImage::ImageRgba8(rgba).into_rgb8();
        if gray {
            DynamicImage::ImageLuma8(DynamicImage::ImageRgb8(rgb).into_luma8())
        } else {
            DynamicImage::ImageRgb8(rgb)
        }
    } else if gray {
        DynamicImage::ImageLuma8(image.into_luma8())
    } else {
        DynamicImage::ImageRgb8(image.into_rgb8())
    };

    let mut out = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut out, COPY_QUALITY);
    // A profile for other colours than the copy's would misread it.
    let colours: &[u8] = if gray { b"GRAY" } else { b"RGB " };
    if let Some(icc) = icc
        && icc.get(16..20).is_none_or(|space| space == colours || !is_colour_space(space))
    {
        // JPEG carries a profile of any size HoploDex accepts.
        let _ = encoder.set_icc_profile(icc);
    }
    flat.write_with_encoder(encoder)?;

    if details != PhotoDetails::Remove {
        let metadata = if still.starts_with(PNG_SIGNATURE) {
            png_metadata(still)
        } else {
            jpeg_metadata(still)
        };
        // After the encoder's own JFIF segment.
        let at = jpeg_walk(&out).0.first().map_or(2, |s| s.range.end);
        out.splice(at..at, metadata);
    }
    Ok(out)
}

fn is_colour_space(space: &[u8]) -> bool {
    matches!(space, b"RGB " | b"GRAY" | b"CMYK")
}

/// A JPEG's camera data, XMP and IPTC, which hold its date, camera and
/// captions, and its comments, as a copy carries them.
fn jpeg_metadata(still: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut comments = Vec::new();
    for segment in jpeg_walk(still).0 {
        let body = &still[segment.body()];
        match segment.marker {
            0xE1 if body.starts_with(EXIF) => {
                let mut body = body.to_vec();
                upright_tiff(&mut body[EXIF.len()..]);
                out.extend(jpeg_segment(0xE1, &[&body]));
            }
            0xE1 if body.starts_with(XMP) => {
                let mut body = body.to_vec();
                if let Some(found) = walk_xmp(&body[XMP.len()..]) {
                    for range in found.further {
                        body[XMP.len()..][range].fill(b' ');
                    }
                    out.extend(jpeg_segment(0xE1, &[&body]));
                }
            }
            0xED if body.starts_with(PHOTOSHOP) => {
                out.extend_from_slice(&still[segment.range.clone()]);
            }
            0xFE => comments.push(body),
            _ => {}
        }
    }
    out.extend(comment_segment(comments.join(&b'\n')));
    out
}

/// The most one segment holds.
const MAX_SEGMENT: usize = 65_533;

/// A copy's one comment segment, `text` cut to what it holds.
fn comment_segment(mut text: Vec<u8>) -> Vec<u8> {
    if text.is_empty() {
        return text;
    }
    text.truncate(MAX_SEGMENT);
    jpeg_segment(0xFE, &[&text])
}

/// Turns the rotation in camera data to upright, and zeros its embedded
/// preview, which is of the picture as it was.
fn upright_tiff(tiff: &mut [u8]) {
    let Some(order) = Order::of(tiff) else { return };
    let Some(first) = order.u32(tiff, 4) else { return };
    let Some(entries) = order.entries(tiff, first) else { return };
    for entry in entries.iter().filter(|e| e.tag == 0x0112) {
        let one: [u8; 2] = if order.big { [0, 1] } else { [1, 0] };
        tiff[entry.at + 8..entry.at + 10].copy_from_slice(&one);
    }
    let link = first + 2 + entries.len() * 12;
    let Some(second) = order.u32(tiff, link).filter(|&at| at != 0) else { return };
    if let Some(entries) = order.entries(tiff, second) {
        let value =
            |tag| entries.iter().find(|e| e.tag == tag).and_then(|e| order.u32(tiff, e.at + 8));
        if let (Some(start), Some(length)) = (value(0x0201), value(0x0202))
            && let Some(preview) = tiff.get_mut(start..start.saturating_add(length).min(tiff.len()))
        {
            preview.fill(0);
        }
        tiff[second..second + 2 + entries.len() * 12].fill(0);
    }
    tiff[link..link + 4].fill(0);
}

/// The PNG's text keywords that are captions.
const CAPTIONS: [&[u8]; 9] = [
    b"Title",
    b"Author",
    b"Description",
    b"Copyright",
    b"Comment",
    b"Creation Time",
    b"Software",
    b"Source",
    b"Disclaimer",
];

/// A PNG's camera data and XMP as a copy's JPEG segments, and its captions as
/// a comment.
fn png_metadata(still: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut captions = Vec::new();
    let mut budget = MAX_INFLATED;
    for chunk in png_walk(still).0 {
        let data = &still[chunk.data()];
        if &chunk.kind == b"eXIf" && data.len() <= MAX_SEGMENT - EXIF.len() {
            let mut tiff = data.to_vec();
            upright_tiff(&mut tiff);
            out.extend(jpeg_segment(0xE1, &[EXIF, &tiff]));
        } else if let Some((keyword, compressed, at)) = text_chunk(&chunk.kind, data) {
            if keyword != XMP_KEYWORD && !CAPTIONS.contains(&keyword.as_slice()) {
                continue;
            }
            let text = if compressed {
                inflate(&data[at..], &mut budget)
            } else {
                Some(data[at..].to_vec())
            };
            let Some(mut text) = text else { continue };
            if keyword == XMP_KEYWORD {
                if text.len() <= MAX_SEGMENT - XMP.len()
                    && let Some(found) = walk_xmp(&text)
                {
                    for range in found.further {
                        text[range].fill(b' ');
                    }
                    out.extend(jpeg_segment(0xE1, &[XMP, &text]));
                }
            } else {
                // Writing to a `Vec` can't fail.
                let _ = captions.write_all(&keyword);
                captions.extend_from_slice(b": ");
                captions.extend(text);
                captions.push(b'\n');
            }
        }
    }
    out.extend(comment_segment(captions));
    out
}
