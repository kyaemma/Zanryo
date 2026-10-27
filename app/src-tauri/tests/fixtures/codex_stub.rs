//! Synthetic app-server for deterministic tests only. Built into a temporary directory.
use std::{fs, io::{self, BufRead, Write}, path::PathBuf, time::Duration};
fn main() {
    let root = PathBuf::from(std::env::var_os("CODEX_HOME").expect("fixture profile"));
    let mode = fs::read_to_string(root.join("mode")).unwrap_or_default();
    let mut count = 0;
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        if mode == "hang" { std::thread::sleep(Duration::from_secs(30)); continue; }
        if let Ok(mut log) = fs::OpenOptions::new().create(true).append(true).open(root.join("calls")) { writeln!(log, "{line}").unwrap(); }
        if line.contains("\"initialized\"") { continue; }
        let id = if line.contains("\"initialize\"") { 1 }
            else if line.contains("account/rateLimits/read") { 3 }
            else if line.contains("account/read") { count += 1; if count==1 { 2 } else { 4 } }
            else { panic!("Unexpected RPC: inference must never run") };
        let result = match id {
            1 => "{}".to_string(),
            3 => r#"{"rateLimitsByLimitId":{"codex":{"limitId":"codex","primary":{"usedPercent":25,"windowDurationMins":300},"secondary":{"usedPercent":null,"windowDurationMins":10080}}}}"#.into(),
            _ => {
                let workspace = if mode == "other" || (mode == "switch" && count > 1) { "fixture-workspace-two" } else { "fixture-workspace-one" };
                format!(r#"{{"account":{{"type":"chatgpt","email":"synthetic@example.invalid"}},"workspaceRouting":{{"chatgptAccountId":"{workspace}"}}}}"#)
            }
        };
        if mode == "error" { println!(r#"{{"id":{id},"error":{{"message":"SENSITIVE-FIXTURE-DO-NOT-EXPOSE"}}}}"#); }
        else { println!(r#"{{"id":{id},"result":{result}}}"#); }
        io::stdout().flush().unwrap();
    }
}
