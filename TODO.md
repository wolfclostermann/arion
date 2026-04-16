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

- [ ] **Reconsider the entire online-service genre detection approach** — querying
      AcoustID, MusicBrainz, and Last.fm in sequence is fragile: sparse community
      data, API/page discrepancies, MBID drift between services, title normalisation
      edge cases, and strict rate limits all compound.  A local audio-analysis
      approach is likely more reliable and faster for large libraries.
      **Suggested alternative**: adopt or reimplement the logic from
      https://github.com/WB2024/Essentia-to-Metadata, which uses the Essentia
      audio analysis library to classify genre directly from the audio signal.
      This would remove the dependency on external APIs entirely and work
      offline.  Keep the MusicBrainz text-search path as a supplementary
      source for tracks where Essentia confidence is low.

- [ ] **Last.fm as a third genre source** — after AcoustID → MusicBrainz, fall back
      to Last.fm `track.getTopTags` using artist + title.  Findings from manual testing:
        - Look up by MBID is unreliable: Last.fm stores its own divergent MBIDs that
          don't match MusicBrainz canonical IDs, so MBID-based lookups silently miss.
        - Title normalisation needed: Last.fm uses `Hey Now - Arty Remix` (dash) where
          files/MB use `Hey Now (Arty Remix)` (parentheses).  Need the same
          strip-parenthetical + dash-variant retry logic as the MB text-search path.
        - API vs page discrepancy: `track.getTopTags` can return empty even when tags
          are visible on the Last.fm web page (confirmed for London Grammar - Hey Now
          Arty Remix).  Root cause unknown — possibly a Last.fm sync lag or API bug.
          Scraping the page works but is fragile.  May need to file a Last.fm API bug
          report or accept reduced coverage for affected tracks.
        - API key stored in `~/.config/arion/config.toml` as `lastfm_key`.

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
