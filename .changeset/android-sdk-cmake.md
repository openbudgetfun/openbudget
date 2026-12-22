---
openbudget: fix
---

# Restore Android store builds with a published CMake package

The Play and Solana signing jobs now install CMake 3.31.6 from the stable
Android SDK channel. The previous pin was unavailable on Linux, so setup
stopped before either job could sign a build.
