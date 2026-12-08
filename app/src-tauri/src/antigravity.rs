//! Google Antigravity's read-only print-mode quota command.
use crate::model::{QuotaWindow, Result, Source, valid_id};
use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use serde::{Deserialize, de::IgnoredAny};
use sha2::Sha256;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::AsyncReadExt,
    process::{Child, Command},
    time::Instant,
};
use tokio_util::sync::CancellationToken;

const OUTPUT_LIMIT: usize = 1024 * 1024;
const NO_QUOTA: &str = "Aucun quota d’abonnement Antigravity disponible.";
const AUTH_REQUIRED: &str = "Connectez agy à votre compte Google avant de tester la source.";
const ELIGIBILITY_DENIED: &str = "Accès à Antigravity refusé. Vérifiez l'état de votre compte Google dans l'application officielle Antigravity, puis relancez la collecte.";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    #[serde(default)]
    disable_slash_commands: bool,
    #[serde(default)]
    model_provider: String,
    #[serde(flatten)]
    other: HashMap<String, IgnoredAny>,
}

fn check_settings(home: &Path) -> Result<()> {
    let path = home.join(".gemini/antigravity-cli/settings.json");
    match fs::symlink_metadata(&path) {
        Ok(info) if info.is_file() && info.len() <= OUTPUT_LIMIT as u64 => {}
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        _ => return Err("Préférences Antigravity illisibles.".into()),
    }
    let file = File::open(path).map_err(|_| "Préférences Antigravity illisibles.")?;
    let mut bytes = Vec::new();
    file.take((OUTPUT_LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "Préférences Antigravity illisibles.")?;
    if bytes.len() > OUTPUT_LIMIT {
        return Err("Préférences Antigravity trop volumineuses.".into());
    }
    let settings: Settings =
        serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))
            .map_err(|_| "Préférences Antigravity invalides.")?;
    if settings.other.keys().any(|key| {
        let key = key.replace('ſ', "s");
        key.eq_ignore_ascii_case("disableSlashCommands")
            || key.eq_ignore_ascii_case("modelProvider")
    }) {
        return Err("Préférences Antigravity invalides.".into());
    }
    if settings.disable_slash_commands {
        return Err(
            "Réactivez les commandes slash dans les préférences d’agy pour lire les quotas.".into(),
        );
    }
    if !settings.model_provider.is_empty() {
        return Err("Connectez agy via un compte Google pour lire les quotas d’abonnement.".into());
    }
    Ok(())
}

/// Oldest `agy` release whose `/usage` envelope Zanryo understands.
const OLDEST_VERSION: (u32, u32, u32) = (1, 1, 11);
/// Newest release checked against a real `/usage` reply. Raise it only after validating a release:
/// a later envelope could change shape, and a guessed quota is worse than none.
const NEWEST_VALIDATED: (u32, u32, u32) = (1, 5, 19);

#[derive(Debug, PartialEq)]
enum VersionCheck {
    Supported,
    TooOld(String),
    Unvalidated(Option<String>),
}

fn check_version(bytes: &[u8]) -> VersionCheck {
    let text = std::str::from_utf8(bytes).unwrap_or("").trim();
    let text = text.strip_prefix('v').unwrap_or(text);
    let parts: Vec<_> = text
        .split('.')
        .map(|part| part.parse::<u32>().ok())
        .collect();
    let [Some(major), Some(minor), Some(patch)] = parts[..] else {
        // Pre-releases and unknown formats are never trusted, and their text is not echoed.
        return VersionCheck::Unvalidated(None);
    };
    let version = (major, minor, patch);
    let shown = format!("{major}.{minor}.{patch}");
    if version < OLDEST_VERSION {
        VersionCheck::TooOld(shown)
    } else if version > NEWEST_VALIDATED {
        VersionCheck::Unvalidated(Some(shown))
    } else {
        VersionCheck::Supported
    }
}

