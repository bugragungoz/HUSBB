//! New versions of the program: which there are, fetching one and putting it in place.
//!
//! The project's releases on GitHub are asked over HTTPS with the `curl` that is part of Windows 10
//! and 11. Nothing is sent but the question itself. A file is used only when its SHA-256 is the one
//! GitHub gives for it.
//!
//! An installed copy is updated by the new installer, a portable one by the new exe. Neither can
//! happen while the program runs: see [`install`] and [`apply`].

use std::ffi::OsStr;
use std::fmt;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

const LATEST: &str = "https://api.github.com/repos/bugragungoz/HUSBB/releases/latest";
/// All files of the releases are under this.
const FILES: &str = "https://github.com/bugragungoz/HUSBB/releases/download/";
/// All releases, for the browser.
pub const PAGE: &str = "https://github.com/bugragungoz/HUSBB/releases";
/// No file of a release is larger.
const MOST_BYTES: u64 = 300 << 20;

/// The arguments with which a copy of the program finishes an update.
pub const APPLY: &str = "--apply-update";
/// The new version was started by the update: the old one may be about to end.
pub const AFTER: &str = "--after-update";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Version([u32; 3]);

impl Version {
    /// `0.4.1` or `v0.4.1`; `None` for anything else, such as a trial version.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.trim().trim_start_matches('v').split('.');
        let v = [parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?];
        parts.next().is_none().then_some(Version(v))
    }

    /// The version of this program.
    pub fn own() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version([0; 3]))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0[0], self.0[1], self.0[2])
    }
}

/// How this copy got here, and so how it is updated.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Installed,
    Portable,
}

impl Kind {
    /// The installer puts the license beside the program.
    pub fn of(exe: &Path) -> Self {
        if exe.with_file_name("LICENSE.txt").is_file() { Kind::Installed } else { Kind::Portable }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// In lower case hex.
    pub sha256: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Release {
    pub version: Version,
    /// `2026-12-24`
    pub date: String,
    pub page: String,
    pub assets: Vec<Asset>,
    /// What is new since this version, as plain lines.
    pub notes: String,
}

impl Release {
    /// The answer of GitHub to the question for the latest release. Files from elsewhere, or
    /// without a SHA-256, are left out.
    pub fn parse(json: &str) -> Result<Self, String> {
        let v: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("GitHub's answer cannot be read ({e})"))?;
        let text = |v: &serde_json::Value, k: &str| v[k].as_str().unwrap_or_default().to_string();
        let tag = text(&v, "tag_name");
        let version = Version::parse(&tag).ok_or_else(|| format!("GitHub's answer names no version ({tag:?})"))?;
        let assets = v["assets"].as_array().into_iter().flatten().filter_map(|a| {
            let sha256 = text(a, "digest").strip_prefix("sha256:")?.to_ascii_lowercase();
            let asset = Asset { name: text(a, "name"), url: text(a, "browser_download_url"), size: a["size"].as_u64()?, sha256 };
            let ours = asset.url == format!("{FILES}{tag}/{}", asset.name) && !asset.name.contains(['/', '\\']);
            let whole = asset.sha256.len() == 64 && asset.sha256.bytes().all(|b| b.is_ascii_hexdigit());
            (ours && whole && (1..=MOST_BYTES).contains(&asset.size)).then_some(asset)
        });
        Ok(Release {
            version,
            date: text(&v, "published_at").chars().take(10).collect(),
            page: format!("{PAGE}/tag/v{version}"),
            assets: assets.collect(),
            notes: plain(&text(&v, "body")),
        })
    }

    /// The file that updates a copy of this kind.
    pub fn asset(&self, kind: Kind) -> Option<&Asset> {
        let name = match kind {
            Kind::Installed => format!("HUSBB-{}-x64.msi", self.version),
            Kind::Portable => format!("HUSBB-{}.exe", self.version),
        };
        self.assets.iter().find(|a| a.name == name)
    }
}

/// Markdown as plain lines: no marks, a paragraph on one line.
fn plain(md: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut open = false;
    for line in md.lines() {
        let item = line.trim_start().strip_prefix("- ").or_else(|| line.trim_start().strip_prefix("* "));
        let heading = line.starts_with('#');
        let text: String = item.unwrap_or(line).trim_start_matches('#').trim().replace("**", "").replace(['*', '`'], "");
        if text.is_empty() {
            open = false;
        } else if item.is_some() || heading || !open {
            out.push(if item.is_some() { format!("\u{2022} {text}") } else { text });
            open = !heading;
        } else if let Some(last) = out.last_mut() {
            *last += " ";
            *last += &text;
        }
    }
    out.join("\n")
}

/// The parts of the CHANGELOG about versions after `have`, up to `new`.
pub fn notes_between(changelog: &str, have: Version, new: Version) -> String {
    let mut out = String::new();
    let mut on = false;
    for line in changelog.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            let v = rest.trim_start_matches('[').split(']').next().and_then(Version::parse);
            on = v.is_some_and(|v| v > have && v <= new);
            // (one version needs no heading of its own: the window names it)
            if on && !out.is_empty() {
                out += &format!("\n## Also in {}\n", v.map(|v| v.to_string()).unwrap_or_default());
            }
        } else if on {
            out += line;
            out.push('\n');
        }
    }
    plain(&out)
}

