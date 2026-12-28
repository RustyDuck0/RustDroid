# Status
**Not compiled, not tested.**

Written: catalog parsing and validation, Apple host allowlist, resume/retry/416/cancel, storage check, SHA-1 verification, CLI, tests, CI.
Not started: Android app, JNI, IPSW inspection, kernel, graphics, audio, input.

## Limitations
- The host allowlist and catalog URL are not confirmed against live Apple data.
- Only the current restore image per device; non-HTTPS entries are rejected.
- No lock: do not run two downloads to the same destination.
- A leftover `.part` is hashed before resuming, which takes time for large files.
- Cancel can wait up to 30 s on a stalled read.
