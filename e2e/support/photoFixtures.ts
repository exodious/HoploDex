// Small PNGs for 040's journeys, made here so no binary is committed: a
// picture, and optionally camera details with a location, and a video appended
// after it. Every value is made up.

import { randomBytes } from "node:crypto";
import zlib from "node:zlib";

/** What a stored photo is searched for. */
export const CAMERA_MARKER = "E2E-CAMERA-MAKER";
export const LOCATION_MARKER = "E2E-LOCATION-DATUM";
export const VIDEO_MARKER = "E2E-VIDEO-CLIP";

function chunk(type: string, data: Buffer): Buffer {
  const body = Buffer.concat([Buffer.from(type, "latin1"), data]);
  const length = Buffer.alloc(4);
  length.writeUInt32BE(data.length);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(zlib.crc32(body));
  return Buffer.concat([length, body, crc]);
}

/** Camera data naming a maker (IFD0) and a location (the GPS directory). */
function cameraData(): Buffer {
  const maker = Buffer.from(`${CAMERA_MARKER}\0`, "latin1");
  const place = Buffer.from(`${LOCATION_MARKER}\0`, "latin1");
  const ifd0 = 8;
  const makerAt = ifd0 + 2 + 2 * 12 + 4;
  const gps = makerAt + maker.length + (maker.length % 2);
  const placeAt = gps + 2 + 12 + 4;
  const tiff = Buffer.alloc(placeAt + place.length);
  tiff.write("II*\0", 0, "latin1");
  tiff.writeUInt32LE(ifd0, 4);
  const entry = (at: number, tag: number, type: number, count: number, value: number) => {
    tiff.writeUInt16LE(tag, at);
    tiff.writeUInt16LE(type, at + 2);
    tiff.writeUInt32LE(count, at + 4);
    tiff.writeUInt32LE(value, at + 8);
  };
  tiff.writeUInt16LE(2, ifd0);
  entry(ifd0 + 2, 0x010f, 2, maker.length, makerAt); // Make
  entry(ifd0 + 14, 0x8825, 4, 1, gps); // the GPS directory
  maker.copy(tiff, makerAt);
  tiff.writeUInt16LE(1, gps);
  entry(gps + 2, 0x0012, 2, place.length, placeAt); // GPSMapDatum
  place.copy(tiff, placeAt);
  return tiff;
}

/** An RGB PNG, flat unless `noisy`, which barely compresses and so makes a
 * photo whose JPEG copy is the smaller file. */
export function pngPhoto({
  width = 64,
  height = 48,
  noisy = false,
  details = false,
}: { width?: number; height?: number; noisy?: boolean; details?: boolean } = {}): Buffer {
  const row = 1 + width * 3;
  const pixels = noisy ? randomBytes(row * height) : Buffer.alloc(row * height, 90);
  // Each row's filter byte: none.
  for (let y = 0; y < height; y++) pixels[y * row] = 0;
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([
    Buffer.from("\x89PNG\r\n\x1a\n", "latin1"),
    chunk("IHDR", header),
    ...(details ? [chunk("eXIf", cameraData())] : []),
    chunk("IDAT", zlib.deflateSync(pixels)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

/** `photo` with an MP4 appended, as a motion photo carries its video. */
export function withVideo(photo: Buffer): Buffer {
  return Buffer.concat([
    photo,
    Buffer.from("\0\0\0\x18ftypmp42\0\0\0\0mp42isom", "latin1"),
    Buffer.from(VIDEO_MARKER.repeat(64), "latin1"),
  ]);
}

/** A `width` x `height` PNG, red on its left half and blue on its right, whose
 * rotation tag is `orientation`: at 6, the right way up is turned a quarter
 * clockwise, red on top. */
export function turnedPng(width: number, height: number, orientation: number): Buffer {
  const row = 1 + width * 3;
  const pixels = Buffer.alloc(row * height);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      pixels.set(x < width / 2 ? [255, 0, 0] : [0, 0, 255], y * row + 1 + x * 3);
    }
  }
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.set([8, 2, 0, 0, 0], 8);
  const exif = Buffer.from(
    "II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\0\0\0\0\0\0\0\0",
    "latin1",
  );
  exif.writeUInt16LE(orientation, 18);
  return Buffer.concat([
    Buffer.from("\x89PNG\r\n\x1a\n", "latin1"),
    chunk("IHDR", header),
    chunk("eXIf", exif),
    chunk("IDAT", zlib.deflateSync(pixels)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}