fn version_error(check: VersionCheck) -> Option<String> {
    let (a, b, c) = OLDEST_VERSION;
    let (x, y, z) = NEWEST_VALIDATED;
    match check {
        VersionCheck::Supported => None,
        VersionCheck::TooOld(version) => Some(format!(
            "Version Antigravity trop ancienne (agy {version}). Zanryo exige agy {a}.{b}.{c} ou plus récent."
        )),
        VersionCheck::Unvalidated(version) => Some(format!(
            "Version Antigravity non validée{}. Zanryo a validé agy {a}.{b}.{c} à {x}.{y}.{z}.",
            version.map(|v| format!(" (agy {v})")).unwrap_or_default()
        )),
    }
}

#[derive(Deserialize)]
struct Usage {
    status: String,
    num_turns: Option<u64>,
    command: Option<UsageCommand>,
    response: Option<String>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct UsageCommand {
    name: String,
    data: UsageData,
}

#[derive(Deserialize)]
struct UsageData {
    groups: Vec<QuotaGroup>,
}

#[derive(Deserialize)]
struct QuotaGroup {
    buckets: Vec<Bucket>,
}

#[derive(Deserialize)]
struct Bucket {
    id: String,
    window: Option<String>,
    remaining_fraction: Option<f64>,
    reset_time: Option<String>,
}

fn diagnosis(text: &str) -> Option<&'static str> {
    let text = text.to_ascii_lowercase();
    if text.contains("eligibility check failed")
        || text.contains("your current account is not eligible for antigravity")
    {
        Some(ELIGIBILITY_DENIED)
    } else if [
        "please sign in",
        "not logged into",
        "authentication required",
        "login required",
        "credentials have expired",
    ]
    .iter()
    .any(|part| text.contains(part))
    {
        Some(AUTH_REQUIRED)
    } else if text.contains("no quota summary") || text.contains("do not have per-model quotas") {
        Some(NO_QUOTA)
    } else {
        None
    }
}

fn parse_usage(bytes: &[u8], now: DateTime<Utc>) -> Result<Vec<QuotaWindow>> {
    let usage: Usage = serde_json::from_slice(bytes).map_err(|_| {
        diagnosis(&String::from_utf8_lossy(bytes))
            .unwrap_or("Format de réponse Antigravity inconnu.")
    })?;
    if usage.status != "SUCCESS" {
        return Err(usage
            .error
            .as_deref()
            .and_then(diagnosis)
            .or_else(|| usage.response.as_deref().and_then(diagnosis))
            .unwrap_or("Antigravity a refusé la lecture des quotas.")
            .into());
    }
    let command = usage
        .command
        .filter(|command| command.name == "usage" && usage.num_turns == Some(0))
        .ok_or_else(|| {
            usage
                .response
                .as_deref()
                .and_then(diagnosis)
                .unwrap_or("Réponse de quota Antigravity non reconnue.")
        })?;
    let mut windows = Vec::new();
    let mut seen = HashSet::new();
    for bucket in command
        .data
        .groups
        .into_iter()
        .flat_map(|group| group.buckets)
    {
        let Some(remaining) = bucket.remaining_fraction else {
            continue;
        };
        if !valid_id(&bucket.id) || !(0.0..=1.0).contains(&remaining) {
            return Err("Fenêtre Antigravity invalide.".into());
        }
        let window = bucket
            .window
            .as_deref()
            .filter(|name| !name.is_empty())
            .unwrap_or("period");
        let pool = bucket
            .id
            .strip_suffix(&format!("-{window}"))
            .unwrap_or(&bucket.id);
        let resets_at = bucket
            .reset_time
            .as_deref()
            .filter(|reset| !reset.is_empty())
            .map(DateTime::parse_from_rfc3339)
            .transpose()
            .map_err(|_| "Date de reset Antigravity invalide.")?
            .map(|reset| reset.with_timezone(&Utc));
        let window = QuotaWindow {
            bucket: pool.into(),
            window: window.into(),
            kind: "subscription".into(),
            window_minutes: match window {
                "5h" => Some(300),
                "weekly" => Some(10080),
                _ => None,
            },
            used_percent: (1.0 - remaining) * 100.0,
            resets_at,
        };
        if !window.validate(now)
            || !seen.insert((window.bucket.clone(), window.window.clone()))
            || windows.len() >= 32
        {
            return Err("Fenêtres Antigravity invalides ou dupliquées.".into());
        }
        windows.push(window);
    }
    if windows.is_empty() {
        return Err(NO_QUOTA.into());
    }
    Ok(windows)
}

