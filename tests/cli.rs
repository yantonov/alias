// End to end tests: they run the built wrapper, not its internals.
//
// The whole point of the program is what ends up in the target's argv, and no
// unit test can see that. Each case gets a private directory holding a copy of
// the wrapper named after the target, a config beside it, and a target program
// that prints the arguments it received, one per line.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{PoisonError, RwLock};

use tempfile::TempDir;

// Writing an executable and spawning one race with each other on linux. Between
// fork and exec a child inherits every open descriptor, so while one test is
// still writing its copy of the wrapper, another test's fork holds that
// descriptor open for writing, and executing the copy fails with ETXTBSY
// ("Text file busy"). O_CLOEXEC does not help: it closes the descriptor at exec,
// after the window that matters.
//
// Setting the files up therefore takes this lock exclusively, running them
// shares it: spawns still overlap each other freely, they just never overlap a
// write.
static EXECUTABLES: RwLock<()> = RwLock::new(());

// A copy: an integration test cannot reach process::NESTING_LIMIT, and the two
// tests on either side of the limit only mean something while the two agree.
const NESTING_LIMIT: u32 = 16;

struct Wrapper {
    // Kept alive: dropping it removes the directory the wrapper lives in.
    _directory: TempDir,
    binary: PathBuf,
    target: PathBuf,
}

impl Wrapper {
    fn fronting_argv_printer(aliases: &str) -> Wrapper {
        Wrapper::fronting(aliases, write_argv_printer)
    }

    fn fronting(aliases: &str, write_target: fn(&Path) -> PathBuf) -> Wrapper {
        let _guard = EXECUTABLES.write().unwrap_or_else(PoisonError::into_inner);

        let directory = tempfile::tempdir().expect("a temporary directory");
        let target = write_target(&directory.path().join("target-program"));

        // The wrapper takes its identity from its own file name, so the copy is
        // named after the program it fronts rather than after the crate.
        let binary = directory.path().join(executable_file_name("frontend"));
        fs::copy(env!("CARGO_BIN_EXE_alias"), &binary).expect("the wrapper binary is copied");

        let config = format!(
            "executable={}\n\n{}\n",
            as_toml_string(&target.display().to_string()),
            aliases
        );
        fs::write(directory.path().join("config.toml"), config).expect("a config beside it");

        Wrapper {
            _directory: directory,
            binary,
            target,
        }
    }

    fn run(&self, arguments: &[&str]) -> Output {
        execute(self.command(arguments))
    }

    // ALIAS_DRY_RUN and ALIAS_DEPTH are what a caller sets, SHELL is what a
    // caller may not have.
    fn run_with(&self, variable: &str, value: &str, arguments: &[&str]) -> Output {
        let mut command = self.command(arguments);
        command.env(variable, value);
        execute(command)
    }

    fn run_without(&self, variable: &str, arguments: &[&str]) -> Output {
        let mut command = self.command(arguments);
        command.env_remove(variable);
        execute(command)
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(&self.binary);
        command.args(arguments);
        // Never inherit the shell of whoever runs the tests: on windows it may
        // be missing entirely, and the value only matters to shell aliases.
        command.env("SHELL", "/bin/sh");
        command
    }
}

// Every spawn goes through here, so that no fork happens while an executable is
// being written. Shared, not exclusive: spawns may overlap each other.
fn execute(mut command: Command) -> Output {
    let _guard = EXECUTABLES.read().unwrap_or_else(PoisonError::into_inner);
    command.output().expect("the wrapper starts")
}

fn executable_file_name(stem: &str) -> String {
    if cfg!(windows) {
        format!("{}.exe", stem)
    } else {
        stem.to_string()
    }
}

// Windows paths are full of backslashes, which a toml basic string reads as
// escapes. The app has a serializer for this; a test spells it out.
fn as_toml_string(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\"))
}

fn stdout_lines(output: &Output) -> Vec<String> {
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| line.trim_end().to_string())
        .collect()
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

