import fs from "node:fs";

/**
 * Spreadsheet files for the import specs, made without a library: a workbook
 * is a zip archive, written here with every part stored (not compressed).
 */

const CRC_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n += 1) {
    let c = n;
    for (let k = 0; k < 8; k += 1) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    table[n] = c >>> 0;
  }
  return table;
})();

function crc32(bytes: Buffer): number {
  let crc = 0xffffffff;
  for (const byte of bytes) crc = CRC_TABLE[(crc ^ byte) & 0xff]! ^ (crc >>> 8);
  return (crc ^ 0xffffffff) >>> 0;
}

/** A zip archive of `parts` (path inside the archive → contents), stored. */
function storedZip(parts: Record<string, string>): Buffer {
  const locals: Buffer[] = [];
  const centrals: Buffer[] = [];
  let offset = 0;
  for (const [name, text] of Object.entries(parts)) {
    const nameBytes = Buffer.from(name);
    const data = Buffer.from(text);
    const crc = crc32(data);
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4); // version needed
    local.writeUInt32LE(crc, 14);
    local.writeUInt32LE(data.length, 18);
    local.writeUInt32LE(data.length, 22);
    local.writeUInt16LE(nameBytes.length, 26);
    locals.push(local, nameBytes, data);

    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt16LE(20, 4); // version made by
    central.writeUInt16LE(20, 6); // version needed
    central.writeUInt32LE(crc, 16);
    central.writeUInt32LE(data.length, 20);
    central.writeUInt32LE(data.length, 24);
    central.writeUInt16LE(nameBytes.length, 28);
    central.writeUInt32LE(offset, 42);
    centrals.push(central, nameBytes);
    offset += local.length + nameBytes.length + data.length;
  }
  const centralBytes = Buffer.concat(centrals);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(Object.keys(parts).length, 8);
  end.writeUInt16LE(Object.keys(parts).length, 10);
  end.writeUInt32LE(centralBytes.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, centralBytes, end]);
}

function escapeXml(text: string): string {
  return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

/** A column's letter in a cell reference (A, B, … Z, AA, …). */
function columnLetters(index: number): string {
  let letters = "";
  for (let n = index + 1; n > 0; n = Math.floor((n - 1) / 26)) {
    letters = String.fromCharCode(65 + ((n - 1) % 26)) + letters;
  }
  return letters;
}

/** A cell: text, or a date cell (018 FR-002), a day number shown with a date
 * format, as a spreadsheet program stores a typed date. */
export type Cell = string | { date: [number, number, number]; format: "m/d/yyyy" | "d-mmm-yy" };

/** A named sheet of rows of cells; no rows is an empty sheet. */
export interface Sheet {
  name: string;
  rows: Cell[][];
}

/** The day number of `y-m-d` counted from 1900, as a workbook stores it
 * (correct from 1 March 1900). */
function excelSerial([year, month, day]: [number, number, number]): number {
  return (Date.UTC(year, month - 1, day) - Date.UTC(1899, 11, 30)) / 86_400_000;
}

/** A cell's XML at `ref`: an inline string, or a number in a date style
 * (`styles.xml` below: 1 is the built-in `m/d/yyyy`, 2 a custom `d-mmm-yy`). */
function cellXml(ref: string, cell: Cell): string {
  if (typeof cell === "string") {
    return `<c r="${ref}" t="inlineStr"><is><t>${escapeXml(cell)}</t></is></c>`;
  }
  const style = cell.format === "m/d/yyyy" ? 1 : 2;
  return `<c r="${ref}" s="${style}"><v>${excelSerial(cell.date)}</v></c>`;
}

/** A workbook file of `sheets` written to `file`. */
function writeWorkbook(file: string, sheets: Sheet[]): void {
  const main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
  const rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
  const decl = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>';
  const numbers = sheets.map((_, i) => i + 1);
  const parts: Record<string, string> = {
    "[Content_Types].xml":
      `${decl}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">` +
      '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>' +
      '<Default Extension="xml" ContentType="application/xml"/>' +
      '<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>' +
      '<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>' +
      numbers
        .map(
          (n) =>
            `<Override PartName="/xl/worksheets/sheet${n}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>`,
        )
        .join("") +
      "</Types>",
    "_rels/.rels":
      `${decl}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">` +
      `<Relationship Id="rId1" Type="${rel}/officeDocument" Target="xl/workbook.xml"/></Relationships>`,
    "xl/workbook.xml":
      `${decl}<workbook xmlns="${main}" xmlns:r="${rel}"><sheets>` +
      numbers
        .map(
          (n) => `<sheet name="${escapeXml(sheets[n - 1].name)}" sheetId="${n}" r:id="rId${n}"/>`,
        )
        .join("") +
      "</sheets></workbook>",
    "xl/_rels/workbook.xml.rels":
      `${decl}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">` +
      numbers
        .map(
          (n) =>
            `<Relationship Id="rId${n}" Type="${rel}/worksheet" Target="worksheets/sheet${n}.xml"/>`,
        )
        .join("") +
      `<Relationship Id="rId${sheets.length + 1}" Type="${rel}/styles" Target="styles.xml"/>` +
      "</Relationships>",
    "xl/styles.xml":
      `${decl}<styleSheet xmlns="${main}">` +
      '<numFmts count="1"><numFmt numFmtId="164" formatCode="d-mmm-yy"/></numFmts>' +
      '<fonts count="1"><font/></fonts><fills count="1"><fill/></fills>' +
      '<borders count="1"><border/></borders><cellStyleXfs count="1"><xf/></cellStyleXfs>' +
      '<cellXfs count="3"><xf numFmtId="0"/><xf numFmtId="14" applyNumberFormat="1"/>' +
      '<xf numFmtId="164" applyNumberFormat="1"/></cellXfs></styleSheet>',
  };
  for (const n of numbers) {
    const rows = sheets[n - 1].rows
      .map(
        (cells, r) =>
          `<row r="${r + 1}">` +
          cells.map((cell, c) => cellXml(`${columnLetters(c)}${r + 1}`, cell)).join("") +
          "</row>",
      )
      .join("");
    parts[`xl/worksheets/sheet${n}.xml`] =
      `${decl}<worksheet xmlns="${main}"><sheetData>${rows}</sheetData></worksheet>`;
  }
  fs.writeFileSync(file, storedZip(parts));
}

/**
 * Writes a workbook of `sheetCount` sheets, each with `x` in A1, to `file`.
 * With more than 16 sheets it is over the import's limit
 * (008 data-model.md "Import limits").
 */
export function writeSheetsWorkbook(file: string, sheetCount: number): void {
  writeWorkbook(
    file,
    Array.from({ length: sheetCount }, (_, i) => ({ name: `Sheet${i + 1}`, rows: [["x"]] })),
  );
}

/**
 * Writes a workbook of one sheet holding `rows` (the first is the header) to
 * `file`, every cell text, as the import reads a sheet exported from a
 * spreadsheet program with text cells.
 */
export function writeTableWorkbook(file: string, rows: string[][]): void {
  writeWorkbook(file, [{ name: "Sheet1", rows }]);
}

/** Writes a workbook of named `sheets`, whose cells may be date cells, to
 * `file` (018 US1, US2). */
export function writeSheets(file: string, sheets: Sheet[]): void {
  writeWorkbook(file, sheets);
}
