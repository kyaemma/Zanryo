//! Manifeste de publication signé : quelle version de Zanryo Desktop installer, d'où, avec quelle
//! empreinte. Le même `Zanryo-Installer.exe` sert ainsi plusieurs versions de Desktop sans être
//! recompilé. Il n'embarque que la clé publique, vérifie la signature avant tout téléchargement,
//! et refuse un manifeste expiré, rejoué ou plus ancien que ce qui est déjà installé.
//!
//! Chaque système a son manifeste, au même format et signé avec la même clé :
//! `zanryo-release.json` (Windows, nom d'origine gardé pour les installeurs déjà distribués) et
//! `zanryo-release-linux-x64.json` (Linux). Chacun ne désigne que le paquet de son système.
//!
//! Pas encore de release Linux : sous Linux, seules les commandes `--check-release` et
//! `--verify-release` s'en servent ; l'installation pose un build local (`local.rs`).
#![cfg_attr(target_os = "linux", allow(dead_code))]
//!
//! Formats : ceux de `tauri signer` (minisign, Ed25519 sur empreinte BLAKE2b). La clé publique et
//! la signature sont du texte minisign encodé en base64 ; le texte minisign brut est aussi accepté.
use crate::{
    lang::tr,
    package::{Package, Receipt},
};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::Deserialize;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Canal suivi par cet installeur ; un manifeste d'un autre canal est refusé.
pub const CHANNEL: &str = "beta";
#[cfg(windows)]
pub const MANIFEST_NAME: &str = "zanryo-release.json";
#[cfg(windows)]
pub const SIGNATURE_NAME: &str = "zanryo-release.json.sig";
/// Nom du fichier de l'installeur publié, pour dire lequel télécharger.
#[cfg(windows)]
pub const INSTALLER_NAME: &str = "Zanryo-Installer.exe";
#[cfg(not(windows))]
pub const MANIFEST_NAME: &str = "zanryo-release-linux-x64.json";
#[cfg(not(windows))]
pub const SIGNATURE_NAME: &str = "zanryo-release-linux-x64.json.sig";
#[cfg(not(windows))]
pub const INSTALLER_NAME: &str = "Zanryo-Installer-linux-x64";
/// Adresse fixe du canal : une release GitHub dont seuls le manifeste et sa signature changent.
pub const CHANNEL_URL: &str = "https://github.com/kyaemma/Zanryo/releases/download/channel-beta";
const SCHEMA: u64 = 1;
const MAX_DOCUMENT: usize = 64 * 1024;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
// `schema` et `minimum_installer` sont contrôlés avant ; gardés pour refuser tout champ inconnu.
#[allow(dead_code)]
struct Manifest {
    schema: u64,
    channel: String,
    serial: u64,
    expires: String,
    minimum_installer: String,
    desktop: Package,
}

/// Une publication vérifiée : signature, canal, dates, rang et paquet.
#[derive(Clone, Debug)]
pub struct Release {
    pub serial: u64,
    pub expires: String,
    pub desktop: Package,
}

/// Ce qu'un manifeste doit respecter sur cette machine.
pub struct Rules {
    pub installer: Version,
    /// Jours depuis le 1970-01-01, en UTC.
    pub today: i64,
    /// Rang minimal fixé à la compilation : les manifestes plus anciens sont refusés.
    pub minimum_serial: u64,
    /// Version Desktop et rang du manifeste de l'installation en place.
    pub installed: Option<(Option<Version>, u64)>,
}
impl Rules {
    pub fn current(installed: Option<&Receipt>) -> Self {
        Self {
            installer: installer_version(),
            today: today(),
            minimum_serial: minimum_serial(),
            installed: installed.map(|r| (Version::parse(&r.desktop).ok(), r.serial)),
        }
    }
}

pub fn installer_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("version de l'installeur")
}
fn minimum_serial() -> u64 {
    option_env!("ZANRYO_MINIMUM_SERIAL").and_then(|s| s.parse().ok()).unwrap_or(0)
}

