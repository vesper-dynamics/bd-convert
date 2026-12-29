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

## Content-first application design

One compact draggable header holds Add files and Add folder, window controls
and the familiar hamburger menu. Quality, output destination and queue clear
live in the anchored menu; current quality and destination remain visible in
the status area. Convert only appears after review; running conversion retains
Cancel and close guards. Full checks, actual private menu open/dismiss,
read-only review and conversion of four silent fixtures passed with original
hashes unchanged. Physical picker and narrow-window behavior remain unverified.
