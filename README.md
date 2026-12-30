<div align="center">
  <img src="assets/repo-mark.svg" width="96" alt="Baby Dragon Convert mark">
  <h1>Baby Dragon Convert</h1>
  <p>Native audio conversion for Vesper Linux. LAME V0 by default.</p>
  <img src="assets/screenshots/main.png" width="960" alt="Converter showing four synthetic FLAC tracks awaiting reviewed conversion">
</div>

## Convert an album

A focused GPUI batch converter using FFmpeg's libmp3lame encoder.

- **MP3 V0** (highest-quality LAME VBR) is selected by default; V2 and
  320/256/192 kbps constant-bitrate options are available in the hamburger menu.
- Add individual files or recursively select album folders. Supported
  inputs include FLAC, WAV, AIFF, M4A, AAC, Ogg, Opus, APE and WavPack.
- Convert beside the originals or choose an existing destination directory in the menu.
- Review destinations first. Conflicts and existing outputs are skipped.
- Standard tags, ID3v2.3 and embedded JPEG/PNG covers are carried over.
  Standard MP3 sample rates are retained; incompatible rates are resampled.
- Per-file status, progress, cancellation and a virtualized batch list.
  Original audio files are never overwritten or removed.

## Build and try

Use the pinned Baby Dragon sibling checkout and system FFmpeg (with ffprobe
and libmp3lame). Native GPUI requires the usual Baby Dragon development
libraries. No encoder bundles are downloaded.

```sh
cargo build --locked
./target/debug/bd-convert
# Select files/folders, set output, review and explicitly Convert.
./target/debug/bd-convert --cli /path/to/album
# Preview only. To apply after reviewing:
./target/debug/bd-convert --cli --apply --preset v0 /path/to/album
```

An output directory must already exist. The alternate directory mode flattens
the reviewed selection, rejecting collisions rather than renaming anything.
MP3 is lossy; do not treat it as a replacement for the FLAC archive.
Some metadata formats and non-JPEG/PNG artwork cannot be represented by MP3.
Unsupported cover formats are refused instead of silently discarding artwork.

## Verification

`./scripts/check` verifies the core, CLI preview, native headless conversion,
actual encoded MP3 codec/duration/sample rate/tags, byte-identical cover and
source preservation. `./scripts/visual-smoke` clicks through review and
conversion of a private four-track silent fixture: the image above is real.
No personal media or physical audio is used.

[Architecture](docs/architecture.md) · [Roadmap](ROADMAP.md) ·
[Handoff](HANDOFF.md) · [License](LICENSE)
