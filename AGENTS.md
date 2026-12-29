# Work on bd-convert

Read docs/architecture.md and HANDOFF.md. Keep modules small and use bd-gui.
No unsafe, hidden writes to source media, overwrites, network, or host changes.
All conversion requires explicit reviewed destinations. Run ./scripts/check
and private visual-smoke, use synthetic silent fixtures only. Commit with
Agent and Requested-by trailers.
