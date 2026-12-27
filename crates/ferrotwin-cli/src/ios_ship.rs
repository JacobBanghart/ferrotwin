//! Shipping to iOS, on a Mac: `ferrotwin run ios` (the app on a simulator, booted if it isn't,
//! installed, launched, and its output followed) and `ferrotwin build ios --archive` (an .xcarchive
//! and an .ipa for devices, signed as ferrotwin.toml's `[ios]` says). `ferrotwin doctor` checks what
//! signing needs with [`doctor`].
//!
//! ```toml
//! [ios]
//! team = "ABCDE12345"        # the Apple Developer team id (FERROTWIN_IOS_TEAM overrides it)
//! export = "development"     # development | ad-hoc | app-store | enterprise
//! # profile = "My App Store" # manual signing with this provisioning profile (name or UUID)
//! # provisioning-updates = false  # automatic signing with what's on this Mac only
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::ios::{TARGETS, product_name};
use crate::project::Project;
use crate::util::{run, write, xml};

/// How an archive is exported: who can install the .ipa.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Export {
    /// The team's registered devices, debuggable (Apple Development).
    #[default]
    Development,
    /// The devices in an ad-hoc profile (Apple Distribution).
    AdHoc,
    /// App Store Connect and TestFlight; ferrotwin only writes the .ipa, it never uploads.
    AppStore,
    /// An enterprise team's own distribution.
    Enterprise,
}

impl Export {
    const NAMES: [(&'static str, Export); 4] =
        [("development", Export::Development), ("ad-hoc", Export::AdHoc), ("app-store", Export::AppStore), ("enterprise", Export::Enterprise)];

    fn name(self) -> &'static str {
        Export::NAMES.iter().find(|(_, e)| *e == self).map(|(n, _)| *n).unwrap_or_default()
    }

    /// ExportOptions.plist's `method`, in Xcode 15.3's names (the old ones are deprecated).
    fn method(self) -> &'static str {
        match self {
            Export::Development => "debugging",
            Export::AdHoc => "release-testing",
            Export::AppStore => "app-store-connect",
            Export::Enterprise => "enterprise",
        }
    }

    /// The kind of certificate that signs it.
    fn certificate(self) -> &'static str {
        match self {
            Export::Development => "Apple Development",
            _ => "Apple Distribution",
        }
    }
}

/// ferrotwin.toml's `[ios]`: how a device build is signed.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Signing {
    pub(crate) team: Option<String>,
    pub(crate) export: Export,
    /// Manual signing with this profile (its name or UUID); none: automatic signing.
    pub(crate) profile: Option<String>,
    /// Lets automatic signing reach the team's account (xcodebuild -allowProvisioningUpdates):
    /// register the app id, make the profile and certificates, as Xcode's own automatic signing
    /// does. Off: only what's on this Mac.
    pub(crate) provisioning_updates: bool,
}

impl Signing {
    pub(crate) fn load(sections: &BTreeMap<String, toml::Table>) -> Result<Signing, String> {
        Signing::from(sections, std::env::var("FERROTWIN_IOS_TEAM").ok().filter(|t| !t.is_empty()))
    }

    fn from(sections: &BTreeMap<String, toml::Table>, env_team: Option<String>) -> Result<Signing, String> {
        let mut signing = Signing { provisioning_updates: true, ..Signing::default() };
        let text = |key: &str, value: &toml::Value| value.as_str().map(str::to_owned).ok_or_else(|| format!("ferrotwin.toml [ios] {key} is a string: {key} = \"…\""));
        for (key, value) in sections.get("ios").into_iter().flatten() {
            match key.as_str() {
                "team" => signing.team = Some(text(key, value)?),
                "export" => {
                    let name = text(key, value)?;
                    signing.export = Export::NAMES.iter().find(|(n, _)| *n == name).map(|(_, e)| *e).ok_or_else(|| {
                        format!("ferrotwin.toml [ios] export = \"{name}\": it's one of {}", Export::NAMES.map(|(n, _)| n).join(", "))
                    })?;
                }
                "profile" => signing.profile = Some(text(key, value)?).filter(|p| !p.is_empty()),
                "provisioning-updates" => {
                    signing.provisioning_updates = value.as_bool().ok_or("ferrotwin.toml [ios] provisioning-updates is true or false")?;
                }
                // The app's shape, read by crate::ios::Shape.
                "devices" | "full-screen" | "info" | "privacy" => {}
                _ => return Err(format!("ferrotwin.toml [ios] has no `{key}` (it has team, export, profile, provisioning-updates, devices, full-screen, info, privacy)")),
            }
        }
        if env_team.is_some() {
            signing.team = env_team;
        }
        if let Some(team) = &signing.team
            && (team.len() != 10 || !team.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()))
        {
            return Err(format!(
                "ferrotwin.toml [ios] team = \"{team}\" isn't a team id: it's 10 letters and digits (ABCDE12345), the OU of the team's certificates \
                 (`ferrotwin doctor` lists them) or developer.apple.com › Membership"
            ));
        }
        Ok(signing)
    }

    /// The app target's signing settings in project.yml, for devices: the simulator signs to run
    /// locally whatever they say. None without a team.
    pub(crate) fn settings(&self) -> String {
        let Some(team) = &self.team else { return String::new() };
        let mut settings = format!("        DEVELOPMENT_TEAM: {team}\n");
        match &self.profile {
            None => settings.push_str("        CODE_SIGN_STYLE: Automatic\n"),
            Some(profile) => settings.push_str(&format!(
                "        CODE_SIGN_STYLE[sdk=iphoneos*]: Manual\n        CODE_SIGN_IDENTITY[sdk=iphoneos*]: \"{}\"\n        \
                 PROVISIONING_PROFILE_SPECIFIER[sdk=iphoneos*]: \"{}\"\n",
                self.export.certificate(),
                profile.replace('\\', "\\\\").replace('"', "\\\""),
            )),
        }
        settings
    }

    /// `-exportOptionsPlist`: written to a file, never uploaded (`destination` export), and the
    /// build number ferrotwin.toml's (Xcode would otherwise raise it for App Store Connect).
    fn export_options(&self, team: &str, bundle_id: &str) -> String {
        let mut keys = format!(
            "    <key>method</key>\n    <string>{}</string>\n    <key>teamID</key>\n    <string>{}</string>\n    <key>destination</key>\n    <string>export</string>\n",
            self.export.method(),
            xml(team)
        );
        match &self.profile {
            None => keys.push_str("    <key>signingStyle</key>\n    <string>automatic</string>\n"),
            Some(profile) => keys.push_str(&format!(
                "    <key>signingStyle</key>\n    <string>manual</string>\n    <key>signingCertificate</key>\n    <string>{}</string>\n    \
                 <key>provisioningProfiles</key>\n    <dict>\n        <key>{}</key>\n        <string>{}</string>\n    </dict>\n",
                self.export.certificate(),
                xml(bundle_id),
                xml(profile),
            )),
        }
        if self.export == Export::AppStore {
            keys.push_str("    <key>manageAppVersionAndBuildNumber</key>\n    <false/>\n");
        }
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- Generated by ferrotwin from ferrotwin.toml [ios]. Do not edit. -->\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n{keys}</dict>\n</plist>\n"
        )
    }

    fn describe(&self) -> String {
        let style = match &self.profile {
            Some(profile) => format!("manual, profile \"{profile}\""),
            None if self.provisioning_updates => "automatic".to_string(),
            None => "automatic, from what's on this Mac (provisioning-updates = false)".to_string(),
        };
        format!("team {}, export {}, {style}", self.team.as_deref().unwrap_or("none"), self.export.name())
    }
}

