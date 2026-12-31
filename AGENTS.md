# Working on bd-convert

Convert FLAC to MP3 in reviewed batches.

Follow the [shared rules](../baby-dragon/AGENTS.md). [HANDOFF.md](HANDOFF.md) says what is true now.

**Start in** [docs/architecture.md](docs/architecture.md).

**Rules here**

- Every conversion needs an explicitly reviewed destination.
- No hidden writes to source media, overwrites, network use or unsafe code.
- Fixtures are silent and synthetic.
