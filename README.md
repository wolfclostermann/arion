# arion

Deduplicate and organise a DJ or music library.

Arion scans a folder of audio files, fingerprints every track with Chromaprint,
removes duplicates, and reorganises what remains into a clean directory tree
ready to load into Traktor, rekordbox, or onto a CDJ USB drive.

---

## Features

- **Acoustic deduplication** — Chromaprint fingerprinting catches the same track
  across different bitrates, encoders, and minor edits. Falls back to SHA-256 for
  short clips.
- **Tag-aware organisation** — five layout presets (flat, Artist/Album,
  Genre/BPM-range, …) with filenames rebuilt from tags or preserved as-is.
- **Karaoke support** — MP3+G CDG sidecars and ZIP-packed karaoke pairs are kept
  together throughout.
- **BPM detection** — onset-envelope autocorrelation with half-time correction,
  no external dependencies. Fills missing BPM tags; optionally writes them back.
- **Traktor integration** — reads `collection.nml` directly to use Traktor's
  beat-grid BPMs as ground truth.
- **BPM accuracy testing** — `--bpm-test` compares the detector against Traktor,
  file tags, or AcoustID/MusicBrainz and prints a full accuracy report.
- **Three operation modes** — `--symlink` (non-destructive preview), `--copy`,
  and `--move` (with mandatory confirmation).
- **FAT32 output** — `--fs fat32` sanitises filenames for CDJ USB drives.
- **JSON report** — machine-readable summary of duplicates, needs-review list,
  and confidence bands.

---

## Installation

```
cargo build --release
```

Requires Rust 1.75+. No system libraries needed — everything is pure Rust.

The binary lands at `target/release/arion`.

---

## Quick start

```sh
# Preview what the organised library would look like (nothing is touched)
arion ~/Music --output ~/Music-organised --layout artist-album

# Copy and organise, filling in missing BPM tags along the way
arion ~/Music --output ~/Music-organised --layout genre-bpm \
      --op-mode copy --analyse-bpm

# Full run on multiple input paths, write a JSON report
arion ~/Music /Volumes/USB/Tracks \
      --output ~/Music-organised --layout artist-album \
      --op-mode copy --report report.json
```

No `--output` or `--layout`? Run with `--interactive` and arion prompts for them.

---

## Usage

```
arion [OPTIONS] <INPUT>...
```

### Inputs

| Argument | Description |
|---|---|
| `INPUT...` | One or more files or directories to scan (recursive) |

### Output & layout

| Flag | Default | Description |
|---|---|---|
| `-o, --output <DIR>` | — | Destination directory |
| `-l, --layout <LAYOUT>` | — | Directory structure (see below) |
| `--naming <NAMING>` | `build-from-tags` | `build-from-tags` or `preserve` |
| `--op-mode <MODE>` | `symlink` | `symlink`, `copy`, or `move` |
| `--fs <FS>` | `default` | `default` or `fat32` |
| `--zip-mode <MODE>` | `keep` | `keep` or `extract` |

**Layout presets**

| Value | Structure |
|---|---|
| `flat` | All files in one directory |
| `artist-album` | `Artist/Album/files` |
| `album-artist` | `Album/Artist/files` |
| `genre-bpm` | `Genre/120-125 BPM/files` |
| `playlist` | `Genre/files` |

### Deduplication

| Flag | Default | Description |
|---|---|---|
| `--threshold <N>` | `0.90` | Chromaprint similarity threshold (0.0–1.0) |

Lower threshold → more duplicates found (and more false positives).
Raise toward `1.0` for exact-copy-only detection.

### BPM analysis

| Flag | Description |
|---|---|
| `--analyse-bpm` | Detect BPM for tracks missing a BPM tag |
| `--write-tags` | Write detected BPM back into file tags (in-place, requires `--analyse-bpm`) |
| `--traktor-library <FILE>` | Path to `collection.nml`; Traktor's beat-grid BPMs take priority over detection |

When `--traktor-library` is omitted, arion searches
`~/Documents/Native Instruments/` automatically.

