# OpenBudget repository instructions

## Images and review evidence

- Only commit images or binary visuals that the application uses at runtime. Never commit screenshots, documentation illustrations, PR evidence or debugging captures, even temporarily in a feature commit. Keep captures outside the working tree.
- Use fabricated data for examples and test captures. Check for private information before uploading.
- Use the [documented GitHub CLI attachment workflow](https://docs.github.com/en/github-cli/github-cli/attaching-files-with-github-cli) for review evidence. For an existing PR, use `gh pr edit <number> --attach <path>` and repeat `--attach` for each file.
- Copy the GitHub-hosted attachment URLs from the updated PR into the PR description and any repository Markdown that references the evidence. Verify that each image loads and renders. Do not use Git blobs, raw repository URLs or third-party hosting for evidence.
- If an upload fails, preserve the local files and report the blocker. Do not commit them as a fallback.