/// `ferrotwin build ios --archive`: the Release build for devices, archived and exported as an
/// .ipa. Returns the .ipa.
pub fn archive(project: &Project) -> Result<PathBuf, String> {
    let signing = Signing::load(&project.config.sections)?;
    let Some(team) = signing.team.clone() else {
        return Err("an archive is signed for a team: add it to ferrotwin.toml,\n  [ios]\n  team = \"ABCDE12345\"\n\
                    (or set FERROTWIN_IOS_TEAM); `ferrotwin doctor` lists this Mac's signing identities and their teams"
            .into());
    };
    if keychain_locked() {
        return Err(LOCKED.into());
    }
    if project.icon().is_none() && signing.export == Export::AppStore {
        eprintln!("ferrotwin: no assets/icon.png: App Store Connect turns down an app without an icon");
    }
    let out = crate::ios::prepare(project, false, &[TARGETS[0]])?;
    let product = product_name(&project.package);
    let dir = out.join("archive");
    let xcarchive = dir.join(format!("{product}.xcarchive"));
    let export = dir.join("export");
    for old in [&xcarchive, &export] {
        let _ = std::fs::remove_dir_all(old);
    }
    let app = &project.config.app;
    eprintln!("ferrotwin: {} {} ({}), signed with {}", app.id, app.version, app.build, signing.describe());
    let hint = |what: &str| {
        let fix = match &signing.profile {
            Some(profile) => format!("the profile \"{profile}\" must be on this Mac, for {} with team {team}, and hold the app's entitlements", app.id),
            None if signing.provisioning_updates => format!(
                "automatic signing needs Xcode signed in to team {team}'s account (Xcode › Settings › Accounts) to register {} and make its profile",
                app.id
            ),
            None => format!("provisioning-updates = false: automatic signing uses only profiles already on this Mac, and none was for {}", app.id),
        };
        format!("{what} failed: if it was signing, {fix}. `ferrotwin doctor` checks this Mac's identities and profiles")
    };
    run(&out, "xcodebuild", &args(&archive_args(&product, &xcarchive, signing.provisioning_updates))).map_err(|_| hint("xcodebuild archive"))?;
    let options = dir.join("ExportOptions.plist");
    write(&options, signing.export_options(&team, &app.id))?;
    run(&out, "xcodebuild", &args(&export_args(&xcarchive, &export, &options, signing.provisioning_updates))).map_err(|_| hint("xcodebuild -exportArchive"))?;
    let ipa = std::fs::read_dir(&export)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "ipa"))
        .ok_or_else(|| format!("xcodebuild -exportArchive wrote no .ipa in {}", export.display()))?;
    eprintln!("ferrotwin: {}", xcarchive.display());
    Ok(ipa)
}

const LOCKED: &str = "the keychain is locked in this session (as over SSH), so codesign can't use the signing key \
                      (errSecInternalComponent): `security unlock-keychain` first, or run this in a Terminal on the Mac";

/// Whether the default keychain is locked to this session: over SSH, the login keychain is until
/// `security unlock-keychain`, however the Mac's own session has it.
fn keychain_locked() -> bool {
    Command::new("security").arg("show-keychain-info").output().is_ok_and(|o| String::from_utf8_lossy(&o.stderr).contains("User interaction is not allowed"))
}

fn args(args: &[String]) -> Vec<&str> {
    args.iter().map(String::as_str).collect()
}

fn archive_args(product: &str, xcarchive: &Path, provisioning_updates: bool) -> Vec<String> {
    let project = format!("{product}.xcodeproj");
    let mut args = ["-project", &project, "-scheme", product, "-configuration", "Release", "-destination", "generic/platform=iOS", "-archivePath"]
        .map(str::to_owned)
        .to_vec();
    args.push(xcarchive.display().to_string());
    args.push("archive".into());
    if provisioning_updates {
        args.push("-allowProvisioningUpdates".into());
    }
    args
}