/// Clé publique de publication, fixée à la compilation (voir `build.rs`).
pub fn embedded_key_text() -> Result<&'static str> {
    let text = include_str!(concat!(env!("OUT_DIR"), "/release.pub")).trim();
    ensure!(
        !text.is_empty(),
        "{}",
        tr(
            "Build de développement : aucune clé de publication embarquée. Construire via le script de distribution.",
            "Development build: no release key embedded. Build it with the distribution script."
        )
    );
    Ok(text)
}
pub fn embedded_key() -> Result<PublicKey> {
    decode_key(embedded_key_text()?)
}

/// Texte minisign, en clair ou encodé en base64 comme le produit `tauri signer`.
fn minisign_text(text: &str) -> Result<String> {
    let text = text.trim();
    if text.starts_with("untrusted comment:") {
        return Ok(text.to_owned());
    }
    let bytes = STANDARD.decode(text.as_bytes()).ok().context("base64")?;
    Ok(String::from_utf8(bytes).ok().context("utf-8")?.trim().to_owned())
}
pub fn decode_key(text: &str) -> Result<PublicKey> {
    let invalid = || tr("Clé publique de publication invalide", "Invalid release public key");
    let text = text.trim();
    if text.starts_with("RW") && !text.contains('\n') {
        return PublicKey::from_base64(text).ok().context(invalid());
    }
    PublicKey::decode(&minisign_text(text).context(invalid())?).ok().context(invalid())
}
/// Identifiant de la clé, tel que minisign l'affiche (« minisign public key: … »).
pub fn key_id(text: &str) -> Result<String> {
    decode_key(text)?;
    let text = minisign_text(text).unwrap_or_else(|_| text.trim().to_owned());
    let line = text.lines().find(|l| l.starts_with("RW")).context("RW")?;
    let raw = STANDARD.decode(line.trim())?;
    let id = u64::from_le_bytes(raw[2..10].try_into()?);
    Ok(format!("{id:016X}"))
}

fn bad_signature() -> &'static str {
    tr(
        "Signature du manifeste invalide : ce fichier n'a pas été publié avec la clé de Zanryo.",
        "Invalid manifest signature: this file was not published with Zanryo's key.",
    )
}
/// Vérifie la signature du manifeste. Les signatures minisign « legacy » (sans empreinte) sont
/// refusées : `tauri signer` n'en produit pas.
pub fn verify(key: &PublicKey, manifest: &[u8], signature: &str) -> Result<()> {
    let text = minisign_text(signature).ok().context(bad_signature())?;
    let signature = Signature::decode(&text).ok().context(bad_signature())?;
    key.verify(manifest, &signature, false).ok().context(bad_signature())?;
    Ok(())
}

