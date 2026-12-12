//! Execution boundary for the retained checkout. The test proof root imports the same plan.
mod check_plan;

use check_plan::{Scratch, Step};
use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    io::{self, Write},
    os::unix::{ffi::OsStringExt, process::ExitStatusExt},
    path::{Path, PathBuf},
    process::{Command, ExitCode, ExitStatus},
};

type Result<T> = std::result::Result<T, u8>;

fn failed(error: io::Error) -> u8 {
    eprintln!("{error}");
    1
}

fn spawn_error(program: &OsStr, error: io::Error) -> u8 {
    eprintln!("{}: {error}", program.to_string_lossy());
    if error.kind() == io::ErrorKind::NotFound {
        127
    } else {
        126
    }
}

fn status(s: ExitStatus) -> Result<()> {
    if s.success() {
        Ok(())
    } else {
        Err(s.code().unwrap_or_else(|| 128 + s.signal().unwrap_or(0)) as u8)
    }
}

fn run(command: &mut Command) -> Result<()> {
    status(
        command
            .status()
            .map_err(|e| spawn_error(command.get_program(), e))?,
    )
}

fn command_path(command: &mut Command) -> Result<PathBuf> {
    let out = command
        .stderr(std::process::Stdio::inherit())
        .output()
        .map_err(|e| spawn_error(command.get_program(), e))?;
    status(out.status)?;
    let mut path = out.stdout;
    while path.last() == Some(&b'\n') {
        path.pop();
    }
    Ok(PathBuf::from(OsString::from_vec(path)))
}

fn is_linked() -> bool {
    Path::new(".git").is_file()
        && !Path::new("target").is_symlink()
        && command_path(Command::new("git").args(["rev-parse", "--git-dir"]))
            .is_ok_and(|dir| dir.join("commondir").is_file())
}

fn scratch_mode() -> Scratch {
    let managed = env::args_os().nth(2).as_deref() == Some(OsStr::new("--managed-scratch"));
    let main = Path::new(".git").is_dir() && !Path::new(".git").is_symlink();
    let safe = !Path::new("target").is_symlink() && !Path::new("target/native-checks").is_symlink();
    check_plan::scratch(
        managed,
        env::var_os("GITHUB_ACTIONS").as_deref() == Some(OsStr::new("true")),
        main,
        safe,
        !managed && is_linked(),
    )
}

fn output_ok(path: &Path) -> bool {
    path.metadata().is_ok_and(|m| m.len() != 0)
}

fn child(program: impl AsRef<OsStr>, dir: &Path) -> Command {
    let mut command = Command::new(program);
    command.env("CARGO_TARGET_DIR", dir.join("cargo"));
    command
}

fn prove(dir: &Path, label: &str, root: &str) -> Result<()> {
    let report = dir.join("proof.json");
    let output = dir.join(format!("{label}.rlib"));
    let dep_info = dir.join(format!("{label}.rlib.d"));
    let mut emit = OsString::from("--emit=link=");
    emit.push(&output);
    emit.push(",dep-info=");
    emit.push(&dep_info);
    let verus = env::var_os("VERUS")
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "verus".into());
    let result = run(child(verus, dir)
        .args([
            "--crate-type=lib",
            "--no-cheating",
            "--no-external-by-default",
            "--num-threads",
            "2",
            "--output-json",
            "--compile",
        ])
        .arg(emit)
        .arg(root)
        .arg("-o")
        .arg(&output)
        .arg("-Zchecksum-hash-algorithm=sha256")
        .stdout(fs::File::create(&report).map_err(failed)?));
    let json = fs::read(&report).map_err(failed)?;
    if result.is_err() {
        io::stderr().write_all(&json).map_err(failed)?;
        return Err(1);
    }
    io::stdout().write_all(&json).map_err(failed)?;

    // jq supplies JSON field decoding and its original parse diagnostics.
    let fields = child("jq", dir)
        .args([
            "-c",
            r#"
        .verus.version, .verus.commit,
        (."verification-results" | .success, ."is-verifying-entire-crate",
            ."encountered-error", ."encountered-vir-error", .errors, .verified)"#,
        ])
        .arg(&report)
        .stderr(std::process::Stdio::inherit())
        .output()
        .map_err(|e| spawn_error(OsStr::new("jq"), e))?;
    status(fields.status)?;
    let flags = check_plan::read_fields(&fields.stdout).ok_or(4u8)?;
    if check_plan::accepted(flags, output_ok(&output), output_ok(&dep_info)) {
        Ok(())
    } else {
        Err(1)
    }
}

fn execute(dir: &Path) -> Result<()> {
    const PRODUCT: &str = "crates/identifiers/Cargo.toml";
    const TESTS: &str = "crates/identifiers-tests/Cargo.toml";
    for step in check_plan::steps() {
        match step {
            Step::Format | Step::FormatTests => run(child("cargo", dir).args([
                "fmt",
                "--check",
                "--manifest-path",
                if step == Step::Format { PRODUCT } else { TESTS },
            ]))?,
            Step::Build => {
                run(child("cargo", dir).args(["build", "--locked", "--manifest-path", PRODUCT]))?
            }
            Step::Test => {
                run(child("cargo", dir).args(["test", "--locked", "--manifest-path", TESTS]))?
            }
            Step::Prove => prove(dir, "verify.identifiers", "crates/identifiers/src/lib.rs")?,
            Step::ProveTests => prove(
                dir,
                "verify.identifiers-tests",
                "crates/identifiers-tests/tests/verified_identifiers.rs",
            )?,
        }
    }
    Ok(())
}

fn check() -> Result<()> {
    let template = match scratch_mode() {
        Scratch::Supervise => {
            return run(Command::new("chrono-host-bootstrap").args([
                "native-scratch",
                "run",
                "bash",
                "./check.sh",
                "--managed-scratch",
            ]));
        }
        Scratch::Managed => {
            let path = env::var_os("CHRONO_NATIVE_SCRATCH")
                .filter(|p| !p.is_empty())
                .ok_or_else(|| {
                    eprintln!(
                        "{}: line 8: CHRONO_NATIVE_SCRATCH: missing managed scratch directory",
                        env::args_os().nth(1).unwrap().to_string_lossy()
                    );
                    1u8
                })?;
            return execute(Path::new(&path));
        }
        Scratch::Linked => {
            fs::create_dir_all("target").map_err(failed)?;
            env::current_dir()
                .map_err(failed)?
                .join("target/check.XXXXXXXX")
        }
        Scratch::Temporary => env::var_os("TMPDIR")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| "/tmp".into())
            .join("identifiers-check.XXXXXXXX"),
    };
    let dir = command_path(Command::new("mktemp").arg("-d").arg(template))?;
    let result = execute(&dir);
    if let Err(err) = fs::remove_dir_all(&dir) {
        if err.kind() != io::ErrorKind::NotFound {
            eprintln!("{err}");
        }
    }
    result
}

fn main() -> ExitCode {
    ExitCode::from(check().err().unwrap_or(0))
}
