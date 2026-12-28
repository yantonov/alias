[Documentation](index.md)

# Execution flow

Trace `git review files HEAD` using the [group example](aliases.md). The key boundary is `CallContext`, the executable and argument vector shared by dry run and normal execution.

1. [Startup](../src/main.rs) checks the nesting limit and builds the [environment](../src/environment/mod.rs). The wrapper name identifies the program to look for. The arguments start with `review`.
2. [Configuration](../src/config/mod.rs) reads and merges the two TOML files. A loading error goes to the error handler before command dispatch.
3. `get_handler` selects a special handler only for a single argument equal to `--aliases`, `--version` or `--help`. For example, `git log --help` follows the default path.
4. The [default handler](../src/handler/default.rs) [resolves the target](../src/handler/mod.rs) and checks for a self-reference. Then `resolve_alias` returns the expansion and a count of two consumed words. The handler appends `HEAD` to produce `diff`, `--name-only`, `HEAD`.
5. With `ALIAS_DRY_RUN` set, the handler prints the context and returns. Otherwise the [process module](../src/process/mod.rs) sets the child depth, starts the command and propagates its exit code.

## Verify a change

Use the [CLI tests](../tests/cli.rs) to check what crosses the process boundary. For example, this test checks the order of expanded and caller-supplied arguments.

```sh
cargo test --test cli a_regular_alias_is_expanded_ahead_of_the_remaining_arguments -- --exact
```

Check that one test ran. See the [contributor instructions](../AGENTS.md) for the full verification workflow.