// The target programs. A script with no extension is not something windows can
// start, so there it is a .cmd file, and the wrapper is pointed at it by an
// explicit executable= entry rather than by autodetection.
#[cfg(windows)]
fn write_argv_printer(path: &Path) -> PathBuf {
    let target = path.with_extension("cmd");
    fs::write(
        &target,
        "@echo off\r\n\
               :loop\r\n\
               if \"%~1\"==\"\" goto end\r\n\
               echo %~1\r\n\
               shift\r\n\
               goto loop\r\n\
               :end\r\n",
    )
    .expect("a target program");
    target
}

#[cfg(unix)]
fn write_argv_printer(path: &Path) -> PathBuf {
    write_script(
        path,
        "for argument in \"$@\"; do echo \"$argument\"; done\n",
    )
}

#[cfg(windows)]
fn write_failing_target(path: &Path) -> PathBuf {
    let target = path.with_extension("cmd");
    fs::write(&target, "@echo off\r\nexit /b 3\r\n").expect("a target program");
    target
}

#[cfg(unix)]
fn write_failing_target(path: &Path) -> PathBuf {
    write_script(path, "exit 3\n")
}

fn write_nothing(path: &Path) -> PathBuf {
    path.with_extension("missing")
}

#[cfg(windows)]
fn write_nesting_printer(path: &Path) -> PathBuf {
    let target = path.with_extension("cmd");
    fs::write(&target, "@echo off\r\necho %ALIAS_DEPTH%\r\n").expect("a target program");
    target
}

#[cfg(unix)]
fn write_nesting_printer(path: &Path) -> PathBuf {
    write_script(path, "printf '%s\\n' \"${ALIAS_DEPTH}\"\n")
}

#[cfg(unix)]
fn write_script(path: &Path, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let target = path.to_path_buf();
    fs::write(&target, format!("#!/bin/sh\n{}", body)).expect("a target program");
    fs::set_permissions(&target, fs::Permissions::from_mode(0o755)).expect("an executable bit");
    target
}

#[test]
fn a_regular_alias_is_expanded_ahead_of_the_remaining_arguments() {
    let wrapper = Wrapper::fronting_argv_printer("[alias]\nco = \"checkout main\"");

    let output = wrapper.run(&["co", "topic"]);

    assert_eq!(vec!["checkout", "main", "topic"], stdout_lines(&output));
}

// The alias is split the way git splits its own.
#[test]
fn a_quoted_part_of_an_alias_arrives_as_a_single_argument() {
    let wrapper = Wrapper::fronting_argv_printer("[alias]\nci = 'commit -m \"work in progress\"'");

    let output = wrapper.run(&["ci"]);

    assert_eq!(
        vec!["commit", "-m", "work in progress"],
        stdout_lines(&output)
    );
}

#[test]
fn a_nested_group_resolves_to_the_alias_at_its_deepest_level() {
    let wrapper = Wrapper::fronting_argv_printer("[alias.docker.container]\nls = \"container ls\"");

    let output = wrapper.run(&["docker", "container", "ls", "--all"]);

    assert_eq!(vec!["container", "ls", "--all"], stdout_lines(&output));
}

#[cfg(unix)]
#[test]
fn non_utf8_arguments_reach_the_command_byte_for_byte() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let wrapper = Wrapper::fronting_argv_printer(
        "[alias]\nco = 'checkout'\nshow = '!printf \"[%s]\\n\"'\n'�' = 'wrong'",
    );
    for (prefix, expected) in [
        ("", &b"\xff\n"[..]),
        ("co", b"checkout\n\xff\n"),
        ("show", b"[\xff]\n"),
    ] {
        let mut command = wrapper.command(&[]);
        if !prefix.is_empty() {
            command.arg(prefix);
        }
        command.arg(OsStr::from_bytes(b"\xff"));
        let output = execute(command);
        assert!(output.status.success(), "{}", stderr(&output));
        assert_eq!(output.stdout, expected);
    }
}

