# Arion — TODO

## Known issues / false positives
- [ ] Investigate "Before He Cheats (Flip & Fill Remix)" matching "Need To Feel Loved
      (Seb Fontaine Mix)" at 0.914 medium confidence — likely a shared sample or
      structural breakdown that fools Chromaprint. May need a minimum matched-segment
      duration increase, or a secondary artist+title mismatch guard at medium confidence.

## Metadata enrichment
- [ ] **AcoustID fingerprint encoding is broken** — the custom `encode_fingerprint`
      implementation in `src/bpm/acoustid.rs` produces fingerprints that AcoustID
      rejects with HTTP 400 "invalid fingerprint".  The hand-rolled Chromaprint
      bit-packing (XOR-delta + exception-aware 3-bit coder + base64url) does not
      match what the API expects.  Fix: use `rusty-chromaprint`'s own serialisation
      (if exposed) or call the reference `fpcalc` tool for encoding, rather than
      reimplementing the compressor from scratch.  Genre lookup currently falls back
      to MusicBrainz text search, which works but is less accurate.

- [x] **BPM analysis** — `--analyse-bpm` flag decodes audio and runs onset-envelope
      + autocorrelation beat detection (pure Rust, no new deps).  Results are stored
      in `TrackMeta::bpm` so they flow into the organiser and report.
      `--write-tags` writes the detected BPM back into each file's tags via lofty.

- [x] **Genre lookup via AcoustID + MusicBrainz** — `--lookup-genre` flag submits
      Chromaprint fingerprints to AcoustID, resolves a MusicBrainz Recording ID,
      then queries MB for genre + subgenre data.
        - GENRE tag written as `"Drum And Bass - Liquid, Neurofunk"` (opt-in via `--write-tags`)
        - `--genre-depth N` controls folder depth in genre-based layouts (1 = Genre/, 2 = Genre/Subgenre/)
        - Results cached at `~/.cache/arion/genre_cache.json` keyed by MBID
        - Rate-limited: 400 ms after AcoustID, 1 100 ms after MusicBrainz

## Report / UX
- [ ] The JSON `needs_review` list has 2,760 entries on the test library, mostly just
      missing BPM or genre. Consider splitting into severity tiers:
        - `critical`: missing artist or title (244 files) — can't be organised properly
        - `advisory`: missing genre or BPM only — organiser still works, tags just incomplete
- [ ] Interactive review mode: after a dry-run, offer a TUI (using `ratatui`) to step
      through duplicate groups and confirm/reject each one before committing.

## Correctness
- [ ] Verify the resolver correctly prefers the copy with a CDG sidecar when all
      quality scores are equal — add a unit test with fixture files.
- [ ] Test ZIP karaoke extraction end-to-end (no karaoke ZIPs in current test library).
- [ ] `--move` mode cross-device fallback (EXDEV) — write an integration test using
      two `tempfile` directories on the same volume to exercise the copy+delete path.
