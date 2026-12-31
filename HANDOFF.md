# bd-convert · handoff

Updated 2026-12-31.

## True now

- Converts FLAC to MP3 with LAME: V0 by default, V2 or three fixed rates.
- Keeps standard tags and cover art. Never overwrites; the CLI previews first.

## Broken or untested

- Other input formats depend on FFmpeg and lack fixtures.
- Cancelling a long batch and narrow windows are untested.
- One file at a time, into one flat folder.

## Next

- Test cancellation part way through a batch.