async fn run(
    binary: &Path,
    home: &Path,
    cwd: &Path,
    args: &[&str],
    deadline: Instant,
    cancel: &CancellationToken,
) -> Result<Vec<u8>> {
    if cancel.is_cancelled() {
        return Err("Collecte Antigravity annulée.".into());
    }
    if Instant::now() >= deadline {
        return Err("Délai Antigravity dépassé. Vérifiez la connexion d’agy.".into());
    }
    let mut command = Command::new(binary);
    command
        .args(args)
        .current_dir(cwd)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        .env_remove("ANTIGRAVITY_GEMINI_DIR")
        .env_remove("GEMINI_API_KEY")
        .env_remove("GOOGLE_API_KEY")
        .env_remove("AGY_ADC_AUTH")
        .env_remove("GOOGLE_APPLICATION_CREDENTIALS")
        .env_remove("JETSKI_OAUTH_TOKEN")
        .env_remove("AGY_CLI_INTERACTIVE_HEADLESS")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    #[cfg(target_os = "linux")]
    command.process_group(0);
    let mut child = command.spawn().map_err(|_| "Impossible de démarrer agy.")?;
    let group = match crate::claude::ProcessGroup::new(&child) {
        Ok(group) => Some(group),
        // On Windows the version command can exit before the job assignment.
        Err(_) if args == ["--version"] && child.try_wait().is_ok_and(|s| s.is_some()) => None,
        Err(_) => {
            stop_child(&mut child).await;
            return Err("Impossible d’isoler agy.".into());
        }
    };
    let work = async {
        let stdout = child.stdout.take().ok_or("Sortie agy indisponible.")?;
        let stderr = child.stderr.take().ok_or("Sortie agy indisponible.")?;
        tokio::try_join!(
            async {
                child
                    .wait()
                    .await
                    .map_err(|_| "Fin du processus agy inconnue.".into())
            },
            read_output(stdout, false),
            read_output(stderr, args.first() == Some(&"-p"))
        )
    };
    let result = tokio::select! {
        biased;
        _ = cancel.cancelled() => Err("Collecte Antigravity annulée.".into()),
        result = tokio::time::timeout_at(deadline, work) => result.unwrap_or_else(|_| Err("Délai Antigravity dépassé. Vérifiez la connexion d’agy.".into())),
    };
    drop(group);
    if result.is_err() {
        stop_child(&mut child).await;
    }
    let (status, out, err) = result?;
    if !status.success() {
        return Err(diagnosis(&String::from_utf8_lossy(&err))
            .or_else(|| diagnosis(&String::from_utf8_lossy(&out)))
            .unwrap_or("La commande Antigravity a échoué.")
            .into());
    }
    Ok(out)
}

async fn stop_child(child: &mut Child) {
    let _ = child.start_kill();
    let _ = tokio::time::timeout(Duration::from_secs(1), child.wait()).await;
}

