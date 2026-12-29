# OpenBudget on the command line

`openbudget` signs you in, connects the AI app you already use, and reads and
adds to your budget from a terminal. It is one file and needs nothing else.

```sh
openbudget login               # sign in with your browser
openbudget connect             # see which AI apps here can use OpenBudget
openbudget connect claude-code # add it to one of them
openbudget add 12.50 Tesco --envelope Groceries
```

The desktop app has the command inside it. To use it from any terminal, open
**More → Connected AI apps** in the app, copy the line under **Use OpenBudget in
your terminal** and paste it once:

| System  | What the line does                                                                                                 |
| ------- | ------------------------------------------------------------------------------------------------------------------ |
| macOS   | Links the command into `/usr/local/bin`. It asks for your password.                                                |
| Linux   | Links the command into `~/.local/bin`. If it isn't found, sign out and back in, or add that folder to your `PATH`. |
| Windows | Adds the app's folder to your own `Path`. Paste it into PowerShell, not `cmd.exe`.                                 |

On a Mac, move OpenBudget to an Applications folder first: the line names the
place the app is in. The Mac App Store app does not have the command.

It talks to `https://openbudget.fun` unless you name another server with
`--server` or `OPENBUDGET_SERVER`. After you sign in to another server, that
one is used until you sign out of it.

## Install

Each [release](https://github.com/openbudgetfun/openbudget/releases) that includes
the command has these files:

| Computer            | File                                                             |
| ------------------- | ---------------------------------------------------------------- |
| Mac (Apple silicon) | `openbudget-aarch64-apple-darwin-v<version>.tar.gz`              |
| Mac (Intel)         | `openbudget-x86_64-apple-darwin-v<version>.tar.gz`               |
| Linux (x86-64)      | `openbudget-x86_64-unknown-linux-musl-v<version>.tar.gz`         |
| Linux (ARM)         | `openbudget-aarch64-unknown-linux-musl-v<version>.tar.gz`        |
| Windows (x86-64)    | `openbudget-x86_64-pc-windows-msvc-v<version>.zip` or `.tar.gz`  |
| Windows (ARM)       | `openbudget-aarch64-pc-windows-msvc-v<version>.zip` or `.tar.gz` |

The checksums are in a `.sha256` and a `.sha512` file of the same name without
the archive's extension. The [desktop app](desktop.md) has the command inside it.

Unpack it and put `openbudget` in a folder on your `PATH`. To check that a file
was built by this repository:

```sh
gh attestation verify <file> --repo openbudgetfun/openbudget
```

## Sign in

`openbudget login` opens your browser on OpenBudget's connect screen. You
choose there what this computer may do:

| Level     | On the connect screen | What it allows                                    |
| --------- | --------------------- | ------------------------------------------------- |
| `read`    | Read only             | Read budgets, accounts and transactions.          |
| `propose` | Suggest changes       | Also make suggestions that wait for you. Default. |
| `write`   | Full control          | Also change data. `openbudget add` needs this.    |

Ask for another level with `--level`, such as `openbudget login --level write`.
Signing in again replaces the earlier sign-in.

On a computer with no browser, make an access token in OpenBudget under
**More → Connected AI apps** and send it on standard input. A token is never
an argument, because other programs and your shell's history can read those.

```sh
openbudget login --token-stdin < token.txt
```

`openbudget status` shows who is signed in, where, and at which level.
`openbudget logout` ends the sign-in on the server and forgets it here. An
access token is only forgotten here: revoke it in OpenBudget.

### Where the sign-in is kept

It goes in the system's keychain: Keychain on macOS, the Secret Service on
Linux or the Credential Manager on Windows. Where there is none, it goes in
`credentials.json`, in `~/.config/openbudget` (`%LOCALAPPDATA%\openbudget` on
Windows, which stays on that computer), which only you can read. `login` and `status` say which. Set
`OPENBUDGET_CREDENTIAL_STORE=file` to use the file anyway.

A sign-in is sent only to the server that gave it, never over plain `http`
except to a server on this computer, and never to an address the server
redirects to.

## Connect an AI app

`openbudget connect` lists the AI apps it finds on this computer.
`openbudget connect <app>` adds OpenBudget to one:

| App           | How it is added                                                 |
| ------------- | --------------------------------------------------------------- |
| `claude-code` | Its own command, `claude mcp add`                               |
| `codex`       | Its own command, `codex mcp add`, or `~/.codex/config.toml`     |
| `opencode`    | Its own command, `opencode mcp add`                             |
| `gemini`      | Its own command, `gemini mcp add`                               |
| `cursor`      | `~/.cursor/mcp.json`                                            |
| `vscode`      | `mcp.json` in the default VS Code profile                       |
| `claude`      | Steps for Claude on the web. The desktop and phone apps follow. |
| `chatgpt`     | Steps for ChatGPT on the web                                    |

It shows the change and asks first, keeps every other setting, and copies the
file beside itself before anything changes. `--print` shows the change without
making it, and `--yes` makes it without asking.

Only the server's address goes in the app's settings. The app then signs in
for itself, with its own level, and appears under **More → Connected AI apps**.

### Apps that only start local commands

`openbudget mcp` is an MCP server on standard input and output. It passes each
call to the server with this computer's sign-in and level. Give the app this
command:

```json
{
  "mcpServers": {
    "openbudget": { "command": "openbudget", "args": ["mcp"] }
  }
}
```

## Your budget

| Command                                     | What it does                                                 |
| ------------------------------------------- | ------------------------------------------------------------ |
| `openbudget budgets`                        | Lists your budgets. `--use NAME` remembers one.              |
| `openbudget accounts`                       | Lists accounts and balances. `--closed` adds closed ones.    |
| `openbudget envelopes`                      | Shows this month's plan, or another with `--month 2026-12`.  |
| `openbudget transactions [TEXT]`            | Searches transactions, with `--from`, `--to` and `--limit`.  |
| `openbudget add AMOUNT PAYEE`               | Adds one transaction, dated today unless you add `--date`.   |
| `openbudget tools [NAME]`                   | Lists every tool your level allows, or one tool's arguments. |
| `openbudget call TOOL --args '{…}'`         | Runs any of them. `--args -` reads the JSON from stdin.      |
| `openbudget completions bash\|zsh\|fish\|…` | Prints a completion script for your shell.                   |

With more than one budget, name one with `--budget` or remember one with
`openbudget budgets --use NAME`.

`add` records money out. Add `--income` for money in, `--account` when more
than one account is in your plan, and `--note` for a private note. Names must
match in full, in upper or lower case. No OpenBudget tool can suggest a
transaction, so below Full control `add` stops and says how to raise the level.

## In scripts

`--json` prints the server's own answer. Amounts there are whole minor units:
`-1250` in GBP is £12.50 out. Tables have colour only on a terminal, and never
when `NO_COLOR` is set.

| Exit code | Meaning                                                 |
| --------- | ------------------------------------------------------- |
| 0         | Done                                                    |
| 1         | It could not be done, or the server refused             |
| 2         | The command was written wrong                           |
| 3         | You need to sign in                                     |
| 4         | Your sign-in's level is too low                         |
| 5         | The server could not be reached, or its answer was lost |

**Do not simply run `add` again after exit code 5.** When the connection drops
after the request was sent, the server may have added the transaction without
being able to say so, and running it again would add it twice. The message says
when that is possible. Look first, such as with `openbudget transactions --json`.
The same goes for `call` with a tool that changes data. Commands that only read
are safe to run again.

`openbudget --version` prints the OpenBudget release it came from.
