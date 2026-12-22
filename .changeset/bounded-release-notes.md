---
openbudget: ci
---

# Keep large GitHub releases within the notes limit

The release gate links to the full developer and user notes at the released commit when the developer notes exceed 120,000 bytes. To repair the original v1.0.0 publication, dispatch the release workflow on main with `recover_1_0_0` enabled. After publication succeeds, rerun the original failed release job on the tagged push to start store preflights.