async fn read_output(reader: impl AsyncReadExt + Unpin, detect_sign_in: bool) -> Result<Vec<u8>> {
    const SIGN_IN_PROMPT: &[u8] = b"Authentication required. Please visit the URL to log in:";
    let mut reader = reader.take((OUTPUT_LIMIT + 1) as u64);
    let mut bytes = Vec::new();
    loop {
        let from = bytes.len().saturating_sub(SIGN_IN_PROMPT.len() - 1);
        if reader
            .read_buf(&mut bytes)
            .await
            .map_err(|_| "Lecture de la sortie agy impossible.")?
            == 0
        {
            return Ok(bytes);
        }
        if bytes.len() > OUTPUT_LIMIT {
            return Err("Sortie agy trop volumineuse.".into());
        }
        if detect_sign_in
            && bytes[from..]
                .windows(SIGN_IN_PROMPT.len())
                .any(|window| window == SIGN_IN_PROMPT)
        {
            // A fresh agy profile can wait indefinitely for browser sign-in.
            return Err(AUTH_REQUIRED.into());
        }
    }
}

pub async fn collect(
    source: &Source,
    salt: &str,
    timeout: u32,
    cancel: &CancellationToken,
) -> Result<(String, Vec<QuotaWindow>)> {
    let deadline = Instant::now() + Duration::from_secs(timeout.into());
    let binary = crate::collectors::discover_binary("antigravity", &source.binary)?
        .canonicalize()
        .map_err(|_| "Exécutable agy indisponible.")?;
    let home = source
        .profile_dir
        .as_ref()
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir())
        .filter(|path| path.is_absolute() && path.is_dir())
        .and_then(|path| path.canonicalize().ok())
        .ok_or("Profil Antigravity indisponible.")?;
    let cwd =
        tempfile::tempdir().map_err(|_| "Répertoire de collecte Antigravity indisponible.")?;
    let version = run(&binary, &home, cwd.path(), &["--version"], deadline, cancel).await?;
    if let Some(error) = version_error(check_version(&version)) {
        return Err(error);
    }
    check_settings(&home)?;
    let result = run(
        &binary,
        &home,
        cwd.path(),
        &["-p", "/usage", "--output-format", "json"],
        deadline,
        cancel,
    )
    .await?;
    // The quota envelope carries no account identifier, so identify the profile.
    let mut mac = Hmac::<Sha256>::new_from_slice(salt.as_bytes())
        .map_err(|_| "Empreinte Antigravity impossible.")?;
    mac.update(b"antigravity\x00");
    mac.update(home.as_os_str().as_encoded_bytes());
    Ok((
        format!("{:x}", mac.finalize().into_bytes()),
        parse_usage(&result, Utc::now())?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ELIGIBILITY_ERRORS: [&str; 2] = [
        "Eligibility check failed",
        "Your current account is not eligible for Antigravity",
    ];

    #[test]
    fn eligibility_failure_in_json_returns_a_fixed_diagnostic() {
        for message in ELIGIBILITY_ERRORS {
            let reply =
                json!({"status": "ERROR", "error": format!("{message} private-cli-detail")});
            let result = parse_usage(&serde_json::to_vec(&reply).unwrap(), Utc::now());
            assert_eq!(result.unwrap_err(), ELIGIBILITY_DENIED);
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn eligibility_failure_on_cli_exit_returns_a_fixed_diagnostic() {
        let profile = tempfile::tempdir().unwrap();
        for message in ELIGIBILITY_ERRORS {
            let output = format!("{message} private-cli-detail");
            for fd in ["1", "2"] {
                let result = run(
                    Path::new("/bin/sh"),
                    profile.path(),
                    profile.path(),
                    &[
                        "-c",
                        r#"printf '%s\n' "$1" >&"$2"; exit 1"#,
                        "agy",
                        &output,
                        fd,
                    ],
                    Instant::now() + Duration::from_secs(5),
                    &CancellationToken::new(),
                )
                .await;
                assert_eq!(result.unwrap_err(), ELIGIBILITY_DENIED);
            }
        }
    }

    #[tokio::test]
    async fn login_prompt_interrupts_quota_read_before_eof() {
        use tokio::io::AsyncWriteExt;
        let (mut writer, reader) = tokio::io::duplex(128);
        writer
            .write_all(b"Authentication required. Please visit the URL to log in:\n")
            .await
            .unwrap();
        let error = tokio::time::timeout(Duration::from_secs(1), read_output(reader, true))
            .await
            .unwrap()
            .unwrap_err();
        assert_eq!(error, AUTH_REQUIRED);
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn cancellation_stops_a_descendant_that_inherited_the_pipes() {
        let profile = tempfile::tempdir().unwrap();
        let cancel = CancellationToken::new();
        let child_pid = profile.path().join("child.pid");
        let signal = async {
            let pid: u32 = tokio::time::timeout(Duration::from_secs(3), async {
                loop {
                    if let Ok(pid) = fs::read_to_string(&child_pid)
                        && let Ok(pid) = pid.parse()
                    {
                        break pid;
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
            cancel.cancel();
            pid
        };
        let (result, pid) = tokio::join!(
            run(
                Path::new("/bin/sh"),
                profile.path(),
                profile.path(),
                &["-c", "sleep 10 & printf '%s' \"$!\" > child.pid"],
                Instant::now() + Duration::from_secs(5),
                &cancel,
            ),
            signal
        );
        assert!(result.unwrap_err().contains("annulée"));
        tokio::time::timeout(Duration::from_secs(1), async {
            loop {
                match fs::read_to_string(format!("/proc/{pid}/stat")) {
                    Err(error) if error.kind() == ErrorKind::NotFound => break,
                    Ok(stat)
                        if stat
                            .rsplit_once(") ")
                            .is_some_and(|(_, status)| status.starts_with("Z ")) =>
                    {
                        break;
                    }
                    _ => tokio::time::sleep(Duration::from_millis(10)).await,
                }
            }
        })
        .await
        .expect("the process group must stop with the launcher");
    }

    #[test]
    fn keeps_pools_and_known_windows_without_inventing_values() {
        let reply = json!({
            "status":"SUCCESS","num_turns":0,"command":{"name":"usage","data":{"groups":[
                {"name":"Gemini Models","buckets":[
                    {"id":"gemini-weekly","window":"weekly","remaining_fraction":0.4,"reset_time":"2026-11-07T12:00:00Z"},
                    {"id":"gemini-5h","window":"5h","remaining_fraction":0}]},
                {"name":"Claude and GPT models","buckets":[
                    {"id":"3p-weekly","window":"weekly"},
                    {"id":"3p-custom","window":"custom","remaining_fraction":0.25}]}
            ]}}
        });
        let now = "2026-11-06T00:00:00Z".parse().unwrap();
        let windows = parse_usage(&serde_json::to_vec(&reply).unwrap(), now).unwrap();
        assert_eq!(windows.len(), 3);
        assert_eq!(windows[0].bucket, "gemini");
        assert_eq!(windows[0].window_minutes, Some(10080));
        assert_eq!(windows[0].used_percent, 60.0);
        assert!(windows[0].resets_at.is_some());
        assert_eq!(windows[1].bucket, "gemini");
        assert_eq!(windows[1].window_minutes, Some(300));
        assert_eq!(windows[1].used_percent, 100.0);
        assert_eq!(windows[2].bucket, "3p");
        assert_eq!(windows[2].window_minutes, None);
        assert_eq!(windows[2].resets_at, None);
    }

    #[test]
    fn reads_the_four_windows_of_agy_1_5_19() {
        // Real `agy -p /usage --output-format json` reply captured from agy 1.5.19 on Windows.
        let reply = include_bytes!("../tests/fixtures/agy-1.5.19-usage.json");
        let now = "2026-11-29T01:00:00Z".parse().unwrap();
        let windows = parse_usage(reply, now).unwrap();
        let got: Vec<_> = windows
            .iter()
            .map(|w| (w.bucket.as_str(), w.window.as_str(), w.window_minutes))
            .collect();
        assert_eq!(
            got,
            [
                ("gemini", "weekly", Some(10080)),
                ("gemini", "5h", Some(300)),
                ("3p", "weekly", Some(10080)),
                ("3p", "5h", Some(300)),
            ]
        );
        assert!(
            windows
                .iter()
                .all(|w| w.kind == "subscription" && w.resets_at.is_some())
        );
        assert!((windows[0].used_percent - 0.0678).abs() < 0.001);
        assert_eq!(windows[2].used_percent, 0.0);
    }

    #[test]
    fn rejects_non_quota_envelopes_and_distinguishes_missing_session() {
        let now = Utc::now();
        for bad in [
            br#"{"status":"SUCCESS","num_turns":1,"command":{"name":"usage","data":{"groups":[]}}}"#.as_slice(),
            br#"{"status":"SUCCESS","num_turns":0,"command":{"name":"credits","data":{"groups":[]}}}"#,
            br#"{"status":"SUCCESS","num_turns":0,"command":{"name":"usage","data":{"groups":[{"buckets":[{"id":"x","remaining_fraction":1.1}]}]}}}"#,
        ] {
            assert!(parse_usage(bad, now).is_err());
        }
        assert_eq!(
            parse_usage(br#"{"status":"SUCCESS","num_turns":0,"command":{"name":"usage","data":{"groups":[]}}}"#, now).unwrap_err(),
            NO_QUOTA
        );
        assert_eq!(
            parse_usage(b"Authentication required", now).unwrap_err(),
            AUTH_REQUIRED
        );
    }

    #[test]
    fn gates_old_versions_and_unsafe_preferences() {
        use VersionCheck::*;
        assert_eq!(check_version(b"1.1.10\n"), TooOld("1.1.10".into()));
        assert_eq!(check_version(b"1.1.11-alpha\n"), Unvalidated(None));
        assert_eq!(check_version(b"1.5.19-beta\n"), Unvalidated(None));
        assert_eq!(check_version(b"agy version 1.5.19\n"), Unvalidated(None));
        assert_eq!(check_version(b"1.1.11\n"), Supported);
        assert_eq!(check_version(b"1.4.0\r\n"), Supported);
        assert_eq!(check_version(b"1.5.2\n"), Supported);
        assert_eq!(check_version(b"1.5.19\n"), Supported);
        assert_eq!(check_version(b"v1.5.19\r\n"), Supported);
        assert_eq!(
            check_version(b"1.5.20\n"),
            Unvalidated(Some("1.5.20".into()))
        );
        assert_eq!(check_version(b"1.6.0\n"), Unvalidated(Some("1.6.0".into())));
        assert_eq!(check_version(b"2.0.0\n"), Unvalidated(Some("2.0.0".into())));
        // A CLI newer than validated is not "outdated": the message must not ask for an update.
        let newer = version_error(check_version(b"1.6.0")).unwrap();
        assert!(newer.starts_with("Version Antigravity non validée (agy 1.6.0)"));
        assert!(!newer.contains("Mettez"));
        let older = version_error(check_version(b"1.0.0")).unwrap();
        assert!(older.starts_with("Version Antigravity trop ancienne (agy 1.0.0)"));
        assert_eq!(version_error(check_version(b"1.5.19")), None);
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join(".gemini/antigravity-cli");
        std::fs::create_dir_all(&dir).unwrap();
        assert!(check_settings(home.path()).is_ok());
        for value in [
            r#"{"disableSlashCommands":true}"#,
            r#"{"modelProvider":"gemini"}"#,
            r#"{"disableSlashCommands":"false"}"#,
            r#"{"DISABLESLASHCOMMANDS":true}"#,
        ] {
            std::fs::write(dir.join("settings.json"), value).unwrap();
            assert!(check_settings(home.path()).is_err());
        }
        std::fs::write(
            dir.join("settings.json"),
            r#"{"disableSlashCommands":false}"#,
        )
        .unwrap();
        assert!(check_settings(home.path()).is_ok());
    }
}
