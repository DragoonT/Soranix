//! Signs Soranix's packages and writes the `latest.json` that its updater reads.
//!
//!   sign-update new-key <key file>
//!       makes the key once, and says the public half that belongs in src/desktop/update.rs
//!   sign-update release <key file> <owner/name> <tag> <notes file> <folder>
//!       signs every package of ours in the folder and writes latest.json there
//!
//! The key file is secret: whoever has it can give every Soranix an update. It is never shown, and
//! must not be in the repository. Without it no update can be made that installed copies accept.
use base64::{prelude::BASE64_STANDARD, Engine};
use serde_json::{json, Map};
use std::{fs, path::Path, process::exit};

type Any<T> = Result<T, Box<dyn std::error::Error>>;
/// How a package's name ends, and what the updater calls it (src/desktop/update.rs).
const KINDS: [(&str, &str); 4] = [
    ("-windows-x64.msi", "windows-x86_64-msi"),
    ("-windows-x64.zip", "windows-x86_64-zip"),
    ("-macOS-arm64.dmg", "darwin-aarch64"),
    ("-linux-x86_64.AppImage", "linux-x86_64"),
];

fn new_key(file: &Path) -> Any<()> {
    if file.exists() {
        return Err("There is a key already. Copies out there only accept updates signed with it.".into());
    }
    let pair = minisign::KeyPair::generate_unencrypted_keypair(minisign::KeyAlgorithm::Ed25519)?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?
    }
    fs::write(file, pair.sk.to_box(Some("Soranix updates, SECRET"))?.to_string())?;
    println!("{}", pair.pk.to_base64());
    Ok(())
}
fn release(key: &Path, repo: &str, tag: &str, notes: &Path, folder: &Path) -> Any<()> {
    let secret = minisign::SecretKeyBox::from_string(&fs::read_to_string(key)?)?.into_unencrypted_secret_key()?;
    let public = minisign::PublicKey::from_secret_key(&secret)?;
    let (mut version, mut platforms) = (String::new(), Map::new());
    let mut files: Vec<_> = fs::read_dir(folder)?.collect::<Result<_, _>>()?;
    files.sort_by_key(|f| f.file_name());
    for file in files {
        let name = file.file_name().to_string_lossy().into_owned();
        let Some(rest) = name.strip_prefix("Soranix-Rust-") else { continue };
        let Some((v, kind)) = KINDS.iter().find_map(|(end, kind)| Some((rest.strip_suffix(end)?, kind))) else {
            continue;
        };
        if !version.is_empty() && version != v {
            return Err(format!("Two versions in {}: {version} and {v}", folder.display()).into());
        }
        version = v.into();
        // The name is signed, too: so nobody can offer an old package as a new one.
        let data = fs::read(file.path())?;
        let signature = minisign::sign(Some(&public), &secret, &data[..], Some(&format!("file:{name}")), Some("Soranix update"))?;
        minisign::verify(&public, &signature, std::io::Cursor::new(&data), true, false, false)?;
        let text = signature.to_string();
        fs::write(folder.join(format!("{name}.sig")), &text)?;
        platforms.insert(
            kind.to_string(),
            json!({
                "url": format!("https://github.com/{repo}/releases/download/{tag}/{name}"),
                "size": data.len(),
                "signature": BASE64_STANDARD.encode(text),
            }),
        );
        println!("signed {name}")
    }
    if platforms.is_empty() {
        return Err(format!("No package in {}", folder.display()).into());
    }
    let all = json!({ "version": version, "notes": fs::read_to_string(notes)?.trim(), "platforms": platforms });
    fs::write(folder.join("latest.json"), serde_json::to_string_pretty(&all)? + "\n")?;
    println!("latest.json: {version} for {}", platforms_named(&all));
    Ok(())
}
fn platforms_named(all: &serde_json::Value) -> String {
    let names = all["platforms"].as_object().map(|p| p.keys().cloned().collect::<Vec<_>>());
    names.unwrap_or_default().join(", ")
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args[..] {
        ["new-key", file] => new_key(Path::new(file)),
        ["release", key, repo, tag, notes, folder] => {
            release(Path::new(key), repo, tag, Path::new(notes), Path::new(folder))
        }
        _ => Err("usage: sign-update new-key <key file> | release <key file> <owner/name> <tag> <notes file> <folder>".into()),
    };
    if let Err(e) = done {
        eprintln!("{e}");
        exit(1)
    }
}