fn system_file(name: &str) -> PathBuf {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        root.join("System32").join(name).with_extension("exe")
    } else {
        PathBuf::from(name)
    }
}

/// `curl` that talks to `protocol` only, says nothing but errors, and opens no console window.
fn curl(protocol: &str) -> Command {
    let mut c = Command::new(system_file("curl"));
    c.args(["-q", "--silent", "--show-error", "--fail", "--location", "--max-redirs", "5", "--connect-timeout", "15"]);
    c.args(["--proto", &format!("={protocol}"), "--proto-redir", &format!("={protocol}"), "--user-agent", "HUSBB"]);
    c.stdin(Stdio::null());
    quiet(&mut c);
    c
}

#[cfg(windows)]
fn quiet(c: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    c.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn quiet(_: &mut Command) {}

/// What the end of a `curl` means for the person waiting.
fn trouble(code: Option<i32>, stderr: &[u8]) -> String {
    let said = String::from_utf8_lossy(stderr);
    let said = said.trim();
    match code {
        Some(5..=7) => "github.com cannot be reached. Is there a connection to the internet?".into(),
        Some(22) if said.contains("403") || said.contains("429") => "GitHub has had many questions from this network. Try again in an hour.".into(),
        Some(22) if said.contains("404") => "GitHub has no such file.".into(),
        Some(28) => "GitHub took too long to answer.".into(),
        Some(23) => "The file could not be written. Is the disk full?".into(),
        Some(35 | 51 | 58 | 60 | 77 | 80) => "No secure connection to GitHub was possible.".into(),
        _ => format!("The download failed ({said})"),
    }
}

fn no_curl(e: &io::Error) -> String {
    format!("curl, a part of Windows, could not be started ({e})")
}

fn get(url: &str, protocol: &str) -> Result<String, String> {
    let out = curl(protocol)
        .args(["--max-time", "25", "--max-filesize", "4000000", "--header", "Accept: application/vnd.github+json, */*", url])
        .output()
        .map_err(|e| no_curl(&e))?;
    if !out.status.success() {
        return Err(trouble(out.status.code(), &out.stderr));
    }
    String::from_utf8(out.stdout).map_err(|_| "GitHub's answer cannot be read".to_string())
}

/// Asks GitHub for the latest release; takes a second or so.
pub fn latest() -> Result<Release, String> {
    // (a file in place of GitHub, to try this out)
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("HUSBB_UPDATE_TRIAL") {
        return Release::parse(&get(&url, "file")?);
    }
    let mut r = Release::parse(&get(LATEST, "https")?)?;
    let own = Version::own();
    if r.version > own {
        let url = format!("https://raw.githubusercontent.com/bugragungoz/HUSBB/v{}/CHANGELOG.md", r.version);
        // (the release says it too, or its page)
        match get(&url, "https").map(|log| notes_between(&log, own, r.version)) {
            Ok(notes) if !notes.is_empty() => r.notes = notes,
            Ok(_) => {}
            Err(e) => log::info!("no CHANGELOG of {}: {e}", r.version),
        }
    }
    Ok(r)
}

fn sha256(path: &Path) -> io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Fetches `asset` into `dir` and compares its SHA-256. `progress` gets the bytes so far;
/// `cancel` ends it. A file that is there already, whole, is used again.
pub fn download(asset: &Asset, dir: &Path, cancel: &AtomicBool, progress: impl Fn(u64)) -> Result<PathBuf, String> {
    #[cfg(debug_assertions)]
    if std::env::var_os("HUSBB_UPDATE_TRIAL").is_some() {
        // (as slow as a network, to see it)
        for i in 0..20 {
            progress(asset.size * i / 20);
            std::thread::sleep(Duration::from_millis(100));
            if cancel.load(Ordering::Relaxed) {
                return Err("Cancelled".into());
            }
        }
    }
    download_over("https", asset, dir, cancel, progress)
}

fn download_over(protocol: &str, asset: &Asset, dir: &Path, cancel: &AtomicBool, progress: impl Fn(u64)) -> Result<PathBuf, String> {
    let file = dir.join(&asset.name);
    if sha256(&file).is_ok_and(|s| s == asset.sha256) {
        return Ok(file);
    }
    let cannot = |e: io::Error| format!("The file could not be saved in {} ({e})", dir.display());
    std::fs::create_dir_all(dir).map_err(cannot)?;
    let part = dir.join(format!("{}.part", asset.name));
    let mut child = curl(protocol)
        // (given up when next to nothing comes for half a minute)
        .args(["--speed-limit", "1000", "--speed-time", "30", "--max-filesize", &asset.size.to_string(), "--output"])
        .arg(&part)
        .arg(&asset.url)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| no_curl(&e))?;
    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Cancelled".into());
        }
        if let Some(s) = child.try_wait().map_err(cannot)? {
            break s;
        }
        progress(std::fs::metadata(&part).map_or(0, |m| m.len()));
        std::thread::sleep(Duration::from_millis(100));
    };
    if !status.success() {
        let mut said = Vec::new();
        if let Some(mut e) = child.stderr.take() {
            let _ = e.read_to_end(&mut said);
        }
        return Err(trouble(status.code(), &said));
    }
    if sha256(&part).map_err(cannot)? != asset.sha256 {
        return Err("The file is not the one GitHub names (its SHA-256 differs), so it was not used. Try again.".into());
    }
    std::fs::rename(&part, &file).map_err(cannot)?;
    Ok(file)
}

