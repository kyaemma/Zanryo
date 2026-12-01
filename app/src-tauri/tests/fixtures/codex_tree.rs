use std::{
    env, fs,
    io::{self, BufRead},
    path::PathBuf,
    process::{self, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

fn main() {
    let home = PathBuf::from(env::var_os("CODEX_HOME").expect("fixture profile"));
    if env::args().nth(1).as_deref() == Some("descendant") {
        fs::write(home.join("ready"), []).unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        while Instant::now() < deadline {
            if home.join("release").is_file() {
                fs::write(home.join("continued"), []).unwrap();
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        return;
    }

    // Spawn in response to the first RPC, after Codex configures containment.
    let mut lines = io::stdin().lock().lines();
    if matches!(lines.next(), Some(Ok(_))) {
        Command::new(env::current_exe().unwrap())
            .arg("descendant")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        while Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        process::exit(1);
    }
}
