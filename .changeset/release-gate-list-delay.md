---
openbudget: ci
---

# Wait briefly for GitHub to list a new release

After publication, the release gate rechecks an absent release up to ten times, three seconds apart, so GitHub's delayed release list does not fail a successful publication and skip downstream store jobs. Drafts, conflicting releases and API errors still fail immediately.
