//! Embarque la clé publique de publication, et elle seule : le manifeste signé dit ensuite quelle
//! version de Zanryo Desktop installer. Aucune clé privée n'est lue ici.
//!
//! - `ZANRYO_RELEASE_PUBKEY=<chemin>` : clé publique à embarquer (format `tauri signer`) ;
//! - `ZANRYO_RELEASE_PUBKEY=none` : aucune clé (build de contrôle, ne peut rien installer) ;
//! - sinon `keys/release.pub` si le fichier existe, ou aucune clé.
fn main() {
    println!("cargo:rerun-if-env-changed=ZANRYO_RELEASE_PUBKEY");
    println!("cargo:rerun-if-env-changed=ZANRYO_MINIMUM_SERIAL");
    println!("cargo:rerun-if-changed=keys/release.pub");
    println!("cargo:rerun-if-env-changed=ZANRYO_QUALIFY_INSTANCE");
    let instance = std::env::var("ZANRYO_QUALIFY_INSTANCE").unwrap_or_default();
    assert!(
        instance.len() <= 24
            && instance
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()),
        "ZANRYO_QUALIFY_INSTANCE must contain only lowercase ASCII letters or digits"
    );
    let (suffix, label) = if instance.is_empty() {
        (String::new(), String::new())
    } else {
        (format!(".{instance}"), format!(" {instance}"))
    };
    println!("cargo:rustc-env=ZANRYO_QUALIFY_SUFFIX={suffix}");
    println!("cargo:rustc-env=ZANRYO_QUALIFY_LABEL={label}");
    let path = match std::env::var("ZANRYO_RELEASE_PUBKEY") {
        Ok(v) if v == "none" => None,
        Ok(v) => Some(std::path::PathBuf::from(v)),
        Err(_) => Some("keys/release.pub".into()).filter(|p: &std::path::PathBuf| p.exists()),
    };
    let key = path
        .map(|p| {
            println!("cargo:rerun-if-changed={}", p.display());
            let text = std::fs::read_to_string(&p)
                .unwrap_or_else(|e| panic!("clé publique {}: {e}", p.display()));
            // Une clé publique minisign tient en ~150 caractères ; une clé privée en ~350.
            assert!(
                text.trim().len() < 256 && !text.contains("secret key"),
                "{} ressemble à une clé privée : seule la clé publique (.pub) s'embarque",
                p.display()
            );
            text.trim().to_owned()
        })
        .unwrap_or_default();
    if let Ok(serial) = std::env::var("ZANRYO_MINIMUM_SERIAL") {
        serial
            .parse::<u64>()
            .expect("ZANRYO_MINIMUM_SERIAL doit être un entier");
    }
    std::fs::write(
        std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("release.pub"),
        key,
    )
    .unwrap();
}
