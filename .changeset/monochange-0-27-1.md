---
openbudget: chore
---

# Update the release tooling to monochange 0.27.1

Pin the development shell's monochange CLI to 0.27.1 on its own Nixpkgs input so release validation and planning use the new version without changing other tools, and keep the release versioning fixture running against it.
