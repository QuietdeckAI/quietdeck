//! Stand-in programs for tests (a fake claude, gog or fleetlayer), written as shell scripts the code under test runs.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// Writes `body` to `path` as an executable script, through a separate `sh`, so this process never holds the file
/// open for writing. Written here, a test spawning a program on another thread could fork while the file is open, and
/// its child keep the file open until it execs: running the script then fails with "Text file busy" (ETXTBSY, os error
/// 26), as it did in CI (sc-9582).
pub fn write_script(path: impl AsRef<Path>, body: impl AsRef<[u8]>) -> std::io::Result<()> {
    let mut sh = Command::new("sh")
        .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "sh"])
        .arg(path.as_ref())
        .stdin(Stdio::piped())
        .spawn()?;
    sh.stdin.take().expect("piped").write_all(body.as_ref())?;
    let status = sh.wait()?;
    if !status.success() {
        return Err(std::io::Error::other(format!("writing {} failed: {status}", path.as_ref().display())));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_script_written_runs_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("hello");
        super::write_script(&script, "#!/bin/sh\necho hello\n").unwrap();
        let out = std::process::Command::new(&script).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "hello\n");
    }
}