#[test]
fn a_command_that_matches_no_alias_is_forwarded_untouched() {
    let wrapper = Wrapper::fronting_argv_printer("[alias]\nco = \"checkout main\"");

    let output = wrapper.run(&["status", "--short"]);

    assert_eq!(vec!["status", "--short"], stdout_lines(&output));
}

#[test]
fn a_group_without_a_matching_member_is_forwarded_untouched() {
    let wrapper = Wrapper::fronting_argv_printer("[alias.docker]\nps = \"container ls\"");

    let output = wrapper.run(&["docker", "images"]);

    assert_eq!(vec!["docker", "images"], stdout_lines(&output));
}

#[test]
fn the_exit_code_of_the_target_is_the_exit_code_of_the_wrapper() {
    let wrapper = Wrapper::fronting("[alias]\nco = \"checkout\"", write_failing_target);

    let output = wrapper.run(&["co"]);

    assert_eq!(Some(3), output.status.code());
}

#[test]
fn a_target_that_cannot_be_started_is_reported_as_127() {
    let wrapper = Wrapper::fronting("[alias]\nco = \"checkout\"", write_nothing);

    let output = wrapper.run(&["co"]);

    assert_eq!(Some(127), output.status.code());
    assert!(
        stderr(&output).contains("Failed to execute process"),
        "unexpected error: {}",
        stderr(&output)
    );
}

#[test]
fn configured_aliases_are_listed() {
    let wrapper = Wrapper::fronting_argv_printer(
        "[alias]\nco = \"checkout main\"\n\n[alias.docker]\nps = \"container ls\"",
    );

    let output = wrapper.run(&["--aliases"]);
    let listing = stdout(&output);

    assert!(
        listing.contains("co = checkout main"),
        "flat alias missing from:\n{}",
        listing
    );
    assert!(
        listing.contains("docker:"),
        "group missing from:\n{}",
        listing
    );
    assert!(
        listing.contains("ps = container ls"),
        "group member missing from:\n{}",
        listing
    );
}

#[test]
fn the_wrapper_reports_its_own_version_before_the_version_of_the_target() {
    let wrapper = Wrapper::fronting_argv_printer("[alias]\nco = \"checkout\"");

    let output = wrapper.run(&["--version"]);
    let printed = stdout_lines(&output);

    assert_eq!(
        format!(
            "alias wrapper version {} ({})",
            env!("CARGO_PKG_VERSION"),
            env!("GIT_HASH")
        ),
        printed[0]
    );
    // What follows is the target's answer to --version, forwarded verbatim.
    assert_eq!(Some(&"--version".to_string()), printed.get(1));
}

#[test]
fn the_wrapper_reports_its_own_help_before_the_help_of_the_target() {
    let wrapper = Wrapper::fronting_argv_printer(
        "[alias]
co = \"checkout\"",
    );

    let output = wrapper.run(&["--help"]);
    let printed = stdout_lines(&output);

    assert_eq!(
        format!(
            "alias wrapper version {} ({})",
            env!("CARGO_PKG_VERSION"),
            env!("GIT_HASH")
        ),
        printed[0]
    );
    assert_eq!(Some(&"--help".to_string()), printed.last());
}

// A target that cannot be started prints nothing, so what is left on stdout is
// the wrapper's own answer and nothing else.
#[test]
fn the_help_names_everything_the_wrapper_answers_to() {
    let wrapper = Wrapper::fronting("", write_nothing);

    let printed = stdout(&wrapper.run(&["--help"]));

    for answered in ["--aliases", "--version", "--help", "ALIAS_DRY_RUN"] {
        assert!(
            printed.contains(answered),
            "{} missing from:
{}",
            answered,
            printed
        );
    }
}