/// The name with which a portable copy goes on: `HUSBB-0.4.1.exe` becomes `HUSBB-0.4.2.exe`, a name
/// without a version stays.
fn next_name(exe: &Path, old: Version, new: Version) -> PathBuf {
    let name = exe.file_name().and_then(OsStr::to_str).unwrap_or("HUSBB.exe");
    exe.with_file_name(name.replace(&old.to_string(), &new.to_string()))
}

/// Puts the new portable exe `file` where `exe`, version `old`, is. The old one is kept: under its
/// name when that has the version in it, else as `HUSBB-0.4.1.exe`. (Windows lets a running program
/// be renamed, though not written over.) Returns the program to start.
fn replace_portable(file: &Path, exe: &Path, old: Version, new: Version) -> io::Result<PathBuf> {
    let to = next_name(exe, old, new);
    if to != exe {
        std::fs::copy(file, &to)?;
        return Ok(to);
    }
    let kept = (1..100)
        .map(|n| exe.with_file_name(if n == 1 { format!("HUSBB-{old}.exe") } else { format!("HUSBB-{old} ({n}).exe") }))
        .find(|p| !p.exists())
        .ok_or_else(|| io::Error::other("there are too many old copies beside it"))?;
    std::fs::rename(exe, &kept)?;
    if let Err(e) = std::fs::copy(file, exe) {
        // as it was
        let _ = std::fs::rename(&kept, exe);
        return Err(e);
    }
    Ok(to)
}

/// Starts what finishes the update once this program has ended, which it should then do. `file` is
/// what [`download`] returned, `exe` this program.
pub fn install(kind: Kind, file: &Path, exe: &Path, new: Version) -> Result<(), String> {
    match kind {
        Kind::Portable => {
            let to = replace_portable(file, exe, Version::own(), new)
                .map_err(|e| format!("{} could not be replaced ({e}). Is it in a folder you may write to?", exe.display()))?;
            Command::new(&to).arg(AFTER).spawn().map(drop).map_err(|e| format!("{} could not be started ({e})", to.display()))
        }
        Kind::Installed => {
            // the installer replaces the program's file: a copy of it, elsewhere, looks after that
            let helper = file.with_file_name("HUSBB-update.exe");
            let start = || {
                std::fs::copy(exe, &helper)?;
                Command::new(&helper).arg(APPLY).arg(file).arg(exe).spawn()
            };
            start().map(drop).map_err(|e| format!("The update could not be started ({e})"))
        }
    }
}

