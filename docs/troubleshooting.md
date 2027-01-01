[Documentation](index.md)

# Troubleshooting

## The wrong command runs

1. Check which executable starts with `type -a git` in Bash or `where.exe git` on Windows. The wrapper should appear first.
2. Run `git --aliases` to inspect the merged definitions. Check [local overrides](configuration.md) if a value differs from the shared file.
3. Preview the failing invocation with `ALIAS_DRY_RUN=1 git recent -- README.md` in a POSIX shell. Check the executable and each numbered argument. For a shell alias the preview shows the shell invocation.

Any value of `ALIAS_DRY_RUN`, including `0`, enables preview. Use `unset ALIAS_DRY_RUN` in a POSIX shell to restore execution. The standalone flags `--help`, `--version` and `--aliases` have their own handlers and can still invoke the target.

## Only the wrapper responds to a standalone flag

If `run_as_shell = true` and `SHELL` is unset, the wrapper answers standalone `--help`, `--version` and `--aliases` itself. It skips the target without reporting an error and exits with code 0. Ordinary commands report the missing shell and exit with code 1.

Set `SHELL` to the path of a POSIX shell and export it so the wrapper can forward these flags to the target.

## The wrapper cannot start the command

| Symptom | What to check |
| --- | --- |
| Cannot autodetect executable | Put the real program later on `PATH` or set an absolute `executable`. Even a shell alias needs target resolution to succeed. |
| Missing `SHELL` | Shell aliases and `run_as_shell` require a POSIX shell. On Windows, try Git Bash with `SHELL` exported. Regular aliases with a native target work without it. |
| Invalid Win32 application for a shell script | Set `run_as_shell = true` above the first table in the configuration. |
| Target is the wrapper itself | Check the expanded path and symlinks. Point `executable` at the real program. |
| Nesting limit reached | Follow shell commands and chained wrappers back to the repeated call. Replace a recursive definition like `st = "!git st"` with `st = "status"`. |

The wrapper passes an incremented `ALIAS_DEPTH` to children and refuses startup at depth 16. Setting a higher initial depth leaves fewer calls available.
