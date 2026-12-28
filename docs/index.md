# Alias documentation

The wrapper takes the name of a CLI program, expands a matching command prefix, and passes the remaining arguments to the real program.

## Try an alias

Follow the [installation instructions](../README.md#installation) for a wrapper named `git`. Put the wrapper directory before the real Git directory on `PATH`. Add this entry to the wrapper's `config.toml`, reusing the existing `[alias]` table if present.

```toml
[alias]
recent = "log --oneline -5"
```

In a POSIX shell, preview the arguments without starting Git.

```sh
ALIAS_DRY_RUN=1 git recent -- README.md
```

Look for these lines below the path to the real Git binary.

```text
argv:
  [1] log
  [2] --oneline
  [3] -5
  [4] --
  [5] README.md
```

In a Git repository, run `git recent -- README.md` to see up to five commits that touched the file.

## Guides

| Task | Read |
| --- | --- |
| Choose the target, run a script or override shared settings | [Configuration](configuration.md) |
| Define subcommands, quote arguments or invoke a shell | [Alias expansion](aliases.md) |
| Diagnose an unexpected command, missing shell or loop | [Troubleshooting](troubleshooting.md) |
| Trace a command through the Rust code | [Execution flow](execution.md) |

For a complete TOML example, see the [sample configuration](sample_config.toml).