/// Règles du manifeste, après la signature. Aussi utilisé seul, avant signature, pour contrôler
/// un manifeste fraîchement produit.
pub fn check(manifest: &[u8], rules: &Rules) -> Result<Release> {
    ensure!(manifest.len() <= MAX_DOCUMENT, "{}", tr("Manifeste trop volumineux", "Manifest too large"));
    let invalid = || tr("Manifeste de publication illisible", "Unreadable release manifest");
    let value: serde_json::Value = serde_json::from_slice(manifest).ok().context(invalid())?;
    // Lus en premier : un installeur trop ancien doit le dire, même face à un format plus récent.
    let minimum = value
        .get("minimum_installer")
        .and_then(|v| v.as_str())
        .and_then(|v| Version::parse(v).ok())
        .context(invalid())?;
    ensure!(
        minimum <= rules.installer,
        "{}",
        trf!(
            "Cet installeur ({}) est trop ancien pour la version publiée : téléchargez le dernier {} (version {} ou plus).",
            "This installer ({}) is too old for the published version: download the latest {} (version {} or later).",
            rules.installer,
            INSTALLER_NAME,
            minimum
        )
    );
    let schema = value.get("schema").and_then(|v| v.as_u64());
    ensure!(
        schema == Some(SCHEMA),
        "{}",
        trf!(
            "Format de manifeste non pris en charge ({:?}) : téléchargez le dernier {}.",
            "Unsupported manifest format ({:?}): download the latest {}.",
            schema,
            INSTALLER_NAME
        )
    );
    let m: Manifest = serde_json::from_value(value)
        .map_err(|e| anyhow::anyhow!("{} : {e}", invalid()))?;
    ensure!(
        m.channel == CHANNEL,
        "{}",
        trf!("Canal inattendu : {}", "Unexpected channel: {}", m.channel)
    );
    let version = m.desktop.validate()?;
    let expires = parse_date(&m.expires)?;
    ensure!(
        rules.today <= expires,
        "{}",
        trf!(
            "Manifeste expiré depuis le {} : la publication n'a pas été renouvelée. Réessayez plus tard, ou vérifiez la date de l'ordinateur.",
            "Manifest expired on {}: the release was not renewed. Try again later, or check the computer's date.",
            m.expires
        )
    );
    ensure!(
        m.serial >= rules.minimum_serial,
        "{}",
        trf!(
            "Manifeste plus ancien que cet installeur (n° {} < {}) : rejeu refusé.",
            "Manifest older than this installer (no. {} < {}): replay refused.",
            m.serial,
            rules.minimum_serial
        )
    );
    if let Some((installed, serial)) = &rules.installed {
        if let Some(installed) = installed {
            ensure!(
                version >= *installed,
                "{}",
                trf!(
                    "La version publiée ({}) est plus ancienne que celle installée ({}) : retour en arrière refusé.",
                    "The published version ({}) is older than the installed one ({}): downgrade refused.",
                    version,
                    installed
                )
            );
        }
        ensure!(
            m.serial >= *serial,
            "{}",
            trf!(
                "Manifeste plus ancien que celui de l'installation (n° {} < {}) : rejeu refusé.",
                "Manifest older than the installed one (no. {} < {}): replay refused.",
                m.serial,
                serial
            )
        );
    }
    Ok(Release { serial: m.serial, expires: m.expires, desktop: m.desktop })
}

/// Signature puis règles : la seule porte d'entrée d'un manifeste téléchargé.
pub fn open(key: &PublicKey, manifest: &[u8], signature: &str, rules: &Rules) -> Result<Release> {
    verify(key, manifest, signature)?;
    check(manifest, rules)
}

/// Récupère la publication du canal, vérifiée. Un échec de signature est retenté une fois : le
/// manifeste et sa signature sont remplacés l'un après l'autre lors d'une publication.
pub fn fetch(installed: Option<&Receipt>) -> Result<Release> {
    let key = embedded_key()?;
    let rules = Rules::current(installed);
    let (manifest, signature) = documents()?;
    match verify(&key, &manifest, &signature) {
        Ok(()) => check(&manifest, &rules),
        Err(_) => {
            std::thread::sleep(Duration::from_secs(3));
            let (manifest, signature) = documents()?;
            open(&key, &manifest, &signature, &rules)
        }
    }
}

/// Build de qualification : manifeste, signature et paquet viennent d'un dossier local fixé à la
/// compilation. Toujours vérifiés comme en vrai ; jamais compilé dans une distribution.
#[cfg(feature = "qualification")]
fn documents() -> Result<(Vec<u8>, String)> {
    let dir = std::path::Path::new(env!("ZANRYO_QUALIFY_DIR"));
    Ok((std::fs::read(dir.join(MANIFEST_NAME))?, std::fs::read_to_string(dir.join(SIGNATURE_NAME))?))
}
#[cfg(not(feature = "qualification"))]
fn documents() -> Result<(Vec<u8>, String)> {
    tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(async {
        let client = reqwest::Client::builder()
            .https_only(true)
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(30))
            .build()?;
        let manifest = small(&client, &format!("{CHANNEL_URL}/{MANIFEST_NAME}")).await?;
        let signature = small(&client, &format!("{CHANNEL_URL}/{SIGNATURE_NAME}")).await?;
        let signature = String::from_utf8(signature).ok().context(bad_signature())?;
        Ok((manifest, signature))
    })
}
#[cfg(not(feature = "qualification"))]
async fn small(client: &reqwest::Client, url: &str) -> Result<Vec<u8>> {
    let unavailable = || {
        tr(
            "Publication introuvable sur GitHub. Vérifiez votre connexion, puis réessayez.",
            "Release not found on GitHub. Check your connection, then try again.",
        )
    };
    let mut response = client.get(url).send().await.context(unavailable())?.error_for_status().context(unavailable())?;
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        body.extend_from_slice(&chunk);
        ensure!(body.len() <= MAX_DOCUMENT, "{}", tr("Manifeste trop volumineux", "Manifest too large"));
    }
    Ok(body)
}

