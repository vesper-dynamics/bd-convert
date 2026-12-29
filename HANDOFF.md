# Development checkpoint · 0.5.0-dev

Initial converter deliberately focuses on MP3 with LAME V0 default, V2 and
three CBR presets. A real silent FLAC fixture with six standard tags and
PNG cover converted through the native GPUI review/apply path; codec,
duration, 44.1kHz sample rate, tags and byte-identical artwork passed.
Original SHA-256 unchanged; CLI preview created nothing, existing output
refused and temporary directories removed. Private actual nested Wayland
pointer clicks reviewed and converted four tracks with unchanged original
hashes. Screenshot from that run. No user media, audio, host install or
desktop session touched. Tests and strict Clippy/doc checks passed.

Current scope: sequential encoding, flat selected output folder, ID3v2.3
standard tags, JPEG/PNG embedded art, MP3-only output. Other input codecs
depend on FFmpeg and need broader fixture coverage; physical picker and
long-running cancellation need testing.
