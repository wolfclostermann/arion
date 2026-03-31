# Arion — TODO

## Known issues / false positives
- [ ] Investigate "Before He Cheats (Flip & Fill Remix)" matching "Need To Feel Loved
      (Seb Fontaine Mix)" at 0.914 medium confidence — likely a shared sample or
      structural breakdown that fools Chromaprint. May need a minimum matched-segment
      duration increase, or a secondary artist+title mismatch guard at medium confidence.

## Metadata enrichment
- [ ] **BPM analysis** — ~1,400 files in test library are missing BPM tags.
      Add `--analyse-bpm` flag that decodes audio and runs a beat-detection algorithm
      (look at `bpm-tools` bindings, or a pure-Rust onset-detection approach).
      Write the result back to the file's tags (opt-in, requires `--write-tags`).

- [ ] **Genre lookup via AcoustID + MusicBrainz** — we already compute Chromaprint
      fingerprints; submit them to the AcoustID web service (acoustid.org/webservice)
      to get a MusicBrainz Recording ID, then query the MusicBrainz API for genre
      tags / folksonomy tags. Needs:
        - `--acoustid-key <API_KEY>` flag (free key from acoustid.org)
        - HTTP client crate: `ureq` (sync, lightweight, no async runtime needed)
        - Rate-limit to 3 req/s per AcoustID ToS
        - Cache results to avoid re-querying on subsequent runs (simple JSON sidecar
          or SQLite via `rusqlite`)
        - Optionally write genre back to file tags with `lofty` (opt-in)
        - Also pulls corrected artist/title/album — helps fix the "Unknown Artist" files
        - AcoustID → MusicBrainz is the right stack: fingerprints already computed,
          free API, no OAuth, covers genre + full tag correction in one flow.
          POST fingerprint + duration to api.acoustid.org, get MB Recording ID,
          then GET musicbrainz.org/ws/2/recording/{id}?inc=genres+tags for genre.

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