/// Aujourd'hui, en jours depuis le 1970-01-01 (UTC).
pub fn today() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| (d.as_secs() / 86400) as i64).unwrap_or(0)
}
/// `AAAA-MM-JJ` strict, en jours depuis le 1970-01-01.
pub fn parse_date(text: &str) -> Result<i64> {
    let invalid = || trf!("Date invalide : {}", "Invalid date: {}", text);
    let b = text.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        bail!(invalid());
    }
    let num = |r: std::ops::Range<usize>| -> Result<i64> {
        ensure!(b[r.clone()].iter().all(u8::is_ascii_digit), invalid());
        Ok(text[r].parse()?)
    };
    let (y, m, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days_in = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    ensure!((1..=12).contains(&m) && d >= 1 && d <= days_in[(m - 1) as usize], invalid());
    // Jours depuis l'époque, d'après l'algorithme civil de H. Hinnant.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Ok(era * 146097 + doe - 719468)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    /// Clé de test jetable, créée pour chaque essai, aux formats de `tauri signer`.
    struct TestKey {
        pair: minisign::KeyPair,
    }
    impl TestKey {
        fn new() -> Self {
            Self { pair: minisign::KeyPair::generate_unencrypted_keypair().unwrap() }
        }
        fn public(&self) -> String {
            STANDARD.encode(self.pair.pk.to_box().unwrap().to_string())
        }
        fn sign(&self, data: &[u8]) -> String {
            let sig = minisign::sign(Some(&self.pair.pk), &self.pair.sk, data, None, None).unwrap();
            STANDARD.encode(sig.to_string())
        }
    }
    fn manifest(version: &str, serial: u64, expires: &str, minimum: &str) -> String {
        format!(
            r#"{{"schema":1,"channel":"beta","serial":{serial},"expires":"{expires}","minimum_installer":"{minimum}","desktop":{{"version":"{version}","url":"https://github.com/kyaemma/Zanryo/releases/download/v{version}/Zanryo-{version}-{}.zip","sha256":"{}","size":1234}}}}"#,
            crate::package::TARGET,
            format!("{:x}", Sha256::digest(b"zip"))
        )
    }
    fn rules(today: &str) -> Rules {
        Rules {
            installer: Version::parse("0.1.0-beta.1").unwrap(),
            today: parse_date(today).unwrap(),
            minimum_serial: 0,
            installed: None,
        }
    }
    fn message(r: Result<Release>) -> String {
        format!("{:#}", r.unwrap_err())
    }

    #[test]
    fn signed_manifest_opens_and_any_change_is_refused() {
        let key = TestKey::new();
        let pk = decode_key(&key.public()).unwrap();
        let doc = manifest("0.1.0-beta.2", 7, "2027-06-01", "0.1.0-beta.1");
        let sig = key.sign(doc.as_bytes());
        let release = open(&pk, doc.as_bytes(), &sig, &rules("2026-11-30")).unwrap();
        assert_eq!((release.desktop.version.as_str(), release.serial), ("0.1.0-beta.2", 7));
        // Un octet changé, une autre clé, une signature tronquée : refusés.
        let tampered = doc.replace("beta.2", "beta.3");
        assert!(open(&pk, tampered.as_bytes(), &sig, &rules("2026-11-30")).is_err());
        let other = decode_key(&TestKey::new().public()).unwrap();
        assert!(open(&other, doc.as_bytes(), &sig, &rules("2026-11-30")).is_err());
        assert!(open(&pk, doc.as_bytes(), &sig[..sig.len() / 2], &rules("2026-11-30")).is_err());
        assert!(open(&pk, doc.as_bytes(), "", &rules("2026-11-30")).is_err());
        // Le texte minisign brut est accepté aussi.
        let raw = String::from_utf8(STANDARD.decode(&sig).unwrap()).unwrap();
        open(&pk, doc.as_bytes(), &raw, &rules("2026-11-30")).unwrap();
    }

    #[test]
    fn legacy_signatures_are_refused() {
        // Signature minisign « legacy » (algorithme Ed, sans empreinte) : jamais produite par
        // `tauri signer`, refusée. Construite à la main à partir d'une signature valide.
        let key = TestKey::new();
        let pk = decode_key(&key.public()).unwrap();
        let doc = manifest("0.1.0-beta.2", 1, "2027-06-01", "0.1.0-beta.1");
        let text = String::from_utf8(STANDARD.decode(key.sign(doc.as_bytes())).unwrap()).unwrap();
        let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
        let mut bin = STANDARD.decode(&lines[1]).unwrap();
        bin[0..2].copy_from_slice(b"Ed");
        lines[1] = STANDARD.encode(bin);
        assert!(verify(&pk, doc.as_bytes(), &lines.join("\n")).is_err());
    }

    #[test]
    fn expiry_minimum_installer_and_format() {
        let doc = manifest("0.1.0-beta.2", 1, "2026-12-31", "0.1.0-beta.1");
        check(doc.as_bytes(), &rules("2026-12-31")).unwrap();
        assert!(message(check(doc.as_bytes(), &rules("2027-01-01"))).contains("2026-12-31"));
        // Installeur trop ancien : dit en premier, même pour un format inconnu.
        let newer = manifest("0.2.0", 1, "2027-06-01", "0.2.0").replace(r#""schema":1"#, r#""schema":2"#);
        assert!(message(check(newer.as_bytes(), &rules("2026-11-30"))).contains(&format!("{INSTALLER_NAME} (version 0.2.0")));
        let unknown_schema = manifest("0.1.0", 1, "2027-06-01", "0.1.0-beta.1").replace(r#""schema":1"#, r#""schema":2"#);
        assert!(check(unknown_schema.as_bytes(), &rules("2026-11-30")).is_err());
        let extra = manifest("0.1.0", 1, "2027-06-01", "0.1.0-beta.1").replace(r#""schema":1"#, r#""schema":1,"note":"x""#);
        assert!(check(extra.as_bytes(), &rules("2026-11-30")).is_err());
        let other = manifest("0.1.0", 1, "2027-06-01", "0.1.0-beta.1").replace(r#""channel":"beta""#, r#""channel":"stable""#);
        assert!(check(other.as_bytes(), &rules("2026-11-30")).is_err());
        assert!(check(b"not json", &rules("2026-11-30")).is_err());
    }

    #[test]
    fn package_fields_are_constrained() {
        let base = manifest("0.1.0-beta.2", 1, "2027-06-01", "0.1.0-beta.1");
        for (from, to) in [
            ("releases/download/v0.1.0-beta.2/", "releases/download/v0.1.0-beta.1/"),
            ("https://github.com/kyaemma/", "https://github.com/someone/"),
            ("https://", "http://"),
            (r#""size":1234"#, r#""size":0"#),
            (r#""size":1234"#, r#""size":9999999999"#),
        ] {
            let doc = base.replace(from, to);
            assert!(check(doc.as_bytes(), &rules("2026-11-30")).is_err(), "{to}");
        }
        let short = base.replace(&format!("{:x}", Sha256::digest(b"zip")), "abc");
        assert!(check(short.as_bytes(), &rules("2026-11-30")).is_err());
        // Version qui n'est pas du semver strict (« v », métadonnées de build, zéros de tête).
        for bad in ["v0.1.0", "0.1.0+local", "0.01.0", "0.1"] {
            let doc = manifest(bad, 1, "2027-06-01", "0.1.0-beta.1");
            assert!(check(doc.as_bytes(), &rules("2026-11-30")).is_err(), "{bad}");
        }
    }

    #[test]
    fn downgrade_and_replay_are_refused() {
        let installed = |v: &str, serial| Receipt { desktop: v.into(), installer: "0.1.0-beta.1".into(), serial, startup: false };
        let mut r = rules("2026-11-30");
        r.installed = Rules::current(Some(&installed("0.1.0-beta.10", 5))).installed;
        // Plus récente (beta.10 < beta.11, ordre numérique) ou identique : acceptée.
        check(manifest("0.1.0-beta.11", 6, "2027-06-01", "0.1.0-beta.1").as_bytes(), &r).unwrap();
        check(manifest("0.1.0-beta.10", 5, "2027-06-01", "0.1.0-beta.1").as_bytes(), &r).unwrap();
        // Plus ancienne : refusée, même avec un rang plus élevé.
        assert!(message(check(manifest("0.1.0-beta.9", 9, "2027-06-01", "0.1.0-beta.1").as_bytes(), &r)).contains("0.1.0-beta.10"));
        // Ancien manifeste rejoué : refusé, même pour la même version.
        assert!(check(manifest("0.1.0-beta.10", 4, "2027-06-01", "0.1.0-beta.1").as_bytes(), &r).is_err());
        // Rang minimal de l'installeur.
        let mut r = rules("2026-11-30");
        r.minimum_serial = 3;
        assert!(check(manifest("0.1.0", 2, "2027-06-01", "0.1.0-beta.1").as_bytes(), &r).is_err());
        check(manifest("0.1.0", 3, "2027-06-01", "0.1.0-beta.1").as_bytes(), &r).unwrap();
        // Reçu ancien format, version illisible : seul le rang compte.
        let mut r = rules("2026-11-30");
        r.installed = Rules::current(Some(&installed("test", 0))).installed;
        check(manifest("0.1.0-beta.1", 1, "2027-06-01", "0.1.0-beta.1").as_bytes(), &r).unwrap();
    }

    #[test]
    fn real_tauri_signer_output_is_accepted() {
        // Produits par `bun run tauri signer sign` avec une clé de test (dont la partie privée
        // n'est pas dans le dépôt) : le format réel de la procédure de signature.
        let pub_text = include_str!("../fixtures/test-release.pub");
        let doc = include_bytes!("../fixtures/zanryo-release.json");
        let sig = include_str!("../fixtures/zanryo-release.json.sig");
        let pk = decode_key(pub_text).unwrap();
        verify(&pk, doc, sig).unwrap();
        // Le manifeste de test désigne le paquet Windows : ses règles ne se vérifient que là.
        #[cfg(windows)]
        {
            let release = open(&pk, doc, sig, &rules("2026-11-30")).unwrap();
            assert_eq!(release.desktop.version, "0.1.0-beta.1");
        }
        assert_eq!(key_id(pub_text).unwrap(), "6C8B4CFE22AC1139");
        let mut changed = doc.to_vec();
        changed[20] ^= 1;
        assert!(verify(&pk, &changed, sig).is_err());
    }

    #[test]
    fn embedded_key_is_valid_when_present() {
        if let Ok(text) = embedded_key_text() {
            decode_key(text).unwrap();
        }
    }

    #[test]
    fn dates() {
        assert_eq!(parse_date("1970-01-01").unwrap(), 0);
        assert_eq!(parse_date("2000-03-01").unwrap(), 11017);
        assert_eq!(parse_date("2028-02-29").unwrap() + 1, parse_date("2028-03-01").unwrap());
        for bad in ["2027-02-29", "2026-13-01", "2026-00-10", "2026-1-01", "26-01-01x", "2026/01/01", "２026-01-01"] {
            assert!(parse_date(bad).is_err(), "{bad}");
        }
        let now = today();
        assert!(now > parse_date("2026-01-01").unwrap());
    }
}
