[Documentation](index.md)

# Alias expansion

The wrapper matches arguments from the beginning of the command. Each table under `[alias]` adds one word to the prefix. A string completes the match.

```toml
[alias]
ci = 'commit -m "work in progress"'
say = "!echo"

[alias.review]
files = "diff --name-only"
```

| Invocation | Result |
| --- | --- |
| `git ci --amend` | Git receives `commit`, `-m`, `work in progress`, `--amend` as four arguments. |
| `git review files HEAD` | Git receives `diff`, `--name-only`, `HEAD`. |
| `git review` | The group alone is incomplete. Git receives `review`. |
| `git review unknown` | No alias matches. Git receives both original words. |
| `git say "two words"` | The shell runs `echo` with one argument containing a space. |

## Quoting regular aliases

TOML decodes the string first. The wrapper then splits it on unquoted whitespace. Single or double quotes group words, and `""` supplies an empty argument. Outside single quotes, a backslash escapes the next character. An unmatched quote or trailing escape fails when the alias is used.

The wrapper appends caller arguments as received. On Unix, arguments containing invalid UTF-8 cannot match alias names, but the wrapper forwards their original bytes. Dry runs and error messages display invalid sequences as replacement characters. It expands a regular alias once, so a definition that starts with another alias name passes that name straight to the target.

## Shell commands

A leading `!` sends the rest of the string to `SHELL -c`. If the text after `!` is empty or contains only whitespace, the wrapper reports an error when you use the alias.

With extra arguments, the wrapper appends `"$@"` to the command and supplies the arguments as positional parameters. Writing `"$@"` yourself duplicates them. With no extra arguments the command runs as written.

For a pipeline, the appended arguments reach the last command. To control where they go, define a function and end the alias with its name.

```toml
[alias]
first = '!f() { git log --oneline "$@" | head -n 1; }; f'
```

Here `git first -- README.md` passes the file filter to `f`. Inside the function, `"$@"` forwards it to `git log`. The wrapper appends arguments to the final `f` invocation only.