fn export_args(xcarchive: &Path, export: &Path, options: &Path, provisioning_updates: bool) -> Vec<String> {
    let mut args = vec![
        "-exportArchive".to_string(),
        "-archivePath".into(),
        xcarchive.display().to_string(),
        "-exportPath".into(),
        export.display().to_string(),
        "-exportOptionsPlist".into(),
        options.display().to_string(),
    ];
    if provisioning_updates {
        args.push("-allowProvisioningUpdates".into());
    }
    args
}

/// A simulator `xcrun simctl list devices available -j` lists.
#[derive(Clone, Debug, PartialEq)]
struct Simulator {
    udid: String,
    name: String,
    /// "iOS 26.4".
    runtime: String,
    version: Vec<u32>,
    booted: bool,
}

/// The iOS simulators in `simctl list devices available -j`.
fn simulators(json: &str) -> Vec<Simulator> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else { return Vec::new() };
    let mut out = Vec::new();
    for (runtime, devices) in value["devices"].as_object().into_iter().flatten() {
        // com.apple.CoreSimulator.SimRuntime.iOS-26-4
        let Some(version) = runtime.rsplit('.').next().and_then(|r| r.strip_prefix("iOS-")) else { continue };
        let numbers: Vec<u32> = version.split('-').filter_map(|n| n.parse().ok()).collect();
        for d in devices.as_array().into_iter().flatten().filter(|d| d["isAvailable"] != false) {
            out.push(Simulator {
                udid: d["udid"].as_str().unwrap_or_default().to_string(),
                name: d["name"].as_str().unwrap_or_default().to_string(),
                runtime: format!("iOS {}", version.replace('-', ".")),
                version: numbers.clone(),
                booted: d["state"] == "Booted",
            });
        }
    }
    out
}

/// The simulator to run on: `--device`'s (a udid, or a name: the booted one, else the newest
/// runtime's); else the one booted; else the newest runtime's first iPhone, which gets booted.
fn choose(simulators: &[Simulator], wanted: Option<&str>) -> Result<Simulator, String> {
    let newest_first = |mut list: Vec<&Simulator>| {
        list.sort_by(|a, b| b.booted.cmp(&a.booted).then(b.version.cmp(&a.version)));
        list.first().map(|s| (*s).clone())
    };
    let list = |sims: &[&Simulator]| sims.iter().map(|s| format!("{} ({}, {})", s.name, s.runtime, s.udid)).collect::<Vec<_>>().join("; ");
    if let Some(wanted) = wanted {
        if let Some(sim) = simulators.iter().find(|s| s.udid.eq_ignore_ascii_case(wanted)) {
            return Ok(sim.clone());
        }
        return newest_first(simulators.iter().filter(|s| s.name == wanted).collect()).ok_or_else(|| {
            let names: Vec<_> = simulators.iter().collect();
            format!("no simulator {wanted}: --device takes one of {} (xcrun simctl list devices available)", list(&names))
        });
    }
    let booted: Vec<_> = simulators.iter().filter(|s| s.booted).collect();
    match booted[..] {
        [one] => return Ok(one.clone()),
        [] => {}
        _ => return Err(format!("several simulators are booted, say which with --device: {}", list(&booted))),
    }
    newest_first(simulators.iter().filter(|s| s.name.starts_with("iPhone")).collect())
        .ok_or_else(|| "no iPhone simulator: add an iOS runtime (xcodebuild -downloadPlatform iOS) or a device (Xcode › Window › Devices and Simulators)".into())
}

