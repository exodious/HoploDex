# Contract: the changes file

The format is stated once, in [spec.md](../spec.md#changes-file-layout): the bytes on disk, the header, the four variants, what is inside the encrypted database, and [how a reader takes a file](../spec.md#how-a-reader-takes-a-file). This file does not repeat it. It records where each part is in the code and the values the code fixes, so a reader of the code or a second implementation can check them against the spec.

## Names (spec FR-012)

| | |
|---|---|
| Finished | `<copy identity>-<number>.hoplodex-changes`: the writer's identity as 32 lowercase hexadecimal characters, then a decimal number with no leading zero (`folder::name`, `folder::parse_name`) |
| Temporary | the finished name with `.tmp` added, written in the same folder and renamed to the finished name once flushed (`folder::write_temporary`, `folder::publish`) |
| Anything else | not a finished file: ignored by readers (a sync service's conflict copy has such a name), and a temporary file of this copy is removed by `write::sweep` |

## Constants (`services/link/format.rs`, `folder.rs`)

| Constant | Value | Spec |
|---|---|---|
| `MAGIC` | `HOPLOCHG` (8 bytes) | preamble |
| `VERSION` | `1`; a higher one is refused as newer, `0` as damaged | preamble |
| `PREAMBLE` | 14 bytes: magic, version (2), header length (4) | preamble |
| `HEADER_MAX` | 16 MiB; a longer header is refused as damaged before it is read | the preamble's 2026-12-13 amendment, [data-model.md](../data-model.md#limit) |
| `SIGNATURE` | 64 bytes (Ed25519, RFC 8032) | bytes on disk |
| `REPLACEMENTS_MAX` | 64 key replacements in a header; more is damaged before any signature is looked at | FR-038 |

Numbers are unsigned and big-endian; identifiers are 16 random bytes; times are seconds since 1970 (UTC).

## Where each step is

| Step | In the code |
|---|---|
| Encode and parse the header | `format.rs` (`Header::encode`, `Header::parse`) |
| Sign, verify, lock and unlock a file's key (HPKE, RFC 9180), hash | `format.rs` (`verify`, `unlock_key`, `sha256`) |
| Read a header from a file: opened once, no link followed, never waiting, type and length from that handle | `folder::read_header_counting` over `scratch::open_no_follow` |
| Copy the database out, checked against the signed length and hash, with room checked first | `folder::extract_database` |
| Keep a header only for a copy this one knows with a signature that verifies | `read::vouched` |
| Take a file: replacements, then signature, then key, then database | `read::Reader::take`, `read::open_payload` |
| Order the files that apply | `read::order` |
| Write a file and the supplements due | `link::write_changes` (`mod.rs`), `write::supplements` |

## The reader's limits

_Amended by [spec 042](../../042-linked-copies-desktop/spec.md): a scan run by the desktop half is bounded (042 FR-027), with the values fixed in `folder.rs`._

| Constant | Value |
|---|---|
| `SCAN_FILES` | at most 1,000 files read per scan (every scan) |
| `SCAN_BYTES` | at most 64 MiB of headers read per scan (every scan) |
| `NAMES_MAX` | at most 100,000 names listed (every scan) |
| `PER_WRITER` | at most a writer's next 64 files per scan, none below what is applied (a desktop cycle's scan) |

A scan run by the desktop cycle also opens no file named for a writer that is neither this copy nor a known copy, stops at every file when asked, and does not read a file again while its size and time are unchanged (kept in memory only, so a new launch starts with none). A refusal for a signature stands only while the copies and notices it was checked against do.
