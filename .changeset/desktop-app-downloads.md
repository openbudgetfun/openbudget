---
openbudget: ci
---

# Attach the desktop apps to each published release

Each release now carries the desktop app beside the `openbudget` command, all attached in one step once every file has been built and installed:

- macOS (Apple silicon): `.tar.gz` with the OpenBudget app, not yet signed by Apple
- Linux (x86-64 and ARM): `.tar.gz` and `.deb`
- Windows (x86-64): `.zip` and an installer that needs no administrator

The command gains Intel Macs, Windows on ARM and a `.tar.gz` for Windows. Checksums move to one `.sha256` and one `.sha512` for each target, named without the archive's extension. The `cli-downloads` workflow is now `downloads`.
