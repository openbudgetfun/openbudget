---
openbudget: ci
---

# Attach the command line to each published release

After a release is published, GitHub builds `openbudget` for macOS (Apple silicon), Linux (x86-64 and ARM, static) and Windows, and attaches `openbudget-<target>-v<version>.tar.gz` (`.zip` on Windows) with a `.sha256` file beside each one and a build attestation. The run can also be started by hand for an existing release. It never replaces a file that is already attached.
