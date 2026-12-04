# v3

Spicetify v3 monorepo — a customization framework for the Spotify desktop client.

## Installation (windows only)

> A previous Spicetify v2 installation should be removed or backed up first.
>
> Only the standalone Spotify desktop client is supported. Microsoft Store Spotify is not supported.

Download the latest installer from [releases](https://github.com/veryboringhwl/app/releases) (`installer-<version>-windows-x64.exe`) and run it.

```sh
spicetify sync
spicetify apply
```

Then extract and run these commands in powershell:

```sh
cd modules
bun run fetch --spotify 1.3.12
bun run build
bun run enable
```

## Building from Source

### Prerequisites

- [Rust](https://www.rust-lang.org/tools/install)
- [Bun](https://bun.sh/)
- Spotify desktop client `1.3.12` or newer

### 1. App

```sh
cd app && cargo build --release
```

Copy the binary to your Spicetify bin directory:

| Platform      | Path                                         |
| ------------- | -------------------------------------------- |
| Windows       | `%LOCALAPPDATA%\Spicetify\bin\spicetify.exe` |
| macOS         | `~/Library/Application Support/spicetify/bin/spicetify` |
| Linux         | `~/.config/spicetify/bin/spicetify`          |

### 2. Initialize

```sh
spicetify init
```

### 3. Hooks

Windows only

```sh
cd hooks && bun run install
```

Output is written to your Spicetify directory under `hooks/` (`spicetify config spicetify-dir`).

### 4. Modules

```sh
cd modules
bun run fetch --spotify 1.3.12
bun run build
bun run enable
```

To install a module from a local directory, use `spicetify pkg install <name>@<version> <path>` then `spicetify pkg enable <name>@<version>`. Remote catalog installs use the same two actions; there are no separate fast paths.

## Daemon development

The Windows loader locks a running executable, so the daemon cannot be replaced in place. Do not overwrite the installed binary during development. Stop the auto-start service once:

```sh
spicetify daemon uninstall
```

Build and start the dev daemon:

```sh
bun app/scripts/dev.ts
```

It builds into `app/target/dev` and starts that binary through the dev CLI. Reinstall auto-start when finished:

```sh
spicetify daemon install
```


