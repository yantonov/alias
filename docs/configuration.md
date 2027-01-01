[Documentation](index.md)

# Configuration

The wrapper reads `config.toml` and then `override.toml` from its own directory, regardless of the working directory. Give each wrapped tool a separate directory if it needs its own settings.

On first launch the wrapper tries to create a sample `config.toml` with the detected target’s absolute path. Changing directories or updating `PATH` then leaves the saved target unchanged. Remove the `executable` entry to resume lookup on each run. If the directory is read-only, the wrapper can still forward commands. Run the wrapper with `--aliases` to check the configuration.

If several processes start the wrapper for the first time together, each may try to create `config.toml`. To avoid competing writes, run the wrapper once before starting parallel jobs or provide the file in advance.

## Choose a target

Put top-level settings before the first TOML table header.

| Setting | When to use it |
| --- | --- |
| Omit `executable` | Find the same program name later on `PATH`. Keep the wrapper first. On Unix, lookup skips files with no execute bits set. |
| `executable = "/usr/bin/git"` | Select a specific binary. Substitute the absolute path on your machine. |
| `executable = "${HOME}/tools/bin/git"` | Expand an environment variable in the path. |
| `run_as_shell = true` | Run a shell script as the target. The wrapper passes the script path as the first argument to `SHELL`, followed by the target arguments. This also applies when forwarding standalone `--help`, `--version` and `--aliases`. |

A bare name such as `executable = "git"` can resolve to the wrapper itself. The wrapper rejects that configuration before launching the target. Omit `executable` to search after the wrapper on `PATH`, or specify the target’s absolute path.

By default the wrapper launches the target directly. On Windows, use TOML literal strings for paths such as `executable = 'C:\Program Files\Git\bin\git.exe'` to preserve backslashes.

## Alias types

The `alias` key must be a table. Each entry must be a string defining an alias or a table defining a group. For example, `st = false` is invalid.

The wrapper checks each file before merging, so an override cannot hide an invalid entry in `config.toml`. A type error stops the wrapper with exit code 1 and identifies the file, full key, expected types and actual type.

## Override one command locally

Suppose the shared `config.toml` contains a group.

```toml
[alias.review]
recent = "log --oneline -5"
files = "diff --name-only"
```

To show more history on your machine, put this in `override.toml`.

```toml
[alias.review]
recent = "log --oneline -20"
```

The wrapper merges tables recursively. The local value wins for `git review recent`, while `git review files` still uses the shared definition. Use `git --aliases` to inspect the merged tree.

An override can redefine an alias or add entries to a group. If the same key names an alias in one file and a group in the other, the wrapper exits with code 1 before running any command. The error identifies the full key and its type in each file. Rename one entry or use the same type in both files.