/// The part of the helper: installs `msi` over the copy whose program is `exe`, then starts that
/// again, whichever version it is now. The program must have ended. `Err` tells what went wrong.
pub fn apply(msi: &Path, exe: &Path) -> Result<(), String> {
    let mut c = Command::new(system_file("msiexec"));
    c.arg("/i").arg(msi).args(["/passive", "/norestart"]);
    keep_folder(&mut c, exe);
    let done = match c.status() {
        // (3010, 1641: done, Windows wants to be started again some time)
        Ok(s) if matches!(s.code(), Some(0 | 3010 | 1641)) => Ok(()),
        Ok(s) if s.code() == Some(1602) => Err("The update was cancelled. HUSBB is as it was.".to_string()),
        Ok(s) => Err(format!("The update was not installed (Windows Installer says {}). HUSBB is as it was.", s.code().unwrap_or(-1))),
        Err(e) => Err(format!("Windows Installer could not be started ({e})")),
    };
    let started = Command::new(exe).arg(AFTER).spawn();
    done.and(started.map(drop).map_err(|e| format!("The update is installed, but HUSBB could not be started ({e})")))
}

/// Installs into the folder it is in, when that is not the usual one.
#[cfg(windows)]
fn keep_folder(c: &mut Command, exe: &Path) {
    use std::os::windows::process::CommandExt;
    let usual = std::env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join("HUSBB"));
    if let Some(dir) = exe.parent().filter(|d| Some(*d) != usual.as_deref()) {
        // (the installer reads quotes in its own way)
        c.raw_arg(format!("INSTALLFOLDER=\"{}\"", dir.display()));
    }
}

