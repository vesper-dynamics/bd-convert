# Architecture

- `plan.rs`: bounded, local-only selection, skips symlinks and unsupported
  extensions; read-only source identity and exact no-clobber destination plan.
- `convert.rs`: literal argv, fixed /usr/bin/ffmpeg and ffprobe, local file
  protocol and allowed input formats. LAME V0 default. Preserves representable
  standard tags and copies attached JPEG/PNG artwork. Private temporary file
  in the selected destination, codec/duration/cover-count validation, source
  identity recheck, sync, atomic hard-link publication if target is vacant.
  No overwrite, rename of source, deletion of source, or network access.
- `view.rs`: virtualized queue, explicit review and conversion buttons,
  bounded process ownership, per-file state and progress, cancel flag.
  Closing during conversion cancels and blocks close until the child exits.
- `view/chrome.rs`: unified titlebar, queue actions and anchored conversion options.
- `main.rs`: native app and CLI preview-by-default path sharing the same core.

One encoder at a time, with no retained history. If a conversion fails or is
cancelled, its private temporary directory is removed; already published
files remain. Filesystem hard-link support is required for atomic publication.
Linux system-installed FFmpeg is trusted to decode input (not sandboxed).