**Detection algorithm:** onset-strength envelope (half-wave-rectified RMS flux)
→ autocorrelation → half-time correction. The correction doubles the BPM when
the detector has locked onto a kick-to-kick half-period (common when the kick
falls only on beats 1 and 3) and the doubled tempo falls in [110, 175] BPM with
sufficient autocorrelation evidence.

### BPM accuracy testing

```sh
arion <INPUT>... --output /tmp/x --layout flat --bpm-test
```

Runs BPM detection on every file (regardless of existing tags) and prints a
comparison table plus accuracy statistics. Exits before the organise phase.

Ground-truth priority: **Traktor beat-grid BPM** → file tag BPM → AcoustID/MusicBrainz.

| Flag | Description |
|---|---|
| `--bpm-test` | Enable test mode |
| `--traktor-library <FILE>` | Use Traktor as primary reference (auto-detected if present) |
| `--acoustid-key <KEY>` | Also look up files with no tag via AcoustID → MusicBrainz |

Free AcoustID keys: <https://acoustid.org/login>

Example output:

```
File                                         Truth BPM  Detected   Error  Source
---------------------------------------------------------------------------------
Daft Punk - One More Time.mp3                      128       128    +0.0  traktor
Faithless - Insomnia (Original Mix).mp3            138       138    +0.0  traktor
Leftfield - Leftism.flac                           92        93    +1.0  tag
...

================================================================
BPM Test Summary
================================================================
  Files scanned           : 1342
  Ground truth breakdown:
    Traktor library       : 1198
    File tags (no Traktor): 144
  Detection rate          : 1331/1342 (99.2%)

  Accuracy vs ground truth (1342 comparable files):
    Exact match  (< 0.5)  :   934 (69.6%)
    Within ±1 BPM         :  1128 (84.1%)
    Within ±2 BPM         :  1247 (92.9%)
    Within ±5 BPM         :  1309 (97.5%)
    Double/half-time off  :     8 ( 0.6%)
    Mean absolute error   :  0.87 BPM
    RMSE                  :  2.14 BPM

  Largest errors (top 10):
    ...
```

### Other flags

| Flag | Description |
|---|---|
| `--report <FILE>` | Write a JSON report to this path |
| `-v, --verbose` | Debug logging to stderr |
| `-i, --interactive` | Wizard mode — prompts for missing options |

---

## Supported formats

MP3, FLAC, AAC (M4A/MP4), OGG Vorbis, WAV, and ZIP archives containing MP3+G
karaoke pairs. CDG sidecars are recognised and kept alongside their audio file.

---

## How deduplication works

1. Every audio file is decoded to mono PCM and fingerprinted with Chromaprint.
2. Fingerprints are compared pairwise using alignment-aware segment matching,
   which handles tracks with different intros/outros or DJ edits.
3. Pairs above `--threshold` are grouped. Within each group the *canonical* copy
   is chosen by quality score (bitrate, lossless format, CDG sidecar presence).
4. Duplicates are excluded from the output; only the canonical copy is organised.

SHA-256 is used as a fallback for files too short to fingerprint reliably (< 8 s).

---

## JSON report

Pass `--report out.json` to write a structured summary:

```json
{
  "files_scanned": 3142,
  "duplicate_groups": 47,
  "duplicate_files": 63,
  "needs_review": [...],
  "confidence_bands": {
    "high":   31,
    "medium": 12,
    "low":     4
  }
}
```

`needs_review` lists files with missing critical tags (artist, title) or
advisory gaps (missing genre or BPM).

---

## Traktor integration

Arion reads the Traktor `collection.nml` XML file directly — no Traktor install
required at run time. It extracts the beat-grid BPM (stored with microsecond
precision) and the absolute file path from each analysed track.

Paths on external drives are resolved via `/Volumes/<name>/...`. If a drive is
not mounted, those entries are simply skipped.

The NML file is parsed with a streaming XML reader; a library of 10 000 tracks
loads in under a second.