#[cfg(not(windows))]
fn keep_folder(_: &mut Command, _: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("husbb update {name} {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    #[test]
    fn versions() {
        assert!(v("v0.4.10") > v("0.4.9") && v("1.0.0") > v("0.99.99") && v("0.4.1") == v("v0.4.1"));
        for bad in ["", "v1", "0.4", "0.4.1.2", "0.5.0-rc1", "latest"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
        assert_eq!(Version::own().to_string(), env!("CARGO_PKG_VERSION"));
    }

    fn answer(url: &str, digest: &str) -> String {
        format!(
            r#"{{"tag_name":"v9.8.7","published_at":"2026-12-24T19:07:21Z","body":"**New** things",
            "assets":[{{"name":"HUSBB-9.8.7.exe","size":5,"digest":{digest},"browser_download_url":"{url}"}},
            {{"name":"HUSBB-9.8.7-x64.msi","size":7,"digest":"sha256:{}","browser_download_url":"{FILES}v9.8.7/HUSBB-9.8.7-x64.msi"}}]}}"#,
            "ab".repeat(32)
        )
    }

    #[test]
    fn a_release_is_read_and_strange_files_left_out() {
        let sha = format!("\"sha256:{}\"", "0F".repeat(32));
        let good = format!("{FILES}v9.8.7/HUSBB-9.8.7.exe");
        let r = Release::parse(&answer(&good, &sha)).unwrap();
        assert_eq!((r.version, r.date.as_str(), r.notes.as_str()), (v("9.8.7"), "2026-12-24", "New things"));
        assert_eq!(r.asset(Kind::Portable).unwrap().sha256, "0f".repeat(32));
        assert!(r.asset(Kind::Installed).unwrap().name.ends_with(".msi"));
        // from elsewhere, of another version, without a sum, with half of one
        for (url, sha) in [
            ("https://example.com/HUSBB-9.8.7.exe", sha.as_str()),
            ("https://github.com/bugragungoz/HUSBB/releases/download/v9.8.6/HUSBB-9.8.7.exe", sha.as_str()),
            (good.as_str(), "null"),
            (good.as_str(), "\"sha256:0f0f\""),
        ] {
            let r = Release::parse(&answer(url, sha)).unwrap();
            assert_eq!(r.asset(Kind::Portable), None, "{url} {sha}");
            assert!(r.asset(Kind::Installed).is_some());
        }
        assert!(Release::parse("<html>").is_err() && Release::parse("{}").is_err());
    }

    #[test]
    fn notes_of_the_versions_between() {
        let log = "# Changelog\n\n## [0.6.0] - x\n\nLater\n\n## [0.5.0] - x\n\n### Added\n- **One** thing\n  over two lines.\n- `two`\n\n## [0.4.2] - x\n- Three\n\n## [0.4.1] - x\n- Old\n";
        assert_eq!(notes_between(log, v("0.4.1"), v("0.5.0")), "Added\n\u{2022} One thing over two lines.\n\u{2022} two\nAlso in 0.4.2\n\u{2022} Three");
        assert_eq!(notes_between(log, v("0.6.0"), v("0.6.0")), "");
        // the project's own
        let own = include_str!("../CHANGELOG.md");
        assert!(notes_between(own, v("0.4.0"), Version::own()).contains("title bar"), "the CHANGELOG has a section for this version");
    }

    /// With the real curl of the system, from a file in place of the network.
    #[test]
    fn a_file_is_fetched_and_compared() {
        let dir = folder("fetch");
        let from = dir.join("source.bin");
        std::fs::write(&from, b"hello").unwrap();
        let path = from.display().to_string().replace('\\', "/").replace(' ', "%20");
        let url = format!("file://{}{path}", if path.starts_with('/') { "" } else { "/" });
        let good = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        let asset = |name: &str, sha: &str| Asset { name: name.into(), url: url.clone(), size: 5, sha256: sha.into() };
        let go = AtomicBool::new(false);
        let got = download_over("file", &asset("a.bin", good), &dir.join("new"), &go, |_| {}).unwrap();
        assert_eq!(std::fs::read(&got).unwrap(), b"hello");
        // there already: no download (this address would fail)
        let again = Asset { url: "file:///nowhere".into(), ..asset("a.bin", good) };
        assert_eq!(download_over("file", &again, &dir.join("new"), &go, |_| {}), Ok(got));
        // not what it should be
        let e = download_over("file", &asset("b.bin", &"00".repeat(32)), &dir.join("new"), &go, |_| {}).unwrap_err();
        assert!(e.contains("SHA-256") && !dir.join("new/b.bin").exists(), "{e}");
        // only over the protocol asked for
        assert!(download_over("https", &asset("c.bin", good), &dir.join("new"), &go, |_| {}).is_err());
        let stop = AtomicBool::new(true);
        assert_eq!(download_over("file", &asset("d.bin", good), &dir.join("new"), &stop, |_| {}), Err("Cancelled".into()));
        assert!(get(&url, "file").is_ok_and(|t| t == "hello"));
    }

    #[test]
    fn a_portable_copy_is_replaced_and_the_old_one_kept() {
        let dir = folder("portable");
        let (new, plain, named) = (dir.join("new.bin"), dir.join("HUSBB.exe"), dir.join("Scope 0.4.1.exe"));
        for (p, text) in [(&new, "new"), (&plain, "old"), (&named, "old")] {
            std::fs::write(p, text).unwrap();
        }
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
        let (a, b) = (v("0.4.1"), v("0.4.2"));
        assert_eq!(replace_portable(&new, &plain, a, b).unwrap(), plain);
        assert_eq!((read("HUSBB.exe"), read("HUSBB-0.4.1.exe")), ("new".into(), "old".into()));
        assert_eq!(replace_portable(&new, &plain, a, b).unwrap(), plain);
        assert_eq!(read("HUSBB-0.4.1 (2).exe"), "new");
        assert_eq!(replace_portable(&new, &named, a, b).unwrap(), dir.join("Scope 0.4.2.exe"));
        assert_eq!((read("Scope 0.4.2.exe"), read("Scope 0.4.1.exe")), ("new".into(), "old".into()));
        // a new file that is not there leaves everything as it was
        assert!(replace_portable(&dir.join("none"), &plain, b, b).is_err());
        assert_eq!(read("HUSBB.exe"), "new");
        assert_eq!(Kind::of(&plain), Kind::Portable);
        std::fs::write(dir.join("LICENSE.txt"), "MIT").unwrap();
        assert_eq!(Kind::of(&plain), Kind::Installed);
    }
}