/// `ferrotwin run ios`: the app built for the simulator, on it, and its output (stdout and stderr:
/// Rust's prints and panics, NSLog) until it exits or Ctrl-C.
pub fn run_app(project: &Project, release: bool, device: Option<&str>) -> Result<(), String> {
    if !cfg!(target_os = "macos") {
        return Err("ferrotwin run ios needs a Mac with Xcode (ferrotwin generate ios works anywhere)".into());
    }
    // Chosen before building: a wrong --device fails now, not in minutes.
    let sim = choose(&simulators(&output("xcrun", &["simctl", "list", "devices", "available", "-j"])?), device)?;
    let out = crate::ios::build_for(project, release, false, &[TARGETS[1]])?;
    let app = built_app(&out, &product_name(&project.package), release)?;
    if !sim.booted {
        eprintln!("ferrotwin: booting {} ({}, {})", sim.name, sim.runtime, sim.udid);
    }
    // Boots it if it isn't, and waits until it has.
    run(&out, "xcrun", &["simctl", "bootstatus", &sim.udid, "-b"])?;
    // Its window, for whoever is at the Mac; nothing needs it (and Xcode may come without it).
    let _ = Command::new("open").args(["-g", "-a", "Simulator"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
    run(&out, "xcrun", &["simctl", "install", &sim.udid, &app.to_string_lossy()])?;
    let id = &project.config.app.id;
    if let Some(products) = storekit_config(&out) {
        sell_from(&sim.udid, id, &products)?;
    }
    eprintln!("ferrotwin: {id} on {} ({}, {}); its output follows, Ctrl-C stops it", sim.name, sim.runtime, sim.udid);
    let status = Command::new("xcrun")
        .args(["simctl", "launch", "--console-pty", "--terminate-running-process", &sim.udid, id])
        .status()
        .map_err(|e| format!("xcrun simctl launch: {e}"))?;
    eprintln!("ferrotwin: {id} ended ({status})");
    Ok(())
}

/// The app's StoreKit configuration, where `generate` copied it (ferrotwin.toml `[store]
/// storekit-config`).
fn storekit_config(out: &Path) -> Option<PathBuf> {
    let files = std::fs::read_dir(out.join(crate::ios::STOREKIT_DIR)).ok()?;
    files.flatten().map(|f| f.path()).find(|p| p.extension().is_some_and(|e| e == "storekit"))
}

/// Has the simulator's App Store sell the products in `config` to the app `id`. Xcode does it for the
/// scheme's run action only, by a copy in the store's own container on the simulator, which this
/// makes. (scripts/ios-flows does the same.) The container is there once an app has asked the store
/// something.
fn sell_from(udid: &str, id: &str, config: &Path) -> Result<(), String> {
    let home = std::env::var("HOME").map_err(|_| "no HOME")?;
    let groups = Path::new(&home).join("Library/Developer/CoreSimulator/Devices").join(udid).join("data/Containers/Shared/AppGroup");
    if store_folder(&groups).is_none() {
        output("xcrun", &["simctl", "launch", udid, id])?;
        for _ in 0..40 {
            std::thread::sleep(std::time::Duration::from_millis(250));
            if store_folder(&groups).is_some() {
                break;
            }
        }
    }
    let Some(store) = store_folder(&groups) else {
        eprintln!("ferrotwin: warning: [store] storekit-config isn't used: {id} asked the App Store nothing as it started, so the simulator has no place for it yet. Open the app's shop, then run again");
        return Ok(());
    };
    let to = store.join(id);
    std::fs::create_dir_all(&to).map_err(|e| format!("{}: {e}", to.display()))?;
    let to = to.join("Configuration.storekit");
    std::fs::copy(config, &to).map_err(|e| format!("{}: {e}", to.display()))?;
    eprintln!("ferrotwin: the simulator's App Store sells what {} says", config.file_name().unwrap_or_default().to_string_lossy());
    Ok(())
}

/// The folder of the simulator's App Store for test configurations, in one of its app `groups`.
fn store_folder(groups: &Path) -> Option<PathBuf> {
    std::fs::read_dir(groups).ok()?.flatten().map(|group| group.path().join("Documents/Persistence/Octane")).find(|p| p.is_dir())
}

/// The .app a simulator build of `ferrotwin build ios` made, where Xcode's settings say.
pub(crate) fn built_app(out: &Path, product: &str, release: bool) -> Result<PathBuf, String> {
    let configuration = if release { "Release" } else { "Debug" };
    let project = format!("{product}.xcodeproj");
    let settings = Command::new("xcodebuild")
        .current_dir(out)
        .args(["-project", &project, "-scheme", product, "-sdk", "iphonesimulator", "-configuration", configuration, "-showBuildSettings"])
        .output()
        .map_err(|e| format!("xcodebuild -showBuildSettings: {e}"))?;
    let settings = String::from_utf8_lossy(&settings.stdout);
    let setting = |key: &str| settings.lines().find_map(|l| l.trim().strip_prefix(&format!("{key} = ")).map(str::to_owned));
    Ok(PathBuf::from(setting("TARGET_BUILD_DIR").ok_or("xcodebuild -showBuildSettings: no TARGET_BUILD_DIR")?)
        .join(setting("FULL_PRODUCT_NAME").ok_or("xcodebuild -showBuildSettings: no FULL_PRODUCT_NAME")?))
}

fn output(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program).args(args).output().map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(format!("{program} {} failed: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim()))
    }
}

/// A code-signing identity in the keychain, and its team (its certificate's OU).
#[derive(Debug, PartialEq)]
struct Identity {
    sha1: String,
    name: String,
    team: Option<String>,
}

/// `security find-identity -v -p codesigning`: (SHA-1, name) of the valid ones (it lists a
/// revoked one too, marked CSSMERR_…).
fn valid_identities(listing: &str) -> Vec<(String, String)> {
    listing
        .lines()
        .filter(|l| !l.contains("CSSMERR"))
        .filter_map(|l| {
            let (_, rest) = l.trim().split_once(") ")?;
            let (sha1, name) = rest.split_once(' ')?;
            Some((sha1.to_string(), name.trim().trim_matches('"').to_string()))
        })
        .filter(|(sha1, _)| sha1.len() == 40)
        .collect()
}

/// The OU of `openssl x509 -noout -subject`, LibreSSL's (`subject= /UID=…/OU=ABCDE12345/O=…`) or
/// OpenSSL 3's (`subject=UID=…, OU=ABCDE12345, O=…`): a certificate's team.
fn subject_team(subject: &str) -> Option<String> {
    let start = subject.find("OU=")? + 3;
    let team: String = subject[start..].chars().take_while(|c| *c != '/' && *c != ',').collect();
    Some(team.trim().to_string()).filter(|t| !t.is_empty())
}

fn identities() -> Vec<Identity> {
    let Ok(listing) = output("security", &["find-identity", "-v", "-p", "codesigning"]) else { return Vec::new() };
    // Every certificate, each a "SHA-1 hash: …" line and its PEM.
    let pems = output("security", &["find-certificate", "-a", "-Z", "-p"]).unwrap_or_default();
    valid_identities(&listing)
        .into_iter()
        .map(|(sha1, name)| {
            let pem = pems.split("SHA-1 hash: ").find(|block| block.starts_with(&sha1)).and_then(|block| {
                let start = block.find("-----BEGIN CERTIFICATE-----")?;
                let end = block.find("-----END CERTIFICATE-----")? + "-----END CERTIFICATE-----".len();
                Some(block[start..end].to_string())
            });
            let team = pem.and_then(|pem| {
                use std::io::Write;
                let mut child = Command::new("openssl")
                    .args(["x509", "-noout", "-subject"])
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .ok()?;
                child.stdin.take()?.write_all(pem.as_bytes()).ok()?;
                subject_team(&String::from_utf8_lossy(&child.wait_with_output().ok()?.stdout))
            });
            Identity { sha1, name, team }
        })
        .collect()
}

/// A provisioning profile, from `security cms -D` of a .mobileprovision.
#[derive(Debug, PartialEq)]
struct Profile {
    name: String,
    uuid: String,
    team: String,
    /// `TEAM.com.example.app`, or a wildcard (`TEAM.*`).
    app_id: String,
    /// ISO 8601, UTC.
    expires: String,
    kind: Export,
    /// The Entitlements dict, as it is.
    entitlements: String,
}

impl Profile {
    fn parse(plist: &str) -> Option<Profile> {
        let start = plist.find("<key>Entitlements</key>")?;
        let entitlements = &plist[start..];
        let entitlements = entitlements[..entitlements.find("</dict>")?].to_string();
        let kind = if plist_value(&entitlements, "get-task-allow").as_deref() == Some("true") {
            Export::Development
        } else if plist_value(plist, "ProvisionsAllDevices").as_deref() == Some("true") {
            Export::Enterprise
        } else if plist.contains("<key>ProvisionedDevices</key>") {
            Export::AdHoc
        } else {
            Export::AppStore
        };
        Some(Profile {
            name: plist_value(plist, "Name")?,
            uuid: plist_value(plist, "UUID")?,
            team: plist_value(plist, "TeamIdentifier")?,
            app_id: plist_value(&entitlements, "application-identifier")?,
            expires: plist_value(plist, "ExpirationDate")?,
            kind,
            entitlements,
        })
    }

    /// Whether it signs `bundle_id`: its app id, or a wildcard that covers it.
    fn signs(&self, bundle_id: &str) -> bool {
        let Some(id) = self.app_id.strip_prefix(&format!("{}.", self.team)) else { return false };
        match id.strip_suffix('*') {
            Some(prefix) => bundle_id.starts_with(prefix),
            None => id == bundle_id,
        }
    }

    /// What's wrong with it for this app: the team, the app id, the kind, its age, and the
    /// entitlements the app's capabilities ask for (with their values) that it doesn't grant.
    fn problems(&self, team: &str, bundle_id: &str, export: Export, now: &str, entitlements: &crate::plist::Dict) -> Vec<String> {
        let mut problems = Vec::new();
        if self.team != team {
            problems.push(format!("it's team {}'s, not {team}'s", self.team));
        }
        if !self.signs(bundle_id) {
            problems.push(format!("it's for {}, not {bundle_id}", self.app_id));
        }
        if self.kind != export {
            problems.push(format!("it's a profile for {}, and export is {}", self.kind.name(), export.name()));
        }
        if !now.is_empty() && self.expires.as_str() < now {
            problems.push(format!("it expired {}", self.expires));
        }
        let granted = self.entitlements.split_once("<dict>").map_or("", |(_, keys)| keys);
        let missing = crate::entitlements::lacking(granted, entitlements);
        if !missing.is_empty() {
            problems.push(format!("it lacks {} (turn the capability on for the app id at developer.apple.com, then download the profile again)", missing.join(", ")));
        }
        problems
    }
}

/// The value after `<key>key</key>` in a plist's XML: a string or date, `true`/`false`, or an
/// array's first string.
fn plist_value(plist: &str, key: &str) -> Option<String> {
    let after = plist[plist.find(&format!("<key>{key}</key>"))? + key.len() + 11..].trim_start();
    for (literal, value) in [("<true/>", "true"), ("<false/>", "false")] {
        if after.starts_with(literal) {
            return Some(value.into());
        }
    }
    let after = after.strip_prefix("<array>").map(str::trim_start).unwrap_or(after);
    let tag = ["string", "date"].into_iter().find(|t| after.starts_with(&format!("<{t}>")))?;
    let value = &after[tag.len() + 2..];
    Some(value[..value.find(&format!("</{tag}>"))?].to_string())
}

fn profiles() -> Vec<Profile> {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut found = Vec::new();
    for dir in ["Library/Developer/Xcode/UserData/Provisioning Profiles", "Library/MobileDevice/Provisioning Profiles"] {
        for path in std::fs::read_dir(Path::new(&home).join(dir)).into_iter().flatten().flatten().map(|e| e.path()) {
            if let Ok(plist) = output("security", &["cms", "-D", "-i", &path.to_string_lossy()]) {
                found.extend(Profile::parse(&plist));
            }
        }
    }
    found
}

/// `ferrotwin doctor`'s iOS signing checks, on a Mac: an identity of the team for the export, and
/// the profile. Prints a line each; returns how many would fail an archive.
pub(crate) fn doctor(project: &Project) -> usize {
    let signing = match Signing::load(&project.config.sections) {
        Ok(signing) => signing,
        Err(e) => {
            println!("  FAIL    {e}");
            return 1;
        }
    };
    let Some(team) = &signing.team else {
        println!("  note    no [ios] team in ferrotwin.toml: simulator builds need none; ferrotwin build ios --archive does (docs/using-ferrotwin.md, \"iOS\")");
        if cfg!(target_os = "macos") {
            for identity in identities() {
                println!("          {} ({}) is team {}", identity.name, &identity.sha1[..8], identity.team.as_deref().unwrap_or("?"));
            }
        }
        return 0;
    };
    println!("  ok      [ios] {}", signing.describe());
    if !cfg!(target_os = "macos") {
        println!("  skip    signing identities and profiles: not macOS");
        return 0;
    }
    let mut problems = 0;
    if keychain_locked() {
        println!("  FAIL    {LOCKED}");
        problems += 1;
    }
    let certificate = signing.export.certificate();
    let identities = identities();
    let ours: Vec<_> = identities.iter().filter(|i| i.team.as_deref() == Some(team.as_str()) && i.name.starts_with(certificate)).collect();
    match ours.first() {
        Some(identity) => println!("  ok      signing identity {} ({})", identity.name, &identity.sha1[..8]),
        None if signing.profile.is_none() && signing.provisioning_updates => {
            println!("  note    no {certificate} identity for team {team} in the keychain: automatic signing makes one, with Xcode signed in to the team's account")
        }
        None => {
            let others: Vec<_> = identities.iter().map(|i| format!("{} (team {})", i.name, i.team.as_deref().unwrap_or("?"))).collect();
            println!(
                "  FAIL    no {certificate} identity for team {team} in the keychain{}: Xcode › Settings › Accounts › Manage Certificates makes one",
                if others.is_empty() { String::new() } else { format!(" (there are {})", others.join(", ")) }
            );
            problems += 1;
        }
    }
    let bundle_id = &project.config.app.id;
    // An archive's (the profile named signs it), and a Debug build's (automatic signing's
    // development profile).
    let entitlements = crate::entitlements::Entitlements::of(project, &signing).unwrap_or_else(|e| {
        println!("  FAIL    {e}");
        problems += 1;
        crate::entitlements::Entitlements::default()
    });
    let now = Command::new("date").args(["-u", "+%Y-%m-%dT%H:%M:%SZ"]).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    let profiles = profiles();
    match &signing.profile {
        Some(wanted) => match profiles.iter().find(|p| p.name == *wanted || p.uuid.eq_ignore_ascii_case(wanted)) {
            None => {
                println!("  FAIL    no provisioning profile \"{wanted}\" on this Mac: download it (Xcode › Settings › Accounts › Download Manual Profiles, or developer.apple.com)");
                problems += 1;
            }
            Some(profile) => match profile.problems(team, bundle_id, signing.export, &now, &entitlements.release)[..] {
                [] => println!("  ok      profile \"{}\" ({}), {} for {}, until {}", profile.name, profile.uuid, profile.kind.name(), profile.app_id, profile.expires),
                ref problems_found => {
                    println!("  FAIL    profile \"{}\": {}", profile.name, problems_found.join("; "));
                    problems += 1;
                }
            },
        },
        None => {
            let usable = profiles.iter().find(|p| p.problems(team, bundle_id, Export::Development, &now, &entitlements.debug).is_empty());
            match (usable, signing.provisioning_updates) {
                (Some(profile), _) => println!("  ok      automatic signing has \"{}\" for {bundle_id}", profile.name),
                (None, true) => println!("  note    no profile for {bundle_id} on this Mac yet: the first archive registers the app id and makes one"),
                (None, false) => {
                    println!(
                        "  FAIL    no development profile for {bundle_id} on this Mac{}, and provisioning-updates = false keeps automatic signing from making one",
                        if entitlements.debug.is_empty() { String::new() } else { format!(" holding {}", entitlements.debug.iter().map(|(e, _)| e.as_str()).collect::<Vec<_>>().join(", ")) }
                    );
                    problems += 1;
                }
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sections(toml: &str) -> BTreeMap<String, toml::Table> {
        toml.parse::<toml::Table>().unwrap().into_iter().map(|(k, v)| (k, v.as_table().unwrap().clone())).collect()
    }

    /// `[ios]`: automatic signing for development, reaching the account, by default; each key
    /// checked; FERROTWIN_IOS_TEAM over the file's team.
    #[test]
    fn the_simulators_store_folder_and_the_apps_products() {
        let root = std::env::temp_dir().join(format!("ferrotwin-ios-octane-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let groups = root.join("AppGroup");
        assert_eq!(super::store_folder(&groups), None);
        std::fs::create_dir_all(groups.join("A/Documents")).unwrap();
        assert_eq!(super::store_folder(&groups), None);
        let store = groups.join("B/Documents/Persistence/Octane");
        std::fs::create_dir_all(&store).unwrap();
        assert_eq!(super::store_folder(&groups), Some(store));

        assert_eq!(super::storekit_config(&root), None);
        std::fs::create_dir_all(root.join("StoreKit")).unwrap();
        std::fs::write(root.join("StoreKit/Products.storekit"), "{}").unwrap();
        assert_eq!(super::storekit_config(&root), Some(root.join("StoreKit/Products.storekit")));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn ios_takes_a_team_an_export_and_a_profile() {
        assert_eq!(Signing::from(&sections("[notifications]\nx = \"y\"\n"), None), Ok(Signing { provisioning_updates: true, ..Signing::default() }));
        let signing = Signing::from(&sections("[ios]\nteam = \"Q1W2E3R4T5\"\nexport = \"app-store\"\nprofile = \"Notes Store\"\nprovisioning-updates = false\n"), None).unwrap();
        assert_eq!(
            signing,
            Signing { team: Some("Q1W2E3R4T5".into()), export: Export::AppStore, profile: Some("Notes Store".into()), provisioning_updates: false }
        );
        assert_eq!(Signing::from(&sections("[ios]\nteam = \"Q1W2E3R4T5\"\n"), Some("ABCDE12345".into())).unwrap().team.as_deref(), Some("ABCDE12345"));
        assert_eq!(Signing::from(&sections(""), Some("ABCDE12345".into())).unwrap().team.as_deref(), Some("ABCDE12345"));
        for name in ["development", "ad-hoc", "app-store", "enterprise"] {
            assert_eq!(Signing::from(&sections(&format!("[ios]\nexport = \"{name}\"\n")), None).unwrap().export.name(), name);
        }
        let error = |toml: &str| Signing::from(&sections(toml), None).unwrap_err();
        assert!(error("[ios]\nexport = \"store\"\n").contains("one of development, ad-hoc, app-store, enterprise"));
        assert!(error("[ios]\nteam = \"Example Developer\"\n").contains("isn't a team id"));
        assert!(error("[ios]\nteam = \"5ya2hvnwz5\"\n").contains("isn't a team id"));
        assert!(error("[ios]\nteam = 5\n").contains("team is a string"));
        assert!(error("[ios]\nprovisioning-updates = \"no\"\n").contains("true or false"));
        assert!(error("[ios]\nsigning = \"manual\"\n").contains("no `signing`"));
    }

    /// The team goes in project.yml; automatic signing, or the profile and its certificate for
    /// devices (the simulator signs locally); nothing without a team.
    #[test]
    fn signing_settings_for_project_yml() {
        assert_eq!(Signing::default().settings(), "");
        let automatic = Signing { team: Some("Q1W2E3R4T5".into()), ..Signing::default() };
        assert_eq!(automatic.settings(), "        DEVELOPMENT_TEAM: Q1W2E3R4T5\n        CODE_SIGN_STYLE: Automatic\n");
        let manual = Signing { profile: Some("Notes \"Store\"".into()), export: Export::AppStore, ..automatic };
        assert_eq!(
            manual.settings(),
            "        DEVELOPMENT_TEAM: Q1W2E3R4T5\n        CODE_SIGN_STYLE[sdk=iphoneos*]: Manual\n        CODE_SIGN_IDENTITY[sdk=iphoneos*]: \"Apple Distribution\"\n        \
             PROVISIONING_PROFILE_SPECIFIER[sdk=iphoneos*]: \"Notes \\\"Store\\\"\"\n"
        );
    }

    /// ExportOptions.plist: Xcode's current method names, exported to a file and never uploaded,
    /// the profile for the bundle id when manual, and ferrotwin.toml's build number for the store.
    #[test]
    fn export_options_never_upload() {
        let automatic = Signing { team: Some("Q1W2E3R4T5".into()), ..Signing::default() };
        let plist = automatic.export_options("Q1W2E3R4T5", "dev.ferrotwin.notes");
        assert!(plist.contains("<key>method</key>\n    <string>debugging</string>\n    <key>teamID</key>\n    <string>Q1W2E3R4T5</string>\n    <key>destination</key>\n    <string>export</string>\n    <key>signingStyle</key>\n    <string>automatic</string>\n</dict>"), "{plist}");
        assert!(plist.starts_with("<?xml") && !plist.contains("upload") && !plist.contains("provisioningProfiles"), "{plist}");
        let store = Signing { export: Export::AppStore, profile: Some("Notes & Store".into()), ..automatic };
        let plist = store.export_options("Q1W2E3R4T5", "dev.ferrotwin.notes");
        assert!(plist.contains("<string>app-store-connect</string>"), "{plist}");
        assert!(plist.contains("<key>signingStyle</key>\n    <string>manual</string>\n    <key>signingCertificate</key>\n    <string>Apple Distribution</string>\n    <key>provisioningProfiles</key>\n    <dict>\n        <key>dev.ferrotwin.notes</key>\n        <string>Notes &amp; Store</string>\n    </dict>\n"), "{plist}");
        assert!(plist.contains("<key>manageAppVersionAndBuildNumber</key>\n    <false/>\n"), "{plist}");
        for (export, method) in [(Export::AdHoc, "release-testing"), (Export::Enterprise, "enterprise")] {
            assert!(Signing { export, ..Signing::default() }.export_options("T", "a.b").contains(&format!("<string>{method}</string>")));
        }
    }

    /// The archive for any device, then its export; the account only with provisioning updates.
    #[test]
    fn archive_and_export_arguments() {
        let xcarchive = Path::new("archive/Notes.xcarchive");
        assert_eq!(
            archive_args("Notes", xcarchive, true).join(" "),
            "-project Notes.xcodeproj -scheme Notes -configuration Release -destination generic/platform=iOS -archivePath archive/Notes.xcarchive archive -allowProvisioningUpdates"
        );
        assert!(!archive_args("Notes", xcarchive, false).contains(&"-allowProvisioningUpdates".to_string()));
        assert_eq!(
            export_args(xcarchive, Path::new("archive/export"), Path::new("archive/ExportOptions.plist"), false).join(" "),
            "-exportArchive -archivePath archive/Notes.xcarchive -exportPath archive/export -exportOptionsPlist archive/ExportOptions.plist"
        );
    }

    const SIMULATORS: &str = r#"{"devices": {
        "com.apple.CoreSimulator.SimRuntime.iOS-18-5": [
            {"udid": "OLD-17", "name": "iPhone 17 Pro", "state": "Shutdown", "isAvailable": true}
        ],
        "com.apple.CoreSimulator.SimRuntime.iOS-26-4": [
            {"udid": "A00C1D28", "name": "iPhone 17 Pro", "state": "Shutdown", "isAvailable": true},
            {"udid": "IPAD", "name": "iPad Air", "state": "Shutdown", "isAvailable": true},
            {"udid": "MAX", "name": "iPhone 17 Pro Max", "state": "Shutdown", "isAvailable": true}
        ],
        "com.apple.CoreSimulator.SimRuntime.watchOS-26-0": [
            {"udid": "WATCH", "name": "Apple Watch", "state": "Booted", "isAvailable": true}
        ]
    }}"#;

    /// `--device` by udid or name (the newest runtime's of that name); without it the booted one,
    /// else the newest runtime's first iPhone; several booted is a question.
    #[test]
    fn the_simulator_to_run_on() {
        let mut sims = simulators(SIMULATORS);
        assert_eq!(sims.len(), 4, "watchOS isn't iOS: {sims:?}");
        let chosen = |sims: &[Simulator], wanted: Option<&str>| choose(sims, wanted).map(|s| s.udid);
        assert_eq!(chosen(&sims, Some("a00c1d28")), Ok("A00C1D28".into()));
        assert_eq!(chosen(&sims, Some("iPhone 17 Pro")), Ok("A00C1D28".into()));
        assert_eq!(chosen(&sims, Some("OLD-17")), Ok("OLD-17".into()));
        assert_eq!(choose(&sims, Some("iPhone 17 Pro")).unwrap().runtime, "iOS 26.4");
        let error = choose(&sims, Some("iPhone 99")).unwrap_err();
        assert!(error.starts_with("no simulator iPhone 99: --device takes one of iPhone 17 Pro (iOS 18.5, OLD-17); iPhone 17 Pro (iOS 26.4, A00C1D28)"), "{error}");
        assert_eq!(chosen(&sims, None), Ok("A00C1D28".into()));

        sims.iter_mut().find(|s| s.udid == "IPAD").unwrap().booted = true;
        assert_eq!(chosen(&sims, None), Ok("IPAD".into()));
        sims.iter_mut().find(|s| s.udid == "OLD-17").unwrap().booted = true;
        // A name prefers the booted one.
        assert_eq!(chosen(&sims, Some("iPhone 17 Pro")), Ok("OLD-17".into()));
        assert!(choose(&sims, None).unwrap_err().starts_with("several simulators are booted, say which with --device: "));
        assert!(choose(&[], None).unwrap_err().starts_with("no iPhone simulator"));
    }

    /// The keychain's valid identities, and their team from the certificate's subject (LibreSSL's
    /// and OpenSSL 3's).
    #[test]
    fn identities_and_their_team() {
        let listing = "  1) 1111111111111111111111111111111111111111 \"Apple Distribution: Example Developer (Q1W2E3R4T5)\" (CSSMERR_TP_CERT_REVOKED)\n  \
                       2) 2222222222222222222222222222222222222222 \"Apple Distribution: Example Developer (Q1W2E3R4T5)\"\n  \
                       3) 3333333333333333333333333333333333333333 \"Apple Development: Example Developer (Z9X8C7V6B5)\"\n     3 valid identities found\n";
        assert_eq!(
            valid_identities(listing),
            [
                ("2222222222222222222222222222222222222222".to_string(), "Apple Distribution: Example Developer (Q1W2E3R4T5)".to_string()),
                ("3333333333333333333333333333333333333333".to_string(), "Apple Development: Example Developer (Z9X8C7V6B5)".to_string()),
            ]
        );
        assert_eq!(subject_team("subject= /UID=K4L5M6N7P8/CN=Apple Development: Example Developer (Z9X8C7V6B5)/OU=Q1W2E3R4T5/O=Example Developer/C=US\n").as_deref(), Some("Q1W2E3R4T5"));
        assert_eq!(subject_team("subject=UID=K4L5M6N7P8, CN=Apple Development: Example Developer (Z9X8C7V6B5), OU=Q1W2E3R4T5, O=Example Developer, C=US").as_deref(), Some("Q1W2E3R4T5"));
        assert_eq!(subject_team("subject=CN=x"), None);
    }

    fn profile(name: &str, app_id: &str, extra: &str, entitlements: &str) -> String {
        format!(
            "<?xml version=\"1.0\"?>\n<plist version=\"1.0\">\n<dict>\n\t<key>AppIDName</key>\n\t<string>XC</string>\n\t<key>ExpirationDate</key>\n\t<date>2027-04-26T19:51:17Z</date>\n\
             \t<key>Entitlements</key>\n\t<dict>\n\t\t<key>application-identifier</key>\n\t\t<string>Q1W2E3R4T5.{app_id}</string>\n\t\t<key>keychain-access-groups</key>\n\t\t<array>\n\
             \t\t\t\t<string>Q1W2E3R4T5.*</string>\n\t\t</array>\n{entitlements}\t</dict>\n\t<key>Name</key>\n\t<string>{name}</string>\n{extra}\
             \t<key>TeamIdentifier</key>\n\t<array>\n\t\t<string>Q1W2E3R4T5</string>\n\t</array>\n\t<key>UUID</key>\n\t<string>cd76a510-d7e5-4f41-baae-d3bcd99c7f03</string>\n</dict>\n</plist>\n"
        )
    }

    /// A profile's kind from what it provisions, and what's wrong with it for an app.
    #[test]
    fn a_profile_and_its_problems() {
        let development = Profile::parse(&profile(
            "iOS Team Provisioning Profile: com.example.app",
            "com.example.app",
            "\t<key>ProvisionedDevices</key>\n\t<array>\n\t\t<string>00008110</string>\n\t</array>\n",
            "\t\t<key>get-task-allow</key>\n\t\t<true/>\n",
        ))
        .unwrap();
        assert_eq!(
            (development.name.as_str(), development.team.as_str(), development.app_id.as_str(), development.expires.as_str(), development.kind),
            ("iOS Team Provisioning Profile: com.example.app", "Q1W2E3R4T5", "Q1W2E3R4T5.com.example.app", "2027-04-26T19:51:17Z", Export::Development)
        );
        assert_eq!(development.uuid, "cd76a510-d7e5-4f41-baae-d3bcd99c7f03");
        assert_eq!(Profile::parse(&profile("D", "a.b", "\t<key>ProvisionedDevices</key>\n\t<array/>\n", "\t\t<key>get-task-allow</key>\n\t\t<false/>\n")).unwrap().kind, Export::AdHoc);
        assert_eq!(Profile::parse(&profile("D", "a.b", "\t<key>ProvisionsAllDevices</key>\n\t<true/>\n", "")).unwrap().kind, Export::Enterprise);
        let store = Profile::parse(&profile("Example Distribution", "com.example.app", "", "\t\t<key>get-task-allow</key>\n\t\t<false/>\n")).unwrap();
        assert_eq!(store.kind, Export::AppStore);

        let now = "2026-11-08T00:00:00Z";
        assert!(store.problems("Q1W2E3R4T5", "com.example.app", Export::AppStore, now, &Vec::new()).is_empty());
        let time_sensitive = vec![("com.apple.developer.usernotifications.time-sensitive".to_string(), crate::plist::Value::Bool(true))];
        assert_eq!(
            store.problems("ABCDE12345", "dev.ferrotwin.notes", Export::Development, "2028-01-01T00:00:00Z", &time_sensitive),
            [
                "it's team Q1W2E3R4T5's, not ABCDE12345's",
                "it's for Q1W2E3R4T5.com.example.app, not dev.ferrotwin.notes",
                "it's a profile for app-store, and export is development",
                "it expired 2027-04-26T19:51:17Z",
                "it lacks com.apple.developer.usernotifications.time-sensitive (turn the capability on for the app id at developer.apple.com, then download the profile again)",
            ]
        );
        let wildcard = Profile::parse(&profile("Wild", "dev.ferrotwin.*", "", "")).unwrap();
        assert!(wildcard.signs("dev.ferrotwin.notes") && !wildcard.signs("com.example.notes"));
    }
}