#[test]
fn an_invalid_alias_is_rejected_before_an_override_can_hide_it() {
    let wrapper = Wrapper::fronting_argv_printer("[alias.git.review]\nfiles = false");
    fs::write(
        wrapper.binary.with_file_name("override.toml"),
        "[alias.git.review]\nfiles = 'diff'",
    )
    .unwrap();

    let output = wrapper.run(&["unrelated"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(
        stderr(&output).contains(
            "config.toml: 'alias.git.review.files' must be a string or table, got boolean"
        ),
        "{}",
        stderr(&output)
    );
}

#[test]
fn an_invalid_override_alias_names_the_file_and_key() {
    let wrapper = Wrapper::fronting_argv_printer("[alias]\nst = 'status'");
    fs::write(
        wrapper.binary.with_file_name("override.toml"),
        "[alias]\nst = ['status']",
    )
    .unwrap();

    let output = wrapper.run(&["--aliases"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(
        stderr(&output).contains("override.toml: 'alias.st' must be a string or table, got array"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_alias_section_must_be_a_table() {
    let wrapper = Wrapper::fronting_argv_printer("alias = 'status'");
    let output = wrapper.run(&["status"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(
        stderr(&output).contains("config.toml: 'alias' must be a table, got string"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn an_override_cannot_replace_an_alias_group_with_an_alias() {
    let wrapper = Wrapper::fronting_argv_printer("[alias.git.review]\nfiles = 'diff'");
    fs::write(
        wrapper.binary.with_file_name("override.toml"),
        "[alias.git]\nreview = 'status'",
    )
    .unwrap();

    let output = wrapper.run(&["unrelated"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(
        stderr(&output).trim(),
        "Cannot merge configuration: conflicting types for 'alias.git.review'.\n  config.toml: alias group\n  override.toml: alias"
    );
}

#[test]
fn an_override_cannot_replace_an_alias_with_a_group() {
    let wrapper = Wrapper::fronting_argv_printer("[alias]\nreview = 'status'");
    fs::write(
        wrapper.binary.with_file_name("override.toml"),
        "[alias.review]\nfiles = 'diff'",
    )
    .unwrap();

    let output = wrapper.run(&["--aliases"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(
        stderr(&output).trim(),
        "Cannot merge configuration: conflicting types for 'alias.review'.\n  config.toml: alias\n  override.toml: alias group"
    );
}

#[test]
fn a_config_file_that_does_not_parse_is_reported() {
    let wrapper = Wrapper::fronting(
        "[alias
co = broken",
        write_nothing,
    );

    let output = wrapper.run(&["status"]);

    assert_eq!(Some(1), output.status.code(), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("Cannot parse config file"),
        "unexpected error: {}",
        stderr(&output)
    );
}

// The shell is where aliases prefixed with ! are run, and the app refuses to
// guess one rather than picking a shell of its own. This is what a windows user
// outside git bash runs into.
#[test]
fn a_shell_alias_requires_a_command_after_the_bang() {
    let wrapper = Wrapper::fronting_argv_printer("[alias]\nempty = '!'\nblank = \"!  \\t\"");

    for alias in ["empty", "blank"] {
        let output = wrapper.run(&[alias, "echo", "unexpected"]);
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        assert!(output.stdout.is_empty());
        assert!(
            stderr(&output).contains(&format!("bad alias '{alias}': empty shell command")),
            "{}",
            stderr(&output)
        );
    }
}

#[test]
fn a_missing_shell_is_reported_instead_of_being_guessed() {
    let wrapper = Wrapper::fronting_argv_printer("[alias]\ntail = \"!docker logs -f\"");

    let output = wrapper.run_without("SHELL", &["tail", "web"]);

    assert_eq!(Some(1), output.status.code());
    assert!(
        stderr(&output).contains("SHELL environment variable is not set"),
        "unexpected error: {}",
        stderr(&output)
    );
}

#[test]
fn everything_that_needs_no_shell_runs_without_one() {
    let wrapper = Wrapper::fronting_argv_printer("[alias]\nco = \"checkout main\"");

    let expanded = wrapper.run_without("SHELL", &["co", "topic"]);
    assert_eq!(
        Some(0),
        expanded.status.code(),
        "a regular alias needs no shell: {}",
        stderr(&expanded)
    );
    assert_eq!(vec!["checkout", "main", "topic"], stdout_lines(&expanded));

    let forwarded = wrapper.run_without("SHELL", &["status", "--short"]);
    assert_eq!(
        Some(0),
        forwarded.status.code(),
        "a forwarded command needs no shell: {}",
        stderr(&forwarded)
    );
    assert_eq!(vec!["status", "--short"], stdout_lines(&forwarded));
}

#[cfg(unix)]
#[test]
fn run_as_shell_applies_to_standalone_flags() {
    let wrapper = Wrapper::fronting("run_as_shell = true", |path| {
        // A script without execute permission can only run through the shell.
        fs::write(path, "echo \"target: $1\"\n").unwrap();
        path.to_path_buf()
    });

    for flag in ["--help", "--version", "--aliases"] {
        let output = wrapper.run(&[flag]);
        assert!(output.status.success(), "{}", stderr(&output));
        assert!(
            stdout(&output).ends_with(&format!("target: {flag}\n")),
            "{flag}"
        );
    }
}

// A dry run shows it on every platform: nothing is started, so no real POSIX
// shell has to exist for the argv to be worth looking at.
#[test]
fn run_as_shell_hands_the_target_to_the_shell_as_its_first_argument() {
    let wrapper =
        Wrapper::fronting_argv_printer("run_as_shell=true\n\n[alias]\nco = \"checkout main\"");

    let printed = stdout(&wrapper.run_with("ALIAS_DRY_RUN", "1", &["co", "topic"]));

    assert!(
        printed.contains("executable: /bin/sh"),
        "the shell should run the target:\n{}",
        printed
    );
    assert!(
        printed.contains(&format!("[1] {}", wrapper.target.display())),
        "the target should be the first argument:\n{}",
        printed
    );
    assert!(
        printed.contains("[2] checkout"),
        "missing from:\n{}",
        printed
    );
    assert!(printed.contains("[4] topic"), "missing from:\n{}", printed);
}

// The other half of the decision above: this is the one path outside shell
// aliases that does need a shell, and it says so instead of guessing one.
#[test]
fn run_as_shell_without_a_shell_is_reported() {
    let wrapper =
        Wrapper::fronting_argv_printer("run_as_shell=true\n\n[alias]\nco = \"checkout main\"");

    let output = wrapper.run_without("SHELL", &["co"]);

    assert_eq!(Some(1), output.status.code(), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("SHELL environment variable is not set"),
        "unexpected error: {}",
        stderr(&output)
    );
}

// A dry run has to show the argv the target would have received, and the target
// has to stay untouched: it would print those arguments bare, one per line.
#[test]
fn a_dry_run_prints_the_command_instead_of_running_it() {
    let wrapper = Wrapper::fronting_argv_printer("[alias]\nco = \"checkout main\"");

    let printed = stdout(&wrapper.run_with("ALIAS_DRY_RUN", "1", &["co", "topic"]));

    assert!(
        printed.contains("[1] checkout"),
        "missing from:\n{}",
        printed
    );
    assert!(printed.contains("[2] main"), "missing from:\n{}", printed);
    assert!(printed.contains("[3] topic"), "missing from:\n{}", printed);
    assert!(
        !printed.lines().any(|line| line == "checkout"),
        "the target ran after all:\n{}",
        printed
    );
}

#[test]
fn the_dry_run_variable_counts_as_set_whatever_its_value() {
    let wrapper = Wrapper::fronting_argv_printer("[alias]\nco = \"checkout main\"");

    let printed = stdout(&wrapper.run_with("ALIAS_DRY_RUN", "0", &["co"]));

    assert!(
        printed.contains("[1] checkout"),
        "missing from:\n{}",
        printed
    );
    assert!(
        !printed.lines().any(|line| line == "checkout"),
        "the target ran after all:\n{}",
        printed
    );
}

// The shell alias path needs no shell for a dry run, so what a shell alias
// turns into can be checked on every platform, quoted "$@" included.
#[test]
fn a_dry_run_of_a_shell_alias_shows_what_the_shell_would_get() {
    let wrapper = Wrapper::fronting_argv_printer("[alias]\ntail = \"!docker logs -f\"");

    let printed = stdout(&wrapper.run_with("ALIAS_DRY_RUN", "1", &["tail", "web"]));

    assert!(printed.contains("[1] -c"), "missing from:\n{}", printed);
    assert!(
        printed.contains("[2] docker logs -f \"$@\""),
        "missing from:\n{}",
        printed
    );
    assert!(printed.contains("[4] web"), "missing from:\n{}", printed);
}

#[cfg(unix)]
#[test]
fn autodetection_skips_a_non_executable_file_before_the_target() {
    let wrapper = Wrapper::fronting("", |directory| {
        fs::create_dir(directory).unwrap();
        let earlier = directory.with_file_name("earlier");
        fs::create_dir(&earlier).unwrap();
        fs::write(earlier.join("frontend"), b"not executable").unwrap();
        write_argv_printer(&directory.join("frontend"))
    });
    let directory = wrapper.binary.parent().unwrap();
    fs::remove_file(directory.join("config.toml")).expect("start without a config");
    let path = std::env::join_paths([
        directory,
        &directory.join("earlier"),
        wrapper.target.parent().unwrap(),
    ])
    .unwrap();
    let output = wrapper.run_with("PATH", path.to_str().unwrap(), &["status"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout_lines(&output), ["status"]);
}

#[test]
fn a_target_detected_on_a_relative_path_survives_a_working_directory_change() {
    let wrapper = Wrapper::fronting("", |directory| {
        fs::create_dir(directory).expect("a target directory");
        write_argv_printer(&directory.join("frontend"))
    });
    let directory = wrapper.binary.parent().unwrap();
    fs::remove_file(directory.join("config.toml")).expect("start without a config");
    let path = std::env::join_paths([directory, Path::new("target-program")]).unwrap();

    let mut first = wrapper.command(&["first"]);
    first.current_dir(directory).env("PATH", path);
    assert_eq!(stdout_lines(&execute(first)), ["first"]);

    let mut second = wrapper.command(&["second"]);
    second.current_dir(wrapper.target.parent().unwrap());
    assert_eq!(stdout_lines(&execute(second)), ["second"]);
}

// The config written on the first launch has to be one the app can read on the
// second, which is not a given: the detected path lands inside it, and on
// windows such a path is full of backslashes.
#[test]
fn the_config_created_on_the_first_launch_is_read_back_on_the_second() {
    let wrapper_directory = tempfile::tempdir().expect("a temporary directory");
    let target_directory = tempfile::tempdir().expect("a temporary directory");

    // Same file name in both, the wrapper first: this is the layout the
    // installer produces and the one autodetection is meant to resolve.
    let name = executable_file_name("frontend");
    let binary = wrapper_directory.path().join(&name);
    {
        let _guard = EXECUTABLES.write().unwrap_or_else(PoisonError::into_inner);
        fs::copy(env!("CARGO_BIN_EXE_alias"), &binary).expect("the wrapper binary is copied");
        fs::copy(
            env!("CARGO_BIN_EXE_alias"),
            target_directory.path().join(&name),
        )
        .expect("a target to be detected");
    }

    let path = std::env::join_paths([wrapper_directory.path(), target_directory.path()])
        .expect("a PATH out of two directories");

    let run = || {
        let mut command = Command::new(&binary);
        command
            .arg("--version")
            .env("SHELL", "/bin/sh")
            .env("PATH", &path);
        execute(command)
    };

    let first = run();
    assert_eq!(
        Some(0),
        first.status.code(),
        "first launch failed: {}",
        stderr(&first)
    );

    let created = fs::read_to_string(wrapper_directory.path().join("config.toml"))
        .expect("the first launch creates a config");
    assert!(
        created.contains(&name),
        "the detected target should be in the config:\n{}",
        created
    );

    let second = run();
    assert!(
        !stderr(&second).contains("Cannot parse config file"),
        "the generated config does not parse:\n{}",
        stderr(&second)
    );
    assert_eq!(
        Some(0),
        second.status.code(),
        "second launch failed: {}",
        stderr(&second)
    );
}

// The level a call is made at travels to whatever that call starts, so that a
// loop running through several processes still adds up to a single count.
#[test]
fn every_call_carries_the_level_it_was_made_at() {
    let wrapper = Wrapper::fronting("[alias]\nco = \"checkout\"", write_nesting_printer);

    assert_eq!(vec!["1"], stdout_lines(&wrapper.run(&["co"])));

    let deeper = wrapper.run_with("ALIAS_DEPTH", "4", &["co"]);
    assert_eq!(vec!["5"], stdout_lines(&deeper));
}

#[test]
fn a_depth_that_is_not_a_number_counts_as_no_nesting() {
    let wrapper = Wrapper::fronting("[alias]\nco = \"checkout\"", write_nesting_printer);

    let output = wrapper.run_with("ALIAS_DEPTH", "not-a-number", &["co"]);

    assert_eq!(Some(0), output.status.code(), "{}", stderr(&output));
    assert_eq!(vec!["1"], stdout_lines(&output));
}

// The backstop: reaching the limit stops the chain instead of leaving it to run
// until the machine gives up.
#[test]
fn a_call_that_is_already_too_deep_is_refused() {
    let wrapper = Wrapper::fronting_argv_printer("[alias]\nco = \"checkout main\"");

    let output = wrapper.run_with("ALIAS_DEPTH", &NESTING_LIMIT.to_string(), &["co"]);

    assert_eq!(Some(1), output.status.code(), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("nested calls"),
        "unexpected error: {}",
        stderr(&output)
    );
    assert!(
        stdout_lines(&output).is_empty(),
        "the target ran after all: {}",
        stdout(&output)
    );
}

// Without this, tightening the constant would break nothing a test can see.
#[test]
fn a_call_one_level_below_the_limit_is_allowed() {
    let wrapper = Wrapper::fronting_argv_printer("[alias]\nco = \"checkout main\"");

    let depth = (NESTING_LIMIT - 1).to_string();
    let output = wrapper.run_with("ALIAS_DEPTH", &depth, &["co"]);

    assert_eq!(Some(0), output.status.code(), "{}", stderr(&output));
    assert_eq!(vec!["checkout", "main"], stdout_lines(&output));
}

#[test]
fn a_bare_target_name_that_resolves_to_the_wrapper_is_refused() {
    let wrapper = Wrapper::fronting_argv_printer("");
    let directory = wrapper.binary.parent().unwrap();
    fs::write(directory.join("config.toml"), "executable = 'frontend'").unwrap();

    let output = wrapper.run_with("PATH", directory.to_str().unwrap(), &["status"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("would call itself forever"),
        "{}",
        stderr(&output)
    );
}

#[cfg(unix)]
#[test]
fn a_bare_target_name_can_find_another_program_before_the_wrapper() {
    let wrapper = Wrapper::fronting("", |directory| {
        fs::create_dir(directory).unwrap();
        write_argv_printer(&directory.join("frontend"))
    });
    let directory = wrapper.binary.parent().unwrap();
    fs::write(directory.join("config.toml"), "executable = 'frontend'").unwrap();
    let path = std::env::join_paths([wrapper.target.parent().unwrap(), directory]).unwrap();
    let mut command = wrapper.command(&["status"]);
    command.current_dir(directory).env("PATH", path);
    let output = execute(command);
    assert_eq!(stdout_lines(&output), ["status"]);
}

// The straightforward way into a loop: the config sits next to the wrapper, and
// 'executable' is a path spelled by hand. Caught on the spot rather than by the
// nesting limit, so that the error names what is actually wrong.
#[test]
fn a_target_that_is_the_wrapper_itself_is_refused() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let binary = directory.path().join(executable_file_name("frontend"));
    {
        let _guard = EXECUTABLES.write().unwrap_or_else(PoisonError::into_inner);
        fs::copy(env!("CARGO_BIN_EXE_alias"), &binary).expect("the wrapper binary is copied");
    }
    fs::write(
        directory.path().join("config.toml"),
        format!(
            "executable={}\n",
            as_toml_string(&binary.display().to_string())
        ),
    )
    .expect("a config beside it");

    let mut command = Command::new(&binary);
    command.arg("status").env("SHELL", "/bin/sh");
    let output = execute(command);

    assert_eq!(Some(1), output.status.code(), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("would call itself forever"),
        "unexpected error: {}",
        stderr(&output)
    );
}

// Unix only: the read only bit is what makes the case, and windows does not
// stop a file from being created in a directory marked that way.
#[cfg(unix)]
#[test]
fn a_wrapper_that_cannot_create_a_config_still_forwards_to_the_target() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::tempdir().expect("a temporary directory");
    let wrapper_directory = directory.path().join("bin");
    let target_directory = directory.path().join("target");
    fs::create_dir_all(&wrapper_directory).expect("a directory for the wrapper");
    fs::create_dir_all(&target_directory).expect("a directory for the target");

    // Same file name in both, the wrapper first, so that autodetection resolves
    // the target: there is no config to point at it with.
    let name = executable_file_name("frontend");
    let binary = wrapper_directory.join(&name);
    {
        let _guard = EXECUTABLES.write().unwrap_or_else(PoisonError::into_inner);
        fs::copy(env!("CARGO_BIN_EXE_alias"), &binary).expect("the wrapper binary is copied");
        write_argv_printer(&target_directory.join(&name));
    }

    let read_only = fs::Permissions::from_mode(0o555);
    let writable = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&wrapper_directory, read_only).expect("a read only directory");

    // Root ignores the permission bits altogether, and then there is nothing
    // here to test. Restore and leave rather than assert something untrue.
    let probe = wrapper_directory.join("probe");
    if fs::write(&probe, b"").is_ok() {
        fs::remove_file(&probe).expect("the probe is removed");
        fs::set_permissions(&wrapper_directory, writable).expect("a writable directory again");
        return;
    }

    let path = std::env::join_paths([&wrapper_directory, &target_directory])
        .expect("a PATH out of two directories");
    let mut command = Command::new(&binary);
    command
        .args(["status", "--short"])
        .env("SHELL", "/bin/sh")
        .env("PATH", &path);
    let output = execute(command);

    // Restored before the temporary directory is dropped: nothing inside a read
    // only directory can be unlinked, and it would be left behind.
    fs::set_permissions(&wrapper_directory, writable).expect("a writable directory again");

    assert_eq!(
        Some(0),
        output.status.code(),
        "the wrapper refused to run: {}",
        stderr(&output)
    );
    assert_eq!(vec!["status", "--short"], stdout_lines(&output));
    assert!(
        !wrapper_directory.join("config.toml").exists(),
        "no config file could have been created here"
    );
}

// Shell aliases need a real POSIX shell, which is not something windows has by
// itself; the argv they are handed is covered by unit tests on every platform.
#[cfg(unix)]
#[test]
fn a_shell_alias_receives_the_arguments_that_follow_it() {
    let wrapper = Wrapper::fronting_argv_printer("[alias]\nshow = '!printf \"[%s]\\n\"'");

    let output = wrapper.run(&["show", "one", "two words"]);

    assert_eq!(vec!["[one]", "[two words]"], stdout_lines(&output));
}
