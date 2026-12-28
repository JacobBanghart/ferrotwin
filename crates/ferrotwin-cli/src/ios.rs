//! The iOS app: an XcodeGen project generated under target/ferrotwin/<app>/ios, never edited by
//! hand.
//!
//! - Sources/Bindings: UniFFI's Swift for every crate in the library; include/ has their C
//!   headers and one module map.
//! - Sources/<capability>: each capability's adapter, from the crate's ios/ directory.
//! - Sources/Screens and Sources/App.swift: the generated screens and app.
//! - PerfTests (with `--perf`): XCTest's launch and scrolling performance tests, a UI-test target
//!   in the app's scheme.
//!
//! Generating works anywhere; building needs macOS, Xcode and XcodeGen.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use camino::Utf8PathBuf;

use crate::project::Project;
use crate::util::{mirror, mirror_except, run, write, xml};

pub(crate) const DEPLOYMENT_TARGET: &str = "17.0";
pub(crate) const TARGETS: [&str; 2] = ["aarch64-apple-ios", "aarch64-apple-ios-sim"];

pub fn generate(project: &Project, perf: bool) -> Result<PathBuf, String> {
    project.check_natives(&crate::project::IOS_NATIVES, ferrotwin_dsl::swift::native_stubs)?;
    let pins = crate::pins::load(&project.config.sections)?;
    let bench = Bench::load(&project.config.sections)?;
    let signing_config = crate::ios_ship::Signing::load(&project.config.sections)?;
    let signing = signing_config.settings();
    let shape = Shape::load(project)?;
    let out = project.out_dir("ios");
    let app = &project.config.app;
    let product = product_name(&project.package);

    run(&project.dir, "cargo", &["build", "-p", &project.package_spec, "--lib"])?;
    bindings(project, &out)?;

    for capability in &project.capabilities {
        // Its Info.plist fragments are merged into the app's (below), not compiled.
        let fragments: Vec<String> = info_fragments(&capability.dir.join("ios")).into_iter().map(|(name, _)| name).collect();
        let skip: Vec<&str> = fragments.iter().map(String::as_str).collect();
        mirror_except(&capability.dir.join("ios"), &out.join("Sources").join(&capability.package), &skip)?;
    }
    // The app's own native views.
    mirror(&project.dir.join("ios"), &out.join("Sources/Native"))?;
    let screens = out.join("Sources/Screens");
    let mut files = Vec::new();
    for screen in &project.screens {
        let file = screens.join(format!("{}Screen.swift", screen.name));
        write(&file, ferrotwin_dsl::swift::emit(screen))?;
        files.push(file);
    }
    let mut existing = Vec::new();
    if screens.is_dir() {
        crate::util::files(&screens, &mut existing).map_err(|e| format!("{}: {e}", screens.display()))?;
    }
    for stale in existing.iter().filter(|f| !files.contains(f)) {
        let _ = std::fs::remove_file(stale);
    }

    let tokens = screens.join("Tokens.swift");
    write(&tokens, ferrotwin_dsl::theme::emit_swift(&project.theme))?;
    files.push(tokens);

    write(&out.join("Sources/App.swift"), app_swift(project))?;

    // The icon: one 1024 px image; Xcode makes the sizes.
    let icon_set = out.join("Sources/Assets.xcassets/AppIcon.appiconset");
    let has_icon = match project.icon() {
        Some(path) => {
            let png = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            write(&icon_set.join("icon.png"), png)?;
            write(&icon_set.join("Contents.json"), "{\n  \"images\" : [\n    {\n      \"filename\" : \"icon.png\",\n      \"idiom\" : \"universal\",\n      \
                \"platform\" : \"ios\",\n      \"size\" : \"1024x1024\"\n    }\n  ],\n  \"info\" : {\n    \"author\" : \"ferrotwin\",\n    \"version\" : 1\n  }\n}\n")?;
            write(&out.join("Sources/Assets.xcassets/Contents.json"), "{\n  \"info\" : {\n    \"author\" : \"ferrotwin\",\n    \"version\" : 1\n  }\n}\n")?;
            true
        }
        None => {
            let _ = std::fs::remove_dir_all(&icon_set);
            false
        }
    };
    // The screens' Image assets, as image sets named after them.
    let catalog = out.join("Sources/Assets.xcassets");
    let assets: Vec<_> = project.screens.iter().flat_map(|s| s.assets()).map(|a| (a.file, a.resource)).collect();
    let sets = image_assets(&assets, &project.dir.join("assets"), &catalog, &out.join("Sources/Images"))?;
    let launch_color = launch_color(project, &catalog)?;
    if has_icon || sets > 0 || launch_color {
        write(&catalog.join("Contents.json"), "{\n  \"info\" : {\n    \"author\" : \"ferrotwin\",\n    \"version\" : 1\n  }\n}\n")?;
    }
    // XcodeGen sets AppIcon either way, which a catalog of images alone fails on.
    let icon_setting = if has_icon { "        ASSETCATALOG_COMPILER_APPICON_NAME: AppIcon\n" } else { "        ASSETCATALOG_COMPILER_APPICON_NAME: \"\"\n" };

    // The capabilities' entitlements: Debug's, and the Release configuration's (an archive) in a
    // second file when they differ (`aps-environment`).
    let entitlements = crate::entitlements::Entitlements::of(project, &signing_config)?;
    let entitlements_file = |name: String, dict: &crate::plist::Dict| {
        write(&out.join(name), format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- {} -->\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n<dict>\n{}</dict>\n</plist>\n",
            HEADER.trim_start_matches("// ").trim(),
            crate::plist::write(dict)
        ))
    };
    if !entitlements.is_empty() {
        entitlements_file(format!("{product}.entitlements"), &entitlements.debug)?;
    }
    let release_entitlements = entitlements.release != entitlements.debug;
    if release_entitlements {
        entitlements_file(format!("{product}.release.entitlements"), &entitlements.release)?;
    } else {
        let _ = std::fs::remove_file(out.join(format!("{product}.release.entitlements")));
    }

    let ldflags = ldflags(project);
    let target_dir = project.target_dir.display();
    // What the capabilities ask the app's Info.plist for (usage descriptions), from ferrotwin.toml.
    let mut info_settings = String::new();
    for capability in &project.capabilities {
        for (key, setting) in capability.ios_info() {
            let value = project.setting(capability, setting, "iOS shows it when asking for the permission")?;
            info_settings.push_str(&format!("        INFOPLIST_KEY_{key}: \"{}\"\n", value.replace('\\', "\\\\").replace('"', "\\\"")));
        }
    }
    // What isn't a build setting goes in a partial Info.plist that Xcode merges into the one it
    // generates: the URL schemes the app opens (ferrotwin.toml `links`), certificate pins
    // (`[[http.pins]]`: ATS's NSPinnedDomains, which URLSession enforces and ferrotwin-http's
    // adapter reads back for the Rust client), and the languages it has (the catalog's shipped
    // ones).
    let mut info_keys = String::new();
    // The launch screen: the theme's `background`, which is the first frame's (App.swift), as
    // Android's splash; or the system's, which a generated one is.
    let (launch_keys, launch_setting) = launch_screen(launch_color);
    info_keys.push_str(&launch_keys);
    if !project.config.app.links.is_empty() {
        let schemes: String = project.config.app.links.iter().map(|s| format!("                <string>{}</string>\n", xml(s))).collect();
        info_keys.push_str(&format!(
            "    <key>CFBundleURLTypes</key>\n    <array>\n        <dict>\n            <key>CFBundleURLName</key>\n            <string>{}</string>\n            <key>CFBundleURLSchemes</key>\n            <array>\n{schemes}            </array>\n        </dict>\n    </array>\n",
            xml(&app.id),
        ));
    }
    if let Some(keys) = crate::pins::ios_keys(&pins) {
        info_keys.push_str(&keys);
    }
    let release_locales = project.locales(true);
    if !release_locales.is_empty() {
        let locales: String = release_locales.iter().map(|l| format!("        <string>{}</string>\n", xml(l))).collect();
        info_keys.push_str(&format!("    <key>CFBundleLocalizations</key>\n    <array>\n{locales}    </array>\n"));
    }
    info_keys.push_str(&shape.info_keys(&info_keys, &info_settings)?);
    if let Some(merged) = with_fragments(project, &info_keys, &info_settings)? {
        info_keys = merged;
    }
    // What the app reaches that Apple asks a reason for (PrivacyInfo.xcprivacy), in the bundle.
    write(&out.join("Sources/PrivacyInfo.xcprivacy"), privacy_manifest(project, &shape))?;
    let mut info_plist_setting = String::new();
    let _ = std::fs::remove_file(out.join("Links-Info.plist"));
    if info_keys.is_empty() {
        let _ = std::fs::remove_file(out.join("App-Info.plist"));
    } else {
        write(&out.join("App-Info.plist"), format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- {} -->\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n<dict>\n{info_keys}</dict>\n</plist>\n",
            HEADER.trim_start_matches("// ").trim(),
        ))?;
        info_plist_setting.push_str("        INFOPLIST_FILE: App-Info.plist\n");
    }
    let (development_language, release_lines) = localizations(project, &out)?;
    let release_settings = release_configs(release_lines, release_entitlements.then(|| format!("{product}.release.entitlements")));
    let entitlements_setting = if entitlements.is_empty() {
        String::new()
    } else {
        format!("        CODE_SIGN_ENTITLEMENTS: {product}.entitlements\n")
    };
    // Swift packages the capabilities use, each linked to the app.
    let (packages, differences) = swift_packages(&project.capabilities);
    for difference in differences {
        eprintln!("warning: {difference}");
    }
    let (packages_section, dependencies) = if packages.is_empty() {
        (String::new(), String::new())
    } else {
        (
            format!("packages:\n{}", packages.iter().map(|p| package_yml(p)).collect::<Result<String, String>>()?),
            format!("    dependencies:\n{}", packages.iter().map(|p| format!("      - package: {}\n", p.name)).collect::<String>()),
        )
    };
    let (mut scheme, perf_target) = perf_tests(&out, &product, &app.id, &bench, perf)?;
    if let Some(storekit) = storekit(&project.dir, project.config.sections.get("store"), &out)? {
        scheme = with_storekit(scheme, &storekit);
    }
    let conditions_setting = swift_conditions_setting(project);
    write(&out.join("project.yml"), format!(
        "{HEADER}name: {product}\noptions:\n  bundleIdPrefix: {id}\n{development_language}  deploymentTarget:\n    iOS: \"{DEPLOYMENT_TARGET}\"\nsettings:\n  base:\n    SWIFT_VERSION: \"5.0\"\n{packages_section}\
         targets:\n  {product}:\n    type: application\n    platform: iOS\n    sources:\n      - path: Sources\n{dependencies}{scheme}    settings:\n      base:\n        \
         PRODUCT_BUNDLE_IDENTIFIER: {id}\n        MARKETING_VERSION: \"{version}\"\n        CURRENT_PROJECT_VERSION: \"{build}\"\n        GENERATE_INFOPLIST_FILE: YES\n        \
         INFOPLIST_KEY_CFBundleDisplayName: \"{name}\"\n{shape_settings}{launch_setting}{icon_setting}{entitlements_setting}{signing}{info_settings}{info_plist_setting}{conditions_setting}        \
         SWIFT_INCLUDE_PATHS: ['$(inherited)', '$(SRCROOT)/include']\n        OTHER_LDFLAGS: [{ldflags}]\n        \
         LIBRARY_SEARCH_PATHS[sdk=iphoneos*]: ['$(inherited)', '{target_dir}/{device}/release']\n        \
         LIBRARY_SEARCH_PATHS[sdk=iphonesimulator*]: ['$(inherited)', '{target_dir}/{simulator}/release']\n        \
         EXCLUDED_ARCHS[sdk=iphonesimulator*]: x86_64\n{release_settings}{perf_target}",
        id = app.id,
        version = app.version,
        build = app.build,
        name = project.words(&app.name, None)?.replace('"', "\\\""),
        ldflags = ldflags,
        shape_settings = shape.settings(project.config.app.orientation)?,
        device = TARGETS[0],
        simulator = TARGETS[1],
    ))?;
    eprintln!("ferrotwin: iOS project in {}", out.display());
    Ok(out)
}

/// ferrotwin.toml's `[ios]` keys about the app itself (the rest of `[ios]` is signing:
/// crate::ios_ship::Signing).
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Shape {
    /// `devices = "iphone-and-ipad"`; iPhone only by default, as ferrotwin makes phone apps
    /// (XcodeGen's own default would be both).
    ipad: bool,
    /// `full-screen = true`: UIRequiresFullScreen, no iPad multitasking.
    full_screen: bool,
    /// `info = { Key = value }`: Info.plist keys as written, each as plist XML.
    info: Vec<(String, String)>,
    /// `[ios.privacy]`.
    tracking: bool,
    tracking_domains: Vec<String>,
    /// `collected`: NSPrivacyCollectedDataTypes as written (Apple's keys), as plist XML.
    collected: Option<String>,
    /// Required-reason API category → the reasons, the app's own (`api`).
    api: std::collections::BTreeMap<String, std::collections::BTreeSet<String>>,
}

impl Shape {
    pub(crate) fn load(project: &Project) -> Result<Shape, String> {
        let mut shape = Shape::default();
        let Some(ios) = project.config.sections.get("ios") else { return Ok(shape) };
        if let Some(devices) = ios.get("devices") {
            shape.ipad = match devices.as_str() {
                Some("iphone") => false,
                Some("iphone-and-ipad") => true,
                _ => return Err(format!("ferrotwin.toml [ios] devices = {devices}: it's \"iphone\" (the default) or \"iphone-and-ipad\"")),
            };
        }
        if let Some(full) = ios.get("full-screen") {
            shape.full_screen = full.as_bool().ok_or("ferrotwin.toml [ios] full-screen is true or false")?;
        }
        if let Some(info) = ios.get("info") {
            let table = info.as_table().ok_or("ferrotwin.toml [ios] info is a table of Info.plist keys: info = { ITSAppUsesNonExemptEncryption = false }")?;
            for (key, value) in table {
                shape.info.push((key.clone(), plist_value(value).map_err(|e| format!("ferrotwin.toml [ios] info.{key}: {e}"))?));
            }
        }
        if let Some(privacy) = ios.get("privacy") {
            let privacy = privacy.as_table().ok_or("ferrotwin.toml [ios.privacy] is a table")?;
            for (key, value) in privacy {
                match key.as_str() {
                    "tracking" => shape.tracking = value.as_bool().ok_or("ferrotwin.toml [ios.privacy] tracking is true or false")?,
                    "tracking-domains" => {
                        shape.tracking_domains = strings(value).ok_or("ferrotwin.toml [ios.privacy] tracking-domains is a list of hosts")?;
                    }
                    "collected" => {
                        let entries = value.as_array().filter(|a| a.iter().all(toml::Value::is_table));
                        let entries = entries.ok_or("ferrotwin.toml [ios.privacy] collected is a list of tables with Apple's keys (NSPrivacyCollectedDataType, …)")?;
                        shape.collected = Some(plist_value(&toml::Value::Array(entries.clone()))?);
                    }
                    "api" => {
                        let api = value.as_table().ok_or("ferrotwin.toml [ios.privacy] api is a table: api = { NSPrivacyAccessedAPICategoryUserDefaults = [\"CA92.1\"] }")?;
                        for (category, reasons) in api {
                            if !category.starts_with("NSPrivacyAccessedAPICategory") {
                                return Err(format!("ferrotwin.toml [ios.privacy] api.{category}: a category is NSPrivacyAccessedAPICategory… (Apple's \"Describing use of required reason API\")"));
                            }
                            let reasons = strings(reasons).ok_or_else(|| format!("ferrotwin.toml [ios.privacy] api.{category} is a list of reason codes ([\"CA92.1\"])"))?;
                            shape.api.entry(category.clone()).or_default().extend(reasons);
                        }
                    }
                    _ => return Err(format!("ferrotwin.toml [ios.privacy] has no `{key}` (it has tracking, tracking-domains, collected, api)")),
                }
            }
        }
        Ok(shape)
    }

    /// The build settings: the device family, always written; the orientations and full screen
    /// when asked for.
    fn settings(&self, orientation: crate::project::Orientation) -> Result<String, String> {
        let mut settings = format!("        TARGETED_DEVICE_FAMILY: \"{}\"\n", if self.ipad { "1,2" } else { "1" });
        if orientation == crate::project::Orientation::Portrait {
            // An iPad app that multitasks must take every orientation; App Store review refuses
            // one that doesn't.
            if self.ipad && !self.full_screen {
                return Err("ferrotwin.toml: orientation = \"portrait\" with [ios] devices = \"iphone-and-ipad\" needs [ios] full-screen = true: \
                     an iPad app that shares the screen takes every orientation".into());
            }
            settings.push_str("        INFOPLIST_KEY_UISupportedInterfaceOrientations: UIInterfaceOrientationPortrait\n");
        }
        if self.full_screen {
            settings.push_str("        INFOPLIST_KEY_UIRequiresFullScreen: YES\n");
        }
        Ok(settings)
    }

    /// The `info` keys for the partial Info.plist. A key ferrotwin writes itself (in `generated`,
    /// the partial plist so far, or `settings`, the build settings) is an error naming where it
    /// comes from instead.
    fn info_keys(&self, generated: &str, settings: &str) -> Result<String, String> {
        let mut keys = String::new();
        for (key, value) in &self.info {
            let written = generated.contains(&format!("<key>{key}</key>")) || settings.contains(&format!("INFOPLIST_KEY_{key}:"));
            if written || OWN_KEYS.contains(&key.as_str()) {
                return Err(format!(
                    "ferrotwin.toml [ios] info.{key}: ferrotwin writes {key} itself, from [app] (version, build, id, name, orientation), [ios] \
                     (full-screen), `links`, [[http.pins]], the catalog or a capability's setting: set it there"
                ));
            }
            keys.push_str(&format!("    <key>{}</key>\n    {value}\n", xml(key)));
        }
        Ok(keys)
    }
}

/// Info.plist keys ferrotwin writes as build settings from [app] and [ios] (version, build, id,
/// name, full-screen, orientation): not for `[ios] info` or a capability's fragment.
const OWN_KEYS: [&str; 6] = ["CFBundleShortVersionString", "CFBundleVersion", "CFBundleIdentifier", "CFBundleDisplayName", "UIRequiresFullScreen", "UISupportedInterfaceOrientations"];

/// A capability's Info.plist fragments, in its `ios/`: `Info.plist`, and `Info.<feature>.plist`
/// for a Cargo feature, used only when the app turns that feature on.
fn info_fragments(ios: &Path) -> Vec<(String, Option<String>)> {
    let Ok(entries) = std::fs::read_dir(ios) else { return Vec::new() };
    let mut found: Vec<(String, Option<String>)> = entries
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter_map(|name| {
            let middle = name.strip_prefix("Info")?.strip_suffix(".plist")?;
            match middle.strip_prefix('.') {
                None if middle.is_empty() => Some((name.clone(), None)),
                Some(feature) if !feature.is_empty() && !feature.contains('.') => Some((name.clone(), Some(feature.to_string()))),
                _ => None,
            }
        })
        .collect();
    found.sort();
    found
}

/// Keys Xcode writes from build settings ferrotwin sets, beyond [`OWN_KEYS`]: not for a fragment.
const BUILD_SETTING_KEYS: [&str; 2] = ["UIDeviceFamily", "CFBundleName"];

/// A capability's ferrotwin.toml section, for its fragments' `$(ferrotwin:…)`.
struct FragmentSettings<'a> {
    project: &'a Project,
    capability: &'a crate::project::Capability,
}

impl crate::plist::Settings for FragmentSettings<'_> {
    fn one(&mut self, key: &str) -> Result<String, String> {
        match self.project.setting_words(self.capability, key, "its ios/Info.plist uses it")? {
            crate::project::Words::Text(text) => Ok(text),
            crate::project::Words::Key { .. } => Err(format!(
                "ferrotwin.toml [{}] {key}: an Info.plist fragment takes text, not {{ t = \"…\" }}, which it can't translate \
                 (a usage description goes in the capability's `ios-info`, which does)",
                self.capability.meta.name
            )),
        }
    }

    fn each(&mut self, key: &str) -> Result<Vec<String>, String> {
        let section = &self.capability.meta.name;
        let value = self.project.config.sections.get(section).and_then(|s| s.get(key));
        let items = match value {
            Some(toml::Value::String(words)) => Some(words.split_whitespace().map(str::to_owned).collect()),
            Some(toml::Value::Array(items)) => items.iter().map(|i| i.as_str().map(str::to_owned)).collect(),
            _ => None,
        };
        items.ok_or_else(|| {
            format!(
                "{} needs `{key} = [\"…\", …]` (or words: `\"a b\"`) under [{section}] in ferrotwin.toml: its ios/Info.plist has an entry for each",
                self.capability.package
            )
        })
    }
}

/// OTHER_LDFLAGS: the app's library, then the frameworks (the runtime's Metal and QuartzCore, then
/// each capability's `ios-frameworks`) and the system libraries (`ios-libraries`, `c++` for C++
/// inside) the capabilities link, each once.
fn ldflags(project: &Project) -> String {
    let mut frameworks = vec!["Metal".to_string(), "QuartzCore".to_string()];
    let mut libraries: Vec<String> = Vec::new();
    for capability in &project.capabilities {
        for framework in &capability.meta.ios_frameworks {
            if !frameworks.contains(framework) {
                frameworks.push(framework.clone());
            }
        }
        for library in &capability.meta.ios_libraries {
            if !libraries.contains(library) {
                libraries.push(library.clone());
            }
        }
    }
    std::iter::once(format!("'-l{}'", project.lib))
        .chain(frameworks.iter().flat_map(|f| ["'-framework'".to_string(), format!("'{f}'")]))
        .chain(libraries.iter().map(|l| format!("'-l{l}'")))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The target's `SWIFT_ACTIVE_COMPILATION_CONDITIONS` line, for `#if FERROTWIN_<NAME>_<FEATURE>`
/// in a capability's Swift: one per `ios-features` feature the app turns on, once each. Empty
/// when there's none, so such an app's project.yml is what it was. On the target's `base`, so
/// Release (the archive) has it too; `$(inherited)` keeps the project's `DEBUG` in Debug.
fn swift_conditions_setting(project: &Project) -> String {
    let conditions: std::collections::BTreeSet<String> = project.capabilities.iter().flat_map(|c| c.swift_conditions()).collect();
    if conditions.is_empty() {
        return String::new();
    }
    let quoted: Vec<String> = conditions.iter().map(|c| format!("'{c}'")).collect();
    format!("        SWIFT_ACTIVE_COMPILATION_CONDITIONS: ['$(inherited)', {}]\n", quoted.join(", "))
}

/// The partial Info.plist's keys so far (`generated`) with each capability's fragments merged in,
/// capabilities in the order the app has them (by package name); None when none has one, so an
/// app without them writes what it did. A key that's a build setting (`settings`, or
/// [`OWN_KEYS`]) can't also come from a fragment.
fn with_fragments(project: &Project, generated: &str, settings: &str) -> Result<Option<String>, String> {
    let mut fragments = Vec::new();
    for capability in &project.capabilities {
        for (name, feature) in info_fragments(&capability.dir.join("ios")) {
            if feature.is_some_and(|f| !capability.features.contains(&f)) {
                continue;
            }
            let path = capability.dir.join("ios").join(&name);
            let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let mut dict = crate::plist::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
            crate::plist::substitute(&mut dict, &mut FragmentSettings { project, capability }).map_err(|e| format!("{}: {e}", path.display()))?;
            fragments.push((format!("{} (ios/{name})", capability.package), dict));
        }
    }
    if fragments.is_empty() {
        return Ok(None);
    }
    merge_fragments(generated, settings, fragments).map(Some)
}

/// [`with_fragments`]' merge, given each fragment by where it's from (settings substituted).
fn merge_fragments(generated: &str, settings: &str, fragments: Vec<(String, crate::plist::Dict)>) -> Result<String, String> {
    let document = format!("<plist><dict>{generated}</dict></plist>");
    let mut merged = crate::plist::parse(&document).map_err(|e| format!("the generated Info.plist: {e}"))?;
    let mut sources = crate::plist::Sources::default();
    sources.record(&merged, "the app's ferrotwin.toml (or its theme or catalog)");
    for (source, dict) in fragments {
        if let Some((key, _)) = dict.iter().find(|(key, _)| {
            settings.contains(&format!("INFOPLIST_KEY_{key}:")) || OWN_KEYS.contains(&key.as_str()) || BUILD_SETTING_KEYS.contains(&key.as_str())
        }) {
            return Err(format!(
                "{source} gives {key}, which ferrotwin writes as a build setting (from [app], [ios] or a capability's `ios-info`): give it there"
            ));
        }
        crate::plist::merge(&mut merged, dict, &source, &mut sources)?;
    }
    Ok(crate::plist::write(&merged))
}

/// A TOML value as plist XML: a string, a boolean, an integer, a real, or arrays and tables of
/// them.
fn plist_value(value: &toml::Value) -> Result<String, String> {
    Ok(match value {
        toml::Value::String(s) => format!("<string>{}</string>", xml(s)),
        toml::Value::Boolean(b) => if *b { "<true/>" } else { "<false/>" }.into(),
        toml::Value::Integer(i) => format!("<integer>{i}</integer>"),
        toml::Value::Float(f) => format!("<real>{f}</real>"),
        toml::Value::Array(items) => format!("<array>{}</array>", items.iter().map(plist_value).collect::<Result<String, _>>()?),
        toml::Value::Table(table) => format!(
            "<dict>{}</dict>",
            table.iter().map(|(k, v)| Ok(format!("<key>{}</key>{}", xml(k), plist_value(v)?))).collect::<Result<String, String>>()?
        ),
        toml::Value::Datetime(_) => return Err("a date isn't an Info.plist value here; write it as a string".into()),
    })
}

fn strings(value: &toml::Value) -> Option<Vec<String>> {
    value.as_array()?.iter().map(|v| v.as_str().map(str::to_owned)).collect()
}

/// PrivacyInfo.xcprivacy: whether the app tracks and what data it collects (`[ios.privacy]`,
/// nothing unless it says), and the required-reason APIs
/// it reaches with their reasons: the runtime's own, then the app's (`api`), which covers its
/// Rust and its dependencies. The runtime reads UserDefaults for the per-app language (CA92.1:
/// the app's own values); with `Image(url:)`, its disk cache reads its files' dates (C617.1:
/// files in the app's container). The SDKs a capability links (PostHog's) bring their own.
fn privacy_manifest(project: &Project, shape: &Shape) -> String {
    let mut api = shape.api.clone();
    api.entry("NSPrivacyAccessedAPICategoryUserDefaults".into()).or_default().insert("CA92.1".into());
    if project.screens.iter().any(|s| s.uses_url_images()) {
        api.entry("NSPrivacyAccessedAPICategoryFileTimestamp".into()).or_default().insert("C617.1".into());
    }
    let types: String = api
        .iter()
        .map(|(category, reasons)| {
            let reasons: String = reasons.iter().map(|r| format!("                <string>{}</string>\n", xml(r))).collect();
            format!(
                "        <dict>\n            <key>NSPrivacyAccessedAPIType</key>\n            <string>{}</string>\n            \
                 <key>NSPrivacyAccessedAPITypeReasons</key>\n            <array>\n{reasons}            </array>\n        </dict>\n",
                xml(category)
            )
        })
        .collect();
    let domains: String = shape.tracking_domains.iter().map(|d| format!("        <string>{}</string>\n", xml(d))).collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- {} -->\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n    <key>NSPrivacyTracking</key>\n    {}\n    <key>NSPrivacyTrackingDomains</key>\n    <array>\n{domains}    </array>\n    \
         <key>NSPrivacyCollectedDataTypes</key>\n    {}\n    <key>NSPrivacyAccessedAPITypes</key>\n    <array>\n{types}    </array>\n</dict>\n</plist>\n",
        HEADER.trim_start_matches("# ").trim(),
        if shape.tracking { "<true/>" } else { "<false/>" },
        shape.collected.as_deref().unwrap_or("<array/>"),
    )
}

/// The Swift packages of the app's capabilities, each once. Two that want one package differently
/// can't both have it: the first one's is taken, and what to say about it is the second list.
fn swift_packages(capabilities: &[crate::project::Capability]) -> (Vec<&crate::project::SwiftPackage>, Vec<String>) {
    let version = |p: &crate::project::SwiftPackage| p.version().map_or_else(|e| e, |v| v.to_string());
    let mut differences = Vec::new();
    let mut packages: Vec<(&str, &crate::project::SwiftPackage)> = Vec::new();
    for (capability, package) in capabilities.iter().flat_map(|c| c.ios_packages().map(move |p| (c.package.as_str(), p))) {
        match packages.iter().find(|(_, p)| p.name == package.name) {
            None => packages.push((capability, package)),
            Some((_, same)) if *same == package => {}
            Some((first, other)) => {
                differences.push(format!(
                    "{first} and {capability} both bring the Swift package {}, and not the same one: {} {}, and {} {}. The app gets {first}'s",
                    package.name,
                    other.url,
                    version(other),
                    package.url,
                    version(package)
                ))
            }
        }
    }
    (packages.into_iter().map(|(_, p)| p).collect(), differences)
}

/// A Swift package in project.yml: `exactVersion` pins it, `from` lets SwiftPM take a later one
/// before the next major.
fn package_yml(package: &crate::project::SwiftPackage) -> Result<String, String> {
    // A YAML double-quoted string: its backslashes and quotes escaped.
    let quoted = |v: &str| format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""));
    let version = match package.version()? {
        crate::project::SwiftVersion::Exact(v) => format!("exactVersion: {}", quoted(v)),
        crate::project::SwiftVersion::From(v) => format!("from: {}", quoted(v)),
    };
    Ok(format!("  {}:\n    url: {}\n    {version}\n", package.name, package.url))
}

/// The app's entry point: the runtime, then each capability, then the app's `start`, before any
/// screen.
fn app_swift(project: &Project) -> String {
    let app = &project.config.app;
    let installs: String = project
        .capabilities
        .iter()
        .filter_map(|c| c.meta.ios_install.as_ref())
        .map(|install| format!("        {install}()\n"))
        .collect::<String>();
    // The app's start then the stack, before any screen; with `start-in-background`, the start on
    // a queue of its own (TwinStart), and the stack as the first screen comes, once it's done.
    let background_start = app.start.is_some() && app.start_in_background;
    // Each tab screen's tabs are known first, and with `restore-navigation` what the app left.
    let tabs: Vec<String> = project
        .screens
        .iter()
        .filter_map(|screen| {
            let tabs = screen.tabs.as_ref()?;
            let roots: Vec<String> = tabs.iter().map(|t| format!("\"{}\"", t.screen)).collect();
            Some(format!("\"{}\": [{}]", screen.name, roots.join(", ")))
        })
        .collect();
    let mut start_args = vec![format!("root: \"{}\"", app.root)];
    if !tabs.is_empty() {
        start_args.push(format!("tabs: [{}]", tabs.join(", ")));
    }
    // What the app left in the background (TwinNavigation.takeSaved), with `restore-navigation`.
    let restore = app.restore_navigation;
    if restore {
        start_args.push("saved: TwinNavigation.takeSaved()".into());
    }
    // The screens' `#[saved]` fields back first, over what the app's start made.
    let navigation = format!("TwinSaved.restore(); TwinNavigation.shared.start({})", start_args.join(", "));
    let installs = installs
        + &app.start.as_ref().map_or(String::new(), |f| {
            let call = format!("{}()", ferrotwin_dsl::text::camel(f));
            if background_start { format!("        TwinStart.begin {{ {call} }}\n") } else { format!("        {call}\n") }
        })
        + &if background_start { String::new() } else { format!("        {navigation}\n") };
    // A link, and the first screen, after the start.
    let (open, appeared) = if background_start {
        (
            "url in TwinStart.afterStart { platformOpened(url: url.absoluteString) }".to_string(),
            format!("\n                    TwinStart.await()\n                    {navigation}\n                    started = true\n                "),
        )
    } else {
        ("platformOpened(url: $0.absoluteString)".to_string(), " started = true ".to_string())
    };
    // Every screen is a route; TwinNavRoot binds a NavigationStack to the Rust stack, and
    // TwinRoute shows a screen by its entry (a tab screen's tabs show theirs with it too).
    let routes: String = project
        .screens
        .iter()
        .map(|screen| format!("        case \"{0}\":\n            {0}Screen()\n", screen.name))
        .collect();
    // The screens' `#[saved]` fields, and with `restore-navigation` the navigation, wait in a
    // file while the app is in the background, for a launch after iOS ends it there.
    let phase = "    /// The screens' `#[saved]` fields (and with ferrotwin.toml `restore-navigation`, the navigation)\n    \
                 /// wait in a file while the app is in the background, for a launch after iOS ends it there.\n    @Environment(\\.scenePhase) private var scenePhase\n";
    let save = if restore {
        "\n            .onChange(of: scenePhase) { _, phase in TwinSaved.scene(phase); navigation.scene(phase) }"
    } else {
        "\n            .onChange(of: scenePhase) { _, phase in TwinSaved.scene(phase) }"
    };
    // The first frame's color: the theme's `background` (as Android's window), or the system's,
    // which is the generated launch screen's.
    let themed = project.theme.colors.contains_key("background");
    let background = if themed { "Tokens.background" } else { "Color(uiColor: .systemBackground)" };
    // Every screen on the theme's `background`, safe areas included, as Android's Surface under
    // its NavHost: on the stack's root and each pushed screen, a tab screen and each tab's. The
    // full frame centers what's smaller, as the hosting controller did. Without one, the
    // controllers' own systemBackground, which is the same color.
    let behind = if themed {
        "\n            // The theme's `background` behind the screen, safe areas included (Android's Surface).\n            \
         .frame(maxWidth: .infinity, maxHeight: .infinity)\n            .background(Tokens.background.ignoresSafeArea())"
    } else {
        ""
    };
    let (adaptor, delegate) = app_delegate(project);
    format!(
        "{SWIFT_HEADER}\nimport SwiftUI\n\n@main\nstruct TwinApp: App {{\n{adaptor}    init() {{\n        TwinPlatform.start(backup: {backup})\n        TwinDialogs.install()\n{installs}    }}\n\n    \
         var body: some Scene {{\n        WindowGroup {{\n            TwinNavRoot()\n                .tint(Tokens.Platform.tint)\n                .onOpenURL {{ {open} }}\n        }}\n    }}\n}}\n\n\
         /// The screen on top of the Rust navigation stack; a swipe back pops it. A tab screen on top\n\
         /// is shown alone: its tabs are NavigationStacks of their own.\nstruct TwinNavRoot: View {{\n    @State private var navigation = TwinNavigation.shared\n    \
         /// Off for the app's first frame, which is the background alone: iOS starts its launch\n    \
         /// transition (a fade from the launch screen) at an app's first frame, so the stack and the\n    \
         /// first screen are built while it runs rather than before it starts.\n    \
         @State private var started = false\n{phase}    \
         @Environment(\\.colorScheme) private var colorScheme\n\n    \
         var body: some View {{\n        if started {{\n            root{save}\n            \
         .onChange(of: colorScheme) {{ TwinPlatform.changed() }}\n            \
         // The run loop's next turn is after the first screen's first frame.\n            \
         .onAppear {{ DispatchQueue.main.async {{ TwinPlatform.firstScreenDrawn() }} }}\n        \
         }} else {{\n            {background}\n                .ignoresSafeArea()\n                \
         .onAppear {{ DispatchQueue.main.async {{{appeared}}} }}\n        }}\n    }}\n\n    \
         @ViewBuilder\n    private var root: some View {{\n        \
         if let top = navigation.state.stack.last, navigation.tabs(top) != nil {{\n            TwinRoute(key: top)\n        }} else {{\n            \
         NavigationStack(path: navigation.path) {{\n                TwinRoute(key: navigation.state.stack.first ?? \"{root}\")\n                    \
         .navigationDestination(for: String.self) {{ TwinRoute(key: $0).toolbar(.hidden, for: .navigationBar) }}\n                    \
         .toolbar(.hidden, for: .navigationBar)\n            }}\n        }}\n    }}\n}}\n\n\
         /// The screen of a navigation entry (`Contact#7`), told which entry it is.\nstruct TwinRoute: View {{\n    let key: String\n\n    \
         var body: some View {{\n        screen\n            .environment(\\.twinEntry, key){behind}\n    }}\n\n    \
         @ViewBuilder\n    private var screen: some View {{\n        \
         switch TwinNavigation.screen(key) {{\n{routes}        default:\n            Text(\"No screen named \\(key)\")\n        }}\n    }}\n}}\n{delegate}",
        root = app.root,
        backup = app.backup,
    )
}

/// With capabilities that hook the app delegate (`ios-delegate`): the line that gives TwinApp a
/// delegate, and the delegate, which forwards to theirs what only UIKit's delegate is told. Without
/// one, nothing: the app has no delegate of its own, as before.
fn app_delegate(project: &Project) -> (String, String) {
    let delegates: Vec<&str> = project.capabilities.iter().filter_map(|c| c.meta.ios_delegate.as_deref()).collect();
    if delegates.is_empty() {
        return (String::new(), String::new());
    }
    let adaptor = "    @UIApplicationDelegateAdaptor(TwinAppDelegate.self) private var appDelegate\n\n".to_string();
    let delegate = format!(
        "\n/// What UIKit tells only the application delegate, for a capability to hear: the\n\
         /// `ios-delegate` in its `[package.metadata.ferrotwin]` names its `TwinApplicationDelegate`.\n\
         @MainActor\nprotocol TwinApplicationDelegate: AnyObject {{\n    \
         /// The device token of a registration for remote notifications.\n    \
         func didRegisterForRemoteNotifications(deviceToken: Data)\n    \
         func didFailToRegisterForRemoteNotifications(error: Error)\n    \
         /// A remote notification for the app: true if it's this capability's, which then calls\n    \
         /// `completion` once, when its work is done (iOS gives about 30 seconds); false leaves it\n    \
         /// to the next.\n    \
         func didReceiveRemoteNotification(_ userInfo: [AnyHashable: Any], completion: @escaping (UIBackgroundFetchResult) -> Void) -> Bool\n}}\n\n\
         /// Each call does nothing unless the capability implements it. The price: a misspelt method\n\
         /// is a new one, never called, and the compiler doesn't say.\n\
         extension TwinApplicationDelegate {{\n    \
         func didRegisterForRemoteNotifications(deviceToken: Data) {{}}\n    \
         func didFailToRegisterForRemoteNotifications(error: Error) {{}}\n    \
         func didReceiveRemoteNotification(_ userInfo: [AnyHashable: Any], completion: @escaping (UIBackgroundFetchResult) -> Void) -> Bool {{ false }}\n}}\n\n\
         /// The app's delegate: each call to the capabilities' delegates, in their packages' name order.\n\
         final class TwinAppDelegate: NSObject, UIApplicationDelegate {{\n    \
         private lazy var delegates: [TwinApplicationDelegate] = [{list}]\n\n    \
         func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data) {{\n        \
         for delegate in delegates {{ delegate.didRegisterForRemoteNotifications(deviceToken: deviceToken) }}\n    }}\n\n    \
         func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) {{\n        \
         for delegate in delegates {{ delegate.didFailToRegisterForRemoteNotifications(error: error) }}\n    }}\n\n    \
         /// The first delegate that takes the notification calls `completionHandler`; with none, it's\n    \
         /// answered at once, as iOS requires.\n    \
         func application(\n        _ application: UIApplication,\n        didReceiveRemoteNotification userInfo: [AnyHashable: Any],\n        \
         fetchCompletionHandler completionHandler: @escaping (UIBackgroundFetchResult) -> Void\n    ) {{\n        \
         for delegate in delegates where delegate.didReceiveRemoteNotification(userInfo, completion: completionHandler) {{ return }}\n        \
         completionHandler(.noData)\n    }}\n}}\n",
        list = delegates.join(", ")
    );
    (adaptor, delegate)
}

/// The app's languages for iOS: a `<locale>.lproj/InfoPlist.strings` per locale of the catalog,
/// with the app's name and the permission prompts in it (Settings › the app › Language offers
/// the languages with an .lproj, and the per-app language is read back through them). A
/// Release build leaves out the ones not shipped. Returns XcodeGen's `developmentLanguage` and
/// the Release configuration's settings (its lines under `configs: Release:`).
fn localizations(project: &Project, out: &Path) -> Result<(String, String), String> {
    let sources = out.join("Sources");
    for entry in std::fs::read_dir(&sources).into_iter().flatten().flatten() {
        if entry.path().extension().is_some_and(|e| e == "lproj") {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    let Some(catalog) = &project.catalog else { return Ok((String::new(), String::new())) };
    let strings = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
    for locale in project.locales(false) {
        let name = project.words(&project.config.app.name, Some(&locale))?;
        let mut lines = vec![format!("\"CFBundleDisplayName\" = \"{}\";", strings(&name)), format!("\"CFBundleName\" = \"{}\";", strings(&name))];
        for capability in &project.capabilities {
            for (key, setting) in capability.ios_info() {
                let words = project.setting_words(capability, setting, "iOS shows it when asking for the permission")?;
                lines.push(format!("\"{key}\" = \"{}\";", strings(&project.words(&words, Some(&locale))?)));
            }
        }
        write(&sources.join(format!("{locale}.lproj/InfoPlist.strings")), format!("/* {} */\n{}\n", HEADER.trim_start_matches("# ").trim(), lines.join("\n")))?;
    }
    let shipped = project.locales(true);
    let unshipped: Vec<String> = project.locales(false).into_iter().filter(|l| !shipped.contains(l)).map(|l| format!("'*/{l}.lproj/*'")).collect();
    let release = if unshipped.is_empty() {
        String::new()
    } else {
        format!("          EXCLUDED_SOURCE_FILE_NAMES: [{}]\n", unshipped.join(", "))
    };
    Ok((format!("  developmentLanguage: {}\n", catalog.source), release))
}

/// The app target's `configs: Release:` block: the localizations' lines, and the Release
/// entitlements file when it has one of its own; nothing when neither.
fn release_configs(mut lines: String, entitlements: Option<String>) -> String {
    if let Some(file) = entitlements {
        lines.push_str(&format!("          CODE_SIGN_ENTITLEMENTS: {file}\n"));
    }
    if lines.is_empty() { String::new() } else { format!("      configs:\n        Release:\n{lines}") }
}

/// The static libraries for device and simulator, the project, and a simulator build: Debug, or
/// with `release` the Release configuration; with `perf`, the app and its performance tests
/// (build-for-testing), which `xcodebuild test-without-building` then runs on a simulator.
pub fn build(project: &Project, release: bool, perf: bool) -> Result<PathBuf, String> {
    build_for(project, release, perf, &TARGETS)
}

/// [`build`], with the static libraries of `targets` only (`ferrotwin run ios`: the simulator's).
pub(crate) fn build_for(project: &Project, release: bool, perf: bool, targets: &[&str]) -> Result<PathBuf, String> {
    let out = prepare(project, perf, targets)?;
    let product = product_name(&project.package);
    let args = xcodebuild_args(&product, release, perf);
    run(&out, "xcodebuild", &args.iter().map(String::as_str).collect::<Vec<_>>())?;
    if perf {
        let configuration = if release { "Release" } else { "Debug" };
        eprintln!(
            "ferrotwin: performance tests built; run them on a simulator with\n  \
             xcodebuild test-without-building -project {} -scheme {product} -configuration {configuration} \
             -destination 'platform=iOS Simulator,id=<udid>' -resultBundlePath perf.xcresult\n\
             (TEST_RUNNER_FERROTWIN_PERF_ITERATIONS=<n> for other than 10 iterations a test)",
            out.join(format!("{product}.xcodeproj")).display()
        );
    }
    Ok(out)
}

/// The project and the static libraries of `targets`, then XcodeGen's .xcodeproj: what every
/// xcodebuild of the app starts from.
pub(crate) fn prepare(project: &Project, perf: bool, targets: &[&str]) -> Result<PathBuf, String> {
    if !cfg!(target_os = "macos") {
        return Err("building for iOS needs macOS (ferrotwin generate ios works anywhere)".into());
    }
    let out = generate(project, perf)?;
    // The C in the app's crates (ring's, say) built for the app's oldest iOS, as Xcode builds the
    // Swift: without it, cc builds for the SDK's iOS, and the linker warns of each object.
    let deployment_target = format!("IPHONEOS_DEPLOYMENT_TARGET={DEPLOYMENT_TARGET}");
    for target in targets {
        run(&project.dir, "env", &[&deployment_target, "cargo", "rustc", "-p", &project.package_spec, "--lib", "--release", "--target", target, "--crate-type", "staticlib"])?;
    }
    run(&out, "xcodegen", &["generate"])?;
    Ok(out)
}

fn xcodebuild_args(product: &str, release: bool, perf: bool) -> Vec<String> {
    let configuration = if release { "Release" } else { "Debug" };
    let project = format!("{product}.xcodeproj");
    let mut args = ["-project", &project, "-scheme", product, "-sdk", "iphonesimulator", "-configuration", configuration].map(str::to_owned).to_vec();
    if perf {
        args.extend(["-destination", "generic/platform=iOS Simulator", "build-for-testing"].map(str::to_owned));
    } else {
        args.push("build".to_owned());
    }
    args
}

/// The folder beside project.yml that holds the app's StoreKit configuration.
pub(crate) const STOREKIT_DIR: &str = "StoreKit";

/// ferrotwin.toml `[store] storekit-config` (`store`, its section): Xcode's StoreKit Testing file
/// (a `.storekit`, relative to the app crate `dir`), copied beside project.yml for the run action to
/// use; its path there, or None without the key. A copy from an earlier generate goes either way.
fn storekit(dir: &Path, store: Option<&toml::Table>, out: &Path) -> Result<Option<String>, String> {
    let _ = std::fs::remove_dir_all(out.join(STOREKIT_DIR));
    let Some(store) = store else { return Ok(None) };
    // [store] is shared with the store capability, so only a near miss of this key is refused.
    if let Some(key) = store.keys().find(|k| *k != "storekit-config" && k.to_lowercase().replace('_', "-").starts_with("storekit")) {
        return Err(format!("ferrotwin.toml [store] {key}: did you mean storekit-config?"));
    }
    let Some(value) = store.get("storekit-config") else { return Ok(None) };
    let relative = value.as_str().ok_or("ferrotwin.toml [store] storekit-config: a path in the app crate, \"Products.storekit\"")?;
    let file = dir.join(relative);
    let name = file
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| n.ends_with(".storekit") && !n.contains(['"', '\\']))
        .ok_or_else(|| format!("ferrotwin.toml [store] storekit-config = \"{relative}\": a .storekit file (Xcode › File › New › StoreKit Configuration File), its name without quotes or backslashes"))?;
    if !file.is_file() {
        return Err(format!("ferrotwin.toml [store] storekit-config = \"{relative}\": no such file in {}", dir.display()));
    }
    let content = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let copied = format!("{STOREKIT_DIR}/{name}");
    write(&out.join(&copied), content)?;
    Ok(Some(copied))
}

/// The app's scheme (`scheme`, from [`perf_tests`]: none, or one with its test targets) running
/// with the StoreKit configuration at `path`. Only the run action takes it: an archive doesn't.
fn with_storekit(scheme: String, path: &str) -> String {
    let scheme = if scheme.is_empty() { "    scheme:\n".to_string() } else { scheme };
    format!("{scheme}      storeKitConfiguration: \"{path}\"\n")
}

/// The performance tests for `--perf`: their Swift, and for project.yml the app's scheme testing
/// with them and their UI-test target. Without `--perf`, none, and what an earlier one wrote goes.
fn perf_tests(out: &Path, product: &str, id: &str, bench: &Bench, perf: bool) -> Result<(String, String), String> {
    let dir = out.join("PerfTests");
    if !perf {
        let _ = std::fs::remove_dir_all(&dir);
        return Ok((String::new(), String::new()));
    }
    write(&dir.join("PerfTests.swift"), perf_tests_swift(bench))?;
    Ok((
        format!("    scheme:\n      testTargets: [{product}PerfTests]\n"),
        format!(
            "  {product}PerfTests:\n    type: bundle.ui-testing\n    platform: iOS\n    sources:\n      - path: PerfTests\n    dependencies:\n      - target: {product}\n    \
             settings:\n      base:\n        PRODUCT_BUNDLE_IDENTIFIER: {id}.perftests\n        GENERATE_INFOPLIST_FILE: YES\n        TEST_TARGET_NAME: {product}\n"
        ),
    ))
}

/// ferrotwin.toml's `[bench]`: what the performance tests (and `ferrotwin bench --scroll`) do beyond
/// launching the app.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Bench {
    /// The `id:`s the scroll test taps, in turn, from the root screen to reach the screen it
    /// scrolls (none: it scrolls the root screen).
    pub(crate) scroll_through: Vec<String>,
}

impl Bench {
    pub(crate) fn load(sections: &std::collections::BTreeMap<String, toml::Table>) -> Result<Bench, String> {
        let Some(section) = sections.get("bench") else { return Ok(Bench::default()) };
        let mut bench = Bench::default();
        for (key, value) in section {
            match (key.as_str(), value) {
                ("scroll-through", toml::Value::Array(ids)) => {
                    for id in ids {
                        let id = id.as_str().ok_or_else(|| format!("ferrotwin.toml [bench] scroll-through: {id} isn't an id; write the ids as strings"))?;
                        bench.scroll_through.push(id.to_owned());
                    }
                }
                ("scroll-through", _) => return Err("ferrotwin.toml [bench] scroll-through is a list of ids: scroll-through = [\"open-list\"]".into()),
                _ => return Err(format!("ferrotwin.toml [bench] has no `{key}` (it has scroll-through)")),
            }
        }
        Ok(bench)
    }
}

/// The performance tests, measured by XCTest: cold launch until the first frame and until the app
/// responds (XCTApplicationLaunchMetric), and a fast swipe's scroll and deceleration on the screen
/// `[bench] scroll-through` reaches (XCTOSSignpostMetric's hitch time ratio and frame rate, on a
/// device).
fn perf_tests_swift(bench: &Bench) -> String {
    let swift_string = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    let through = bench.scroll_through.iter().map(|id| swift_string(id)).collect::<Vec<_>>().join(", ");
    format!("{SWIFT_HEADER}{PERF_TESTS}").replace("[/* scroll-through */]", &format!("[{through}]"))
}

const PERF_TESTS: &str = include_str!("PerfTests.swift");

/// UniFFI's Swift and C headers for every crate, from the host build's metadata, sorted: what
/// `ferrotwin generate` holds to [`swift_keywords`], for Android too (an Android-first app hears
/// before its first iOS build).
pub(crate) fn swift_bindings(project: &Project) -> Result<Vec<PathBuf>, String> {
    let generated = project.out_dir("bindings-swift");
    let _ = std::fs::remove_dir_all(&generated);
    uniffi::generate(uniffi::GenerateOptions {
        languages: vec![uniffi::TargetLanguage::Swift],
        source: utf8(&project.host_library())?,
        out_dir: utf8(&generated)?,
        config_override: None,
        format: false,
        crate_filter: None,
        metadata_no_deps: false,
        ..Default::default()
    })
    .map_err(|e| format!("uniffi bindings: {e:#}"))?;

    let mut files = Vec::new();
    crate::util::files(&generated, &mut files).map_err(|e| format!("{}: {e}", generated.display()))?;
    files.sort();
    swift_keywords(&files)?;
    Ok(files)
}

/// A `#[uniffi::export(with_foreign)]` method named with a Swift keyword: UniFFI quotes it in the
/// trait's C vtable (`` `open` ``), which clang rejects, and only Xcode would say so (decision
/// M4 keeps the workaround: name it something else, as ferrotwin-links' `open_url`).
fn swift_keywords(files: &[PathBuf]) -> Result<(), String> {
    let mut found = Vec::new();
    for file in files.iter().filter(|f| f.extension().is_some_and(|e| e == "h")) {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        found.extend(header_keywords(&text));
    }
    if found.is_empty() {
        return Ok(());
    }
    Err(format!("a `with_foreign` method is named with a Swift keyword, which UniFFI's C header can't hold: {}; rename it", found.join(", ")))
}

/// What a header's code quotes, as `` `method` of Trait ``. (Its comments quote all sorts.)
fn header_keywords(header: &str) -> Vec<String> {
    let mut vtable = "";
    let mut found = Vec::new();
    for line in header.lines() {
        let code = line.split("//").next().unwrap_or_default();
        if let Some(name) = code.trim().strip_prefix("typedef struct UniffiVTableCallbackInterface") {
            vtable = name.trim_end_matches(['{', ' ']);
        }
        if let Some(quoted) = code.split('`').nth(1) {
            found.push(format!("`{quoted}` of {vtable}"));
        }
    }
    found
}

/// The crates the iOS library doesn't link that another platform's may: those an app takes under
/// `[target.'cfg(not(target_os = "ios"))'.dependencies]` (an Android-only capability), and every
/// platform's own (windows, wasm, …). The bindings come from the host build, so without this an
/// Android-only crate's Swift would name functions nothing links.
pub(crate) fn not_on_ios(project: &Project) -> Result<HashSet<String>, String> {
    let host = crate::project::linked_libraries(&project.dir, None)?;
    let ios = crate::project::linked_libraries(&project.dir, Some(TARGETS[0]))?;
    Ok(host.difference(&ios).cloned().collect())
}

/// UniFFI's Swift for every crate in the iOS library, and one module map for all their C modules.
/// A crate's files are named for its UniFFI namespace, its crate name unless it sets another
/// (`setup_scaffolding!("…")`), which [`not_on_ios`] can't see.
fn bindings(project: &Project, out: &Path) -> Result<(), String> {
    let left_out = not_on_ios(project)?;
    let files: Vec<PathBuf> = swift_bindings(project)?
        .into_iter()
        .filter(|file| {
            let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            !left_out.contains(stem.strip_suffix("FFI").unwrap_or(&stem))
        })
        .collect();
    let swift = out.join("Sources/Bindings");
    let include = out.join("include");
    let mut wanted_swift = Vec::new();
    let mut module_map = String::new();
    for file in &files {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let content = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
        match file.extension().and_then(|e| e.to_str()) {
            Some("swift") => {
                write(&swift.join(&name), &content)?;
                wanted_swift.push(swift.join(&name));
            }
            Some("h") => write(&include.join(&name), &content)?,
            // Clang reads one module.modulemap per directory; each crate declares its own module.
            Some("modulemap") => {
                module_map.push_str(String::from_utf8_lossy(&content).trim_end());
                module_map.push_str("\n\n");
            }
            _ => {}
        }
    }
    write(&include.join("module.modulemap"), module_map)?;
    duplicate_types(&wanted_swift)?;
    let mut existing = Vec::new();
    if swift.is_dir() {
        crate::util::files(&swift, &mut existing).map_err(|e| format!("{}: {e}", swift.display()))?;
    }
    for stale in existing.iter().filter(|f| !wanted_swift.contains(f)) {
        let _ = std::fs::remove_file(stale);
    }
    Ok(())
}

/// Every crate's bindings go into the one app module, where Kotlin keeps each in its own package
/// (`uniffi.<crate>`): two crates exporting the same type name (a screen's record and its core's
/// `SortOption`) build on Android and fail only in Xcode ("ambiguous for type lookup").
fn duplicate_types(files: &[PathBuf]) -> Result<(), String> {
    let mut seen: Vec<(String, String)> = Vec::new();
    let mut clashes = Vec::new();
    for file in files {
        let crate_name = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        for line in text.lines() {
            let Some(rest) = ["public struct ", "public enum ", "public class ", "public protocol "].iter().find_map(|p| line.strip_prefix(p)) else { continue };
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            // UniFFI's FfiConverterType<Name> clashes along with <Name>: say it once.
            if name.is_empty() || name.starts_with("FfiConverter") {
                continue;
            }
            match seen.iter().find(|(n, _)| *n == name) {
                Some((_, other)) if *other != crate_name => clashes.push(format!("`{name}` ({other}.swift and {crate_name}.swift)")),
                Some(_) => {}
                None => seen.push((name, crate_name.clone())),
            }
        }
    }
    if clashes.is_empty() {
        return Ok(());
    }
    Err(format!(
        "two crates export the same type name, and on iOS every crate's bindings share the app's Swift module: {}; rename one",
        clashes.join(", ")
    ))
}

/// Image assets: a PNG or JPEG as an image set (`twin_asset_<stem>.imageset`, holding the file as
/// it is); a WebP, which an asset catalog drops ("not a valid extension"), as a file of the bundle
/// (`Images/twin_asset_<stem>.webp`, which the generated Swift loads with UIKit). Nothing an
/// earlier build left stays: the old file of an asset whose format changed (logo.png, now
/// logo.webp) or what's left of one removed. Returns how many image sets there are.
fn image_assets(assets: &[(String, String)], from: &Path, catalog: &Path, loose: &Path) -> Result<usize, String> {
    let mut sets = Vec::new();
    let mut files = Vec::new();
    for (file, resource) in assets {
        let path = from.join(file);
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if file.to_ascii_lowercase().ends_with(".webp") {
            let shipped = loose.join(format!("{resource}.webp"));
            write(&shipped, bytes)?;
            files.push(shipped);
            continue;
        }
        let set = catalog.join(format!("{resource}.imageset"));
        write(&set.join(file), bytes)?;
        write(&set.join("Contents.json"), format!(
            "{{\n  \"images\" : [\n    {{\n      \"filename\" : \"{}\",\n      \"idiom\" : \"universal\"\n    }}\n  ],\n  \"info\" : {{\n    \"author\" : \"ferrotwin\",\n    \"version\" : 1\n  }}\n}}\n",
            file
        ))?;
        for stale in std::fs::read_dir(&set).into_iter().flatten().flatten().map(|e| e.path()) {
            if stale.file_name().is_some_and(|n| n != "Contents.json" && n != file.as_str()) {
                std::fs::remove_file(&stale).map_err(|e| format!("{}: {e}", stale.display()))?;
            }
        }
        sets.push(set);
    }
    let ours = |p: &Path| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("twin_asset_"));
    for stale in std::fs::read_dir(catalog).into_iter().flatten().flatten().map(|e| e.path()) {
        if ours(&stale) && stale.extension().is_some_and(|e| e == "imageset") && !sets.contains(&stale) {
            std::fs::remove_dir_all(&stale).map_err(|e| format!("{}: {e}", stale.display()))?;
        }
    }
    for stale in std::fs::read_dir(loose).into_iter().flatten().flatten().map(|e| e.path()) {
        if ours(&stale) && !files.contains(&stale) {
            std::fs::remove_file(&stale).map_err(|e| format!("{}: {e}", stale.display()))?;
        }
    }
    Ok(sets.len())
}

/// The launch screen's color set in the asset catalog.
const LAUNCH_COLOR: &str = "TwinLaunchBackground";

/// The theme's `background`, light and dark, as the color set the launch screen names, in the
/// same sRGB values as `Tokens.background`; false (and no set) for a theme without one.
fn launch_color(project: &Project, catalog: &Path) -> Result<bool, String> {
    let set = catalog.join(format!("{LAUNCH_COLOR}.colorset"));
    let Some((light, dark)) = project.theme.colors.get("background") else {
        let _ = std::fs::remove_dir_all(&set);
        return Ok(false);
    };
    let color = |argb: u32, appearance: &str| {
        let channel = |shift: u32| format!("\"0x{:02X}\"", (argb >> shift) & 0xFF);
        format!(
            "    {{\n{appearance}      \"color\" : {{\n        \"color-space\" : \"srgb\",\n        \"components\" : {{\n          \"alpha\" : \"{:.3}\",\n          \
             \"blue\" : {},\n          \"green\" : {},\n          \"red\" : {}\n        }}\n      }},\n      \"idiom\" : \"universal\"\n    }}",
            f64::from((argb >> 24) & 0xFF) / 255.0,
            channel(0),
            channel(8),
            channel(16),
        )
    };
    let dark_appearance = "      \"appearances\" : [\n        {\n          \"appearance\" : \"luminosity\",\n          \"value\" : \"dark\"\n        }\n      ],\n";
    write(&set.join("Contents.json"), format!(
        "{{\n  \"colors\" : [\n{},\n{}\n  ],\n  \"info\" : {{\n    \"author\" : \"ferrotwin\",\n    \"version\" : 1\n  }}\n}}\n",
        color(*light, ""),
        color(*dark, dark_appearance),
    ))?;
    Ok(true)
}

/// The launch screen: the color set's when there is one (keys for the partial Info.plist), else
/// the one Xcode generates (a build setting).
fn launch_screen(launch_color: bool) -> (String, &'static str) {
    match launch_color {
        true => (format!("    <key>UILaunchScreen</key>\n    <dict>\n        <key>UIColorName</key>\n        <string>{LAUNCH_COLOR}</string>\n    </dict>\n"), ""),
        false => (String::new(), "        INFOPLIST_KEY_UILaunchScreen_Generation: YES\n"),
    }
}

/// `notes` → `Notes`: the Xcode target and scheme.
pub(crate) fn product_name(package: &str) -> String {
    package
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map(|c| c.to_ascii_uppercase().to_string() + chars.as_str()).unwrap_or_default()
        })
        .collect()
}

const HEADER: &str = "# Generated by ferrotwin from ferrotwin.toml and the app's crates. Do not edit.\n";
const SWIFT_HEADER: &str = "// Generated by ferrotwin from ferrotwin.toml and the app's crates. Do not edit.\n";

fn utf8(path: &Path) -> Result<Utf8PathBuf, String> {
    Utf8PathBuf::from_path_buf(path.to_path_buf()).map_err(|p| format!("{}: not UTF-8", p.display()))
}

#[cfg(test)]
mod tests {
    /// project.yml pins a package as its capability says: `exactVersion`, or `from`.
    #[test]
    fn swift_packages_in_project_yml() {
        let package = |extra: (&str, &str)| crate::project::SwiftPackage {
            name: "PostHog".into(),
            url: "https://github.com/PostHog/posthog-ios".into(),
            from: (extra.0 == "from").then(|| extra.1.into()),
            exact: (extra.0 == "exact").then(|| extra.1.into()),
        };
        assert_eq!(super::package_yml(&package(("exact", "3.56.0"))).unwrap(), "  PostHog:\n    url: https://github.com/PostHog/posthog-ios\n    exactVersion: \"3.56.0\"\n");
        assert_eq!(super::package_yml(&package(("from", "3.0.0"))).unwrap(), "  PostHog:\n    url: https://github.com/PostHog/posthog-ios\n    from: \"3.0.0\"\n");
    }

    /// The Swift bindings the iOS project leaves out: a crate the app takes for every platform but
    /// iOS (the capabilities example's ferrotwin-apps), and nothing for Notes.
    #[test]
    fn the_ios_project_leaves_out_what_the_ios_library_doesnt_link() {
        let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let ferrotwin_left_out = |app: &str| {
            let mut left_out: Vec<String> = super::not_on_ios(&crate::project::Project::load(&examples.join(app)).unwrap())
                .unwrap()
                .into_iter()
                .filter(|lib| lib.starts_with("ferrotwin"))
                .collect();
            left_out.sort();
            left_out
        };
        // ferrotwin-apps is Android only, under cfg(not(target_os = "ios")).
        assert_eq!(ferrotwin_left_out("capabilities"), ["ferrotwin_apps"]);
        assert!(ferrotwin_left_out("notes").is_empty());
    }

    /// The line project.yml gets: the capabilities example's contacts with `address-book` (by
    /// default), and nothing for Notes, which turns it off.
    #[test]
    fn swift_conditions_in_project_yml() {
        let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let setting = |app: &str| super::swift_conditions_setting(&crate::project::Project::load(&examples.join(app)).unwrap());
        assert_eq!(setting("capabilities"), "        SWIFT_ACTIVE_COMPILATION_CONDITIONS: ['$(inherited)', 'FERROTWIN_AUTH_GOOGLE_IOS_SDK', 'FERROTWIN_CONTACTS_ADDRESS_BOOK']\n");
        assert_eq!(setting("notes"), "");
    }

    /// Google's SDK is in an app that asks for it (the capabilities example does), and in no other.
    #[test]
    fn googles_sdk_only_with_its_feature() {
        let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let mut project = crate::project::Project::load(&examples.join("capabilities")).unwrap();
        let has = |project: &crate::project::Project| {
            let (packages, _) = super::swift_packages(&project.capabilities);
            let plist = super::with_fragments(project, "", "").unwrap().unwrap_or_default();
            (
                packages.iter().any(|p| p.name == "GoogleSignIn"),
                super::swift_conditions_setting(project).contains("AUTH_GOOGLE"),
                plist.contains("com.googleusercontent.apps."),
            )
        };
        assert_eq!(has(&project), (true, true, true));
        let google = project.capabilities.iter_mut().find(|c| c.package == "ferrotwin-auth-google").unwrap();
        assert!(google.features.remove("ios-sdk"));
        assert_eq!(has(&project), (false, false, false));
    }

    /// Firebase is in no app that didn't ask for it: the capabilities example, which has its settings and
    /// not the feature.
    #[test]
    fn firebase_only_with_ios_fcm() {
        let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let mut project = crate::project::Project::load(&examples.join("capabilities")).unwrap();
        let has = |project: &crate::project::Project| {
            let (packages, _) = super::swift_packages(&project.capabilities);
            let plist = super::with_fragments(project, "", "").unwrap().unwrap_or_default();
            (
                packages.iter().any(|p| p.name == "FirebaseMessaging"),
                super::swift_conditions_setting(project).contains("FERROTWIN_PUSH_IOS_FCM"),
                plist.contains("FirebaseMessagingInstallationIdEnabled") && plist.contains("1:000000000000:ios:"),
            )
        };
        assert_eq!(has(&project), (false, false, false));
        project.capabilities.iter_mut().find(|c| c.package == "ferrotwin-push").unwrap().features.insert("ios-fcm".into());
        assert_eq!(has(&project), (true, true, true));
    }

    /// One package two capabilities bring is there once; at two versions it's the first one's, with a
    /// warning that names both.
    #[test]
    fn capabilities_agree_on_a_swift_package() {
        let capability = |package: &str, version: &str| {
            let meta = serde_json::from_value(serde_json::json!({
                "name": package,
                "ios-packages": [{ "name": "Sdk", "url": "https://example.com/sdk", "exact": version }],
            }))
            .unwrap();
            crate::project::Capability { package: package.into(), crate_name: package.into(), dir: std::path::PathBuf::new(), meta, features: Default::default() }
        };
        let same = [capability("a", "1.0.0"), capability("b", "1.0.0")];
        let (packages, differences) = super::swift_packages(&same);
        assert_eq!((packages.len(), differences.len()), (1, 0));
        // The first one's, as in 0.6.0, and said.
        let different = [capability("a", "1.0.0"), capability("b", "2.0.0")];
        let (packages, differences) = super::swift_packages(&different);
        assert_eq!(packages.len(), 1);
        assert!(super::package_yml(packages[0]).unwrap().contains("exactVersion: \"1.0.0\""));
        let said = &differences[0];
        assert!(said.starts_with("a and b both bring the Swift package Sdk") && said.contains("1.0.0") && said.contains("2.0.0") && said.ends_with("The app gets a's"), "{said}");
    }

    /// ferrotwin-whisper's whisper.cpp is C++ on Accelerate: an app with it links libc++ and the
    /// framework; one without links neither.
    #[test]
    fn ldflags_add_the_capabilities_frameworks_and_libraries() {
        let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let flags = |app: &str| super::ldflags(&crate::project::Project::load(&examples.join(app)).unwrap());
        let voice = flags("voice");
        assert!(voice.starts_with("'-lvoice', '-framework', 'Metal', '-framework', 'QuartzCore'"), "{voice}");
        assert!(voice.contains("'-framework', 'Accelerate'") && voice.ends_with("'-lc++'"), "{voice}");
        let notes = flags("notes");
        assert!(!notes.contains("Accelerate") && !notes.contains("c++"), "{notes}");
    }

    use super::{app_delegate, app_swift, header_keywords, release_configs, image_assets, info_fragments, launch_color, launch_screen, merge_fragments, perf_tests, perf_tests_swift, privacy_manifest, storekit, with_storekit, xcodebuild_args, Bench, Shape};
    use crate::project::Project;
    use crate::util::write;

    /// A WebP asset ships as a file of the bundle, as it is (an asset catalog drops one), a PNG
    /// in its image set; what an earlier build left goes: the image set of the PNG the WebP was
    /// before, the set of an asset since removed, a WebP since removed. The app icon's set stays.
    #[test]
    fn a_webp_asset_ships_beside_the_catalog_and_nothing_old_stays() {
        let dir = std::env::temp_dir().join(format!("ferrotwin-ios-image-assets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let webp = webp::Encoder::from_rgba(&[200, 100, 50, 255].repeat(16), 4, 4).encode(90.0).to_vec();
        write(&dir.join("assets/logo.webp"), &webp).unwrap();
        write(&dir.join("assets/badge.png"), "a png").unwrap();
        let (catalog, loose) = (dir.join("Assets.xcassets"), dir.join("Images"));
        for old in ["twin_asset_logo.imageset/logo.png", "twin_asset_gone.imageset/gone.png", "AppIcon.appiconset/icon.png", "twin_asset_badge.imageset/badge.jpg"] {
            write(&catalog.join(old), "stale").unwrap();
        }
        write(&loose.join("twin_asset_old.webp"), "stale").unwrap();
        let assets = [("logo.webp".to_string(), "twin_asset_logo".to_string()), ("badge.png".to_string(), "twin_asset_badge".to_string())];
        assert_eq!(image_assets(&assets, &dir.join("assets"), &catalog, &loose).unwrap(), 1);

        let names = |d: &std::path::Path| {
            let mut names: Vec<_> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            names.sort();
            names
        };
        assert_eq!(names(&loose), ["twin_asset_logo.webp"]);
        assert_eq!(std::fs::read(loose.join("twin_asset_logo.webp")).unwrap(), webp);
        assert_eq!(names(&catalog), ["AppIcon.appiconset", "twin_asset_badge.imageset"]);
        let set = catalog.join("twin_asset_badge.imageset");
        assert_eq!(names(&set), ["Contents.json", "badge.png"]);
        let contents = std::fs::read_to_string(set.join("Contents.json")).unwrap();
        assert!(contents.contains("\"filename\" : \"badge.png\""), "{contents}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The app's data stays off iCloud unless ferrotwin.toml says otherwise, set before the
    /// capabilities and the app's `start` can write anything.
    fn shaped(edit: impl FnOnce(&mut toml::Table)) -> Result<(Project, Shape), String> {
        let mut project = Project::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/notes")).unwrap();
        let mut ios = toml::Table::new();
        edit(&mut ios);
        project.config.sections.insert("ios".into(), ios);
        let shape = Shape::load(&project)?;
        Ok((project, shape))
    }

    /// iPhone only unless the app says otherwise, always written (XcodeGen's own default is
    /// iPhone and iPad); portrait and full screen when asked for, and portrait on an iPad that
    /// multitasks is an error, as App Store review refuses it.
    #[test]
    fn the_device_family_is_explicit_and_portrait_locks() {
        use crate::project::Orientation;
        let (_, shape) = shaped(|_| {}).unwrap();
        assert_eq!(shape.settings(Orientation::Any).unwrap(), "        TARGETED_DEVICE_FAMILY: \"1\"\n");
        let portrait = shape.settings(Orientation::Portrait).unwrap();
        assert!(portrait.contains("INFOPLIST_KEY_UISupportedInterfaceOrientations: UIInterfaceOrientationPortrait"), "{portrait}");

        let (_, shape) = shaped(|ios| {
            ios.insert("devices".into(), "iphone-and-ipad".into());
        })
        .unwrap();
        assert!(shape.settings(Orientation::Any).unwrap().contains("TARGETED_DEVICE_FAMILY: \"1,2\""));
        assert!(shape.settings(Orientation::Portrait).unwrap_err().contains("needs [ios] full-screen = true"));
        let (_, shape) = shaped(|ios| {
            ios.insert("devices".into(), "iphone-and-ipad".into());
            ios.insert("full-screen".into(), true.into());
        })
        .unwrap();
        let settings = shape.settings(Orientation::Portrait).unwrap();
        assert!(settings.contains("INFOPLIST_KEY_UIRequiresFullScreen: YES") && settings.contains("UIInterfaceOrientationPortrait"), "{settings}");

        let Err(error) = shaped(|ios| {
            ios.insert("devices".into(), "ipad".into());
        }) else { panic!("ipad alone") };
        assert!(error.contains("\"iphone\" (the default) or \"iphone-and-ipad\""), "{error}");
        // Signing reads the same section and lets these through.
        let mut sections = std::collections::BTreeMap::new();
        sections.insert("ios".to_string(), toml::toml! { devices = "iphone" full-screen = true info = { A = 1 } });
        assert!(crate::ios_ship::Signing::load(&sections).is_ok());
    }

    /// `info` keys go into the partial Info.plist as plist values; one ferrotwin writes itself is
    /// an error that says where it comes from.
    #[test]
    fn extra_info_plist_keys_are_written_as_plist() {
        let (_, shape) = shaped(|ios| {
            ios.insert("info".into(), toml::Value::Table(toml::toml! {
                ITSAppUsesNonExemptEncryption = false
                LSApplicationQueriesSchemes = ["tel", "sms"]
                Retries = 3
            }));
        })
        .unwrap();
        let keys = shape.info_keys("", "").unwrap();
        assert!(keys.contains("    <key>ITSAppUsesNonExemptEncryption</key>\n    <false/>\n"), "{keys}");
        assert!(keys.contains("<key>LSApplicationQueriesSchemes</key>\n    <array><string>tel</string><string>sms</string></array>"), "{keys}");
        assert!(keys.contains("<integer>3</integer>"), "{keys}");

        let (_, shape) = shaped(|ios| {
            ios.insert("info".into(), toml::Value::Table(toml::toml! { NSCameraUsageDescription = "x" }));
        })
        .unwrap();
        let error = shape.info_keys("", "        INFOPLIST_KEY_NSCameraUsageDescription: \"Photos\"\n").unwrap_err();
        assert!(error.contains("ferrotwin writes NSCameraUsageDescription itself"), "{error}");
        let (_, shape) = shaped(|ios| {
            ios.insert("info".into(), toml::Value::Table(toml::toml! { UIRequiresFullScreen = true }));
        })
        .unwrap();
        assert!(shape.info_keys("", "").is_err());
    }

    /// The privacy manifest has the runtime's required-reason APIs and the app's, merged, and
    /// says the app doesn't track unless it says so.
    #[test]
    fn the_privacy_manifest_has_the_runtimes_reasons_and_the_apps() {
        let (project, shape) = shaped(|_| {}).unwrap();
        let manifest = privacy_manifest(&project, &shape);
        assert!(manifest.contains("<key>NSPrivacyTracking</key>\n    <false/>"), "{manifest}");
        assert!(manifest.contains("<string>NSPrivacyAccessedAPICategoryUserDefaults</string>"), "{manifest}");
        assert!(!manifest.contains("FileTimestamp"), "Notes has no Image(url:): {manifest}");
        assert!(manifest.contains("<key>NSPrivacyCollectedDataTypes</key>\n    <array/>"), "{manifest}");

        let (project, shape) = shaped(|ios| {
            ios.insert("privacy".into(), toml::Value::Table(toml::toml! {
                api = { NSPrivacyAccessedAPICategoryUserDefaults = ["CA92.1"], NSPrivacyAccessedAPICategorySystemBootTime = ["35F9.1"] }
                collected = [{ NSPrivacyCollectedDataType = "NSPrivacyCollectedDataTypeProductInteraction", NSPrivacyCollectedDataTypeLinked = false }]
            }));
        })
        .unwrap();
        let manifest = privacy_manifest(&project, &shape);
        assert_eq!(manifest.matches("<string>CA92.1</string>").count(), 1, "the runtime's and the app's, once: {manifest}");
        assert!(manifest.contains("<string>NSPrivacyAccessedAPICategorySystemBootTime</string>") && manifest.contains("<string>35F9.1</string>"), "{manifest}");
        assert!(manifest.contains("<key>NSPrivacyCollectedDataTypeLinked</key><false/>"), "{manifest}");

        let Err(error) = shaped(|ios| {
            ios.insert("privacy".into(), toml::Value::Table(toml::toml! { api = { UserDefaults = ["CA92.1"] } }));
        }) else { panic!("a bare category") };
        assert!(error.contains("a category is NSPrivacyAccessedAPICategory"), "{error}");
    }

    #[test]
    fn backup_is_off_until_the_app_says_so() {
        let mut project = Project::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/notes")).unwrap();
        let app = app_swift(&project);
        let start = app.find("TwinPlatform.start(backup: false)\n").expect("off by default");
        assert!(start < app.find("start()\n").unwrap() && start < app.find("TwinNotifications.install()").unwrap(), "{app}");

        project.config.app.backup = true;
        assert!(app_swift(&project).contains("TwinPlatform.start(backup: true)\n"));
    }

    /// Tab screens' tabs are declared at the start, and `restore-navigation` reads what the app
    /// left in the background then and writes it as the scene goes there; without it, only the
    /// screens' `#[saved]` fields, given back before the navigation starts.
    #[test]
    fn the_start_knows_the_tabs_and_what_was_left() {
        let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let app = app_swift(&Project::load(&examples.join("navigation")).unwrap());
        assert!(app.contains("TwinSaved.restore(); TwinNavigation.shared.start(root: \"Main\", tabs: [\"Main\": [\"Inbox\", \"People\", \"Settings\"]], saved: TwinNavigation.takeSaved())\n"), "{app}");
        assert!(app.contains(".onChange(of: scenePhase) { _, phase in TwinSaved.scene(phase); navigation.scene(phase) }"), "{app}");
        assert!(app.contains("if let top = navigation.state.stack.last, navigation.tabs(top) != nil {"), "{app}");
        let notes = app_swift(&Project::load(&examples.join("notes")).unwrap());
        assert!(notes.contains("TwinSaved.restore(); TwinNavigation.shared.start(root: \"Notes\")\n"), "{notes}");
        assert!(notes.contains(".onChange(of: scenePhase) { _, phase in TwinSaved.scene(phase) }") && !notes.contains("navigation.scene"), "{notes}");
    }

    /// The app's first frame is the background alone, in the theme's `background` or the
    /// system's: the stack and the first screen come on the next turn, under iOS's launch fade.
    /// on_first_frame waits for the first screen.
    #[test]
    fn the_first_frame_is_the_background() {
        let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let home = app_swift(&Project::load(&examples.join("gallery")).unwrap());
        let root = &home[home.find("struct TwinNavRoot").unwrap()..];
        let background = root.find("            Tokens.background\n                .ignoresSafeArea()\n").expect(&home);
        let stack = root.find("if started {\n            root\n").unwrap();
        assert!(stack < background && background < root.find("NavigationStack(path: navigation.path)").unwrap(), "{home}");
        assert!(root[background..].contains(".onAppear { DispatchQueue.main.async { started = true } }"), "{home}");
        assert!(root[stack..background].contains(".onAppear { DispatchQueue.main.async { TwinPlatform.firstScreenDrawn() } }"), "{home}");

        // feed's theme has no `background`.
        assert!(app_swift(&Project::load(&examples.join("feed")).unwrap()).contains("            Color(uiColor: .systemBackground)\n"));
    }

    /// Every screen sits on the theme's `background`, safe areas included, as Android's do on its
    /// Surface: TwinRoute shows the stack's root, each pushed screen, a tab screen and each tab's
    /// screens, so the background goes there once. A theme without one leaves the system's.
    #[test]
    fn every_screen_is_on_the_themes_background() {
        let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let gallery = app_swift(&Project::load(&examples.join("gallery")).unwrap());
        let route = &gallery[gallery.find("struct TwinRoute: View").expect(&gallery)..];
        let body = &route[..route.find("@ViewBuilder").unwrap()];
        assert!(
            body.contains("        screen\n            .environment(\\.twinEntry, key)\n            // The theme's `background` behind the screen, safe areas included (Android's Surface).\n            .frame(maxWidth: .infinity, maxHeight: .infinity)\n            .background(Tokens.background.ignoresSafeArea())\n    }"),
            "{body}"
        );
        // The stacks and the tabs (TwinTabs, through the tab screen's closure) show screens only
        // through TwinRoute.
        assert!(gallery.contains("TwinRoute(key: navigation.state.stack.first ?? \"Gallery\")"), "{gallery}");
        assert!(gallery.contains(".navigationDestination(for: String.self) { TwinRoute(key: $0)"), "{gallery}");
        assert!(gallery.contains("            TwinRoute(key: top)\n"), "{gallery}");

        let feed = app_swift(&Project::load(&examples.join("feed")).unwrap());
        assert!(!feed.contains("Tokens.background") && feed.contains("        screen\n            .environment(\\.twinEntry, key)\n    }"), "{feed}");
    }

    /// A capability's `ios-delegate` gives App.swift a delegate, and adds nothing else.
    #[test]
    fn a_capability_hooks_the_app_delegate() {
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut project = Project::load(&here.join("../../examples/notes")).unwrap();
        let without = app_swift(&project);
        assert!(!without.contains("UIApplicationDelegateAdaptor"), "{without}");
        let notifications = project.capabilities.iter_mut().find(|c| c.package == "ferrotwin-notifications").unwrap();
        notifications.meta.ios_delegate = Some("TwinPush.delegate".into());
        let with = app_swift(&project);
        assert!(with.contains("struct TwinApp: App {\n    @UIApplicationDelegateAdaptor(TwinAppDelegate.self) private var appDelegate\n\n    init() {"), "{with}");
        assert!(with.contains("private lazy var delegates: [TwinApplicationDelegate] = [TwinPush.delegate]\n"), "{with}");
        for call in ["didRegisterForRemoteNotificationsWithDeviceToken", "didFailToRegisterForRemoteNotificationsWithError", "fetchCompletionHandler"] {
            assert!(with.contains(call), "{call}: {with}");
        }
        // Everything else is the same App.swift.
        let (_, delegate) = app_delegate(&project);
        assert_eq!(with.replace("    @UIApplicationDelegateAdaptor(TwinAppDelegate.self) private var appDelegate\n\n", "").replace(&delegate, ""), without);
        // Held whole, as the examples' are, and parsed by scripts/swift-check-linux: no example has a delegate.
        let golden = here.join("tests/golden/_delegate/App.swift");
        if std::env::var_os("FERROTWIN_BLESS").is_some() {
            std::fs::create_dir_all(golden.parent().unwrap()).unwrap();
            std::fs::write(&golden, &with).unwrap();
        } else {
            assert_eq!(std::fs::read_to_string(&golden).ok().as_deref(), Some(with.as_str()), "{} (FERROTWIN_BLESS=1 to accept)", golden.display());
        }
    }

    /// Each example's App.swift, held to tests/golden/<example>/App.swift: the root, the stack,
    /// the routes, the background. `FERROTWIN_BLESS=1` rewrites them; read the diff first.
    #[test]
    fn app_swift_is_golden() {
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut differ = Vec::new();
        for entry in std::fs::read_dir(here.join("../../examples")).unwrap().flatten() {
            if !entry.path().join("ferrotwin.toml").is_file() {
                continue;
            }
            let generated = app_swift(&Project::load(&entry.path()).unwrap());
            let golden = here.join("tests/golden").join(entry.file_name()).join("App.swift");
            if std::env::var_os("FERROTWIN_BLESS").is_some() {
                std::fs::create_dir_all(golden.parent().unwrap()).unwrap();
                std::fs::write(&golden, &generated).unwrap();
            } else if std::fs::read_to_string(&golden).ok().as_deref() != Some(generated.as_str()) {
                differ.push(golden.display().to_string());
            }
        }
        assert!(differ.is_empty(), "App.swift differs from (FERROTWIN_BLESS=1 to accept, after reading the diff):\n{}", differ.join("\n"));
    }

    /// The launch screen is the theme's `background`, light and dark, in the values Tokens has,
    /// so it's the first frame's color; a theme without one keeps the system's, and a color set
    /// an earlier build left goes.
    #[test]
    fn the_launch_screen_is_the_themes_background() {
        let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let dir = std::env::temp_dir().join(format!("ferrotwin-ios-launch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let catalog = dir.join("Assets.xcassets");
        assert!(launch_color(&Project::load(&examples.join("gallery")).unwrap(), &catalog).unwrap());
        let set = std::fs::read_to_string(catalog.join("TwinLaunchBackground.colorset/Contents.json")).unwrap();
        let components = |r: &str, g: &str, b: &str| format!("\"alpha\" : \"1.000\",\n          \"blue\" : \"{b}\",\n          \"green\" : \"{g}\",\n          \"red\" : \"{r}\"\n");
        let (light, dark) = (set.find(&components("0xFB", "0xF7", "0xEE")).expect(&set), set.find(&components("0x15", "0x12", "0x1D")).expect(&set));
        let appearance = set.find("\"appearance\" : \"luminosity\",\n          \"value\" : \"dark\"").expect(&set);
        assert!(light < appearance && appearance < dark, "{set}");
        assert!(set.contains("\"color-space\" : \"srgb\""), "{set}");
        assert_eq!(launch_screen(true), ("    <key>UILaunchScreen</key>\n    <dict>\n        <key>UIColorName</key>\n        <string>TwinLaunchBackground</string>\n    </dict>\n".to_string(), ""));

        // feed's theme has no `background`: the system's launch screen, as its first frame.
        assert!(!launch_color(&Project::load(&examples.join("feed")).unwrap(), &catalog).unwrap());
        assert!(!catalog.join("TwinLaunchBackground.colorset").exists());
        assert_eq!(launch_screen(false), (String::new(), "        INFOPLIST_KEY_UILaunchScreen_Generation: YES\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The app's start, then the stack, in the app's init; with `start-in-background`, the start
    /// on a queue of its own, and the first screen and links wait for it, after the background's
    /// first frame.
    #[test]
    fn the_start_runs_first_or_in_the_background() {
        let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let mut project = Project::load(&examples.join("notes")).unwrap();
        let app = app_swift(&project);
        assert!(app.contains("TwinNotifications.install()\n        start()\n        TwinSaved.restore(); TwinNavigation.shared.start(root: \"Notes\")\n    }"), "{app}");
        assert!(app.contains(".onOpenURL { platformOpened(url: $0.absoluteString) }"), "{app}");
        assert!(app.contains(".onAppear { DispatchQueue.main.async { started = true } }"), "{app}");
        assert!(!app.contains("TwinStart"), "{app}");

        project.config.app.start_in_background = true;
        let app = app_swift(&project);
        assert!(app.contains("TwinNotifications.install()\n        TwinStart.begin { start() }\n    }"), "{app}");
        assert!(app.contains(".onOpenURL { url in TwinStart.afterStart { platformOpened(url: url.absoluteString) } }"), "{app}");
        assert!(app.contains(".onAppear { DispatchQueue.main.async {\n                    TwinStart.await()\n                    TwinSaved.restore(); TwinNavigation.shared.start(root: \"Notes\")\n                    started = true\n                } }"), "{app}");
    }

    /// `ferrotwin build ios --release` builds the Release configuration, not Debug.
    #[test]
    fn release_builds_the_release_configuration() {
        assert_eq!(xcodebuild_args("Notes", false, false).join(" "), "-project Notes.xcodeproj -scheme Notes -sdk iphonesimulator -configuration Debug build");
        assert_eq!(xcodebuild_args("Notes", true, false).join(" "), "-project Notes.xcodeproj -scheme Notes -sdk iphonesimulator -configuration Release build");
        // With the performance tests: the app and the tests, for any simulator.
        assert_eq!(
            xcodebuild_args("Notes", true, true).join(" "),
            "-project Notes.xcodeproj -scheme Notes -sdk iphonesimulator -configuration Release -destination generic/platform=iOS Simulator build-for-testing"
        );
    }

    /// `[bench] scroll-through` takes ids, and nothing else is in `[bench]`.
    #[test]
    fn bench_takes_the_ids_to_scroll_through() {
        let sections = |toml: &str| toml.parse::<toml::Table>().unwrap().into_iter().map(|(k, v)| (k, v.as_table().unwrap().clone())).collect();
        assert_eq!(Bench::load(&sections("[notifications]\nongoing-reason = \"x\"\n")), Ok(Bench::default()));
        assert_eq!(Bench::load(&sections("[bench]\nscroll-through = [\"open-list\", \"a\\\"b\"]\n")), Ok(Bench { scroll_through: vec!["open-list".into(), "a\"b".into()] }));
        assert!(Bench::load(&sections("[bench]\nscroll-through = \"open-list\"\n")).unwrap_err().contains("a list of ids"));
        assert!(Bench::load(&sections("[bench]\nscroll-through = [1]\n")).unwrap_err().contains("isn't an id"));
        assert!(Bench::load(&sections("[bench]\nscroll = [\"x\"]\n")).unwrap_err().contains("no `scroll`"));
    }

    /// `ferrotwin generate ios --perf` adds the performance tests, with `[bench] scroll-through`, and
    /// a UI-test target in the app's scheme; without it, project.yml is as it was and the tests an
    /// earlier `--perf` wrote are gone.
    #[test]
    fn perf_adds_a_ui_test_target_and_takes_it_away() {
        let tests = perf_tests_swift(&Bench { scroll_through: vec!["open-list".into(), "say \"hi\"".into()] });
        assert!(tests.starts_with("// Generated by ferrotwin"), "{tests}");
        assert!(tests.contains("static let scrollThrough: [String] = [\"open-list\", \"say \\\"hi\\\"\"]\n"), "{tests}");
        assert!(tests.contains("func testLaunch() {") && tests.contains("measure(metrics: [XCTApplicationLaunchMetric()], options: options)"), "{tests}");
        assert!(tests.contains("func testLaunchResponsive() {") && tests.contains("measure(metrics: [XCTApplicationLaunchMetric(waitUntilResponsive: true)], options: options)"), "{tests}");
        assert!(tests.contains("func testScroll() throws {") && tests.contains("XCTOSSignpostMetric.scrollingAndDecelerationMetric"), "{tests}");
        assert!(perf_tests_swift(&Bench::default()).contains("static let scrollThrough: [String] = []\n"));

        let out = std::env::temp_dir().join(format!("ferrotwin-ios-perf-tests-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        let bench = Bench { scroll_through: vec!["open-list".into()] };
        let (scheme, target) = perf_tests(&out, "Notes", "com.example.notes", &bench, true).unwrap();
        assert_eq!(std::fs::read_to_string(out.join("PerfTests/PerfTests.swift")).unwrap(), perf_tests_swift(&bench));
        assert_eq!(scheme, "    scheme:\n      testTargets: [NotesPerfTests]\n");
        assert_eq!(
            target,
            "  NotesPerfTests:\n    type: bundle.ui-testing\n    platform: iOS\n    sources:\n      - path: PerfTests\n    dependencies:\n      - target: Notes\n    \
             settings:\n      base:\n        PRODUCT_BUNDLE_IDENTIFIER: com.example.notes.perftests\n        GENERATE_INFOPLIST_FILE: YES\n        TEST_TARGET_NAME: Notes\n"
        );
        assert_eq!(perf_tests(&out, "Notes", "com.example.notes", &bench, false).unwrap(), (String::new(), String::new()));
        assert!(!out.join("PerfTests").exists() && out.is_dir());
        let _ = std::fs::remove_dir_all(&out);
    }

    /// A real header's lines around the `open` UniFFI writes, with what's in its comments.
    #[test]
    fn a_swift_keyword_in_a_vtable_is_found() {
        let header = "// This file was autogenerated by some hot garbage in the `uniffi` crate.\n\
            typedef struct UniffiVTableCallbackInterfaceLinksPlatform {\n\
            UniffiCallbackInterfaceFree _Nonnull uniffiFree;\n\
            UniffiCallbackInterfaceLinksPlatformMethod0 _Nonnull `open`;\n\
            UniffiCallbackInterfaceLinksPlatformMethod1 _Nonnull composeText;\n\
            } UniffiVTableCallbackInterfaceLinksPlatform;\n";
        assert_eq!(header_keywords(header), ["`open` of LinksPlatform"]);
        assert!(header_keywords("typedef struct UniffiVTableCallbackInterfaceX {\n    Method0 _Nonnull openUrl; // not `this`\n").is_empty());
    }

    /// `[store] storekit-config` joins the app's scheme, alone or beside the performance tests.
    #[test]
    fn the_storekit_configuration_goes_on_the_run_scheme() {
        assert_eq!(with_storekit(String::new(), "StoreKit/Products.storekit"), "    scheme:\n      storeKitConfiguration: \"StoreKit/Products.storekit\"\n");
        assert_eq!(
            with_storekit("    scheme:\n      testTargets: [NotesPerfTests]\n".into(), "StoreKit/P.storekit"),
            "    scheme:\n      testTargets: [NotesPerfTests]\n      storeKitConfiguration: \"StoreKit/P.storekit\"\n"
        );
    }

    #[test]
    fn storekit_copies_the_named_file_and_refuses_what_isnt_one() {
        let root = std::env::temp_dir().join(format!("ferrotwin-ios-storekit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (dir, out) = (root.join("app"), root.join("out"));
        std::fs::create_dir_all(dir.join("store")).unwrap();
        std::fs::write(dir.join("store/Products.storekit"), "{}").unwrap();
        std::fs::write(dir.join("store/Products.json"), "{}").unwrap();
        let table = |toml: &str| -> toml::Table { toml.parse().unwrap() };

        let store = table("storekit-config = \"store/Products.storekit\"\nproducts = [\"pro\"]");
        assert_eq!(storekit(&dir, Some(&store), &out).unwrap().as_deref(), Some("StoreKit/Products.storekit"));
        assert_eq!(std::fs::read_to_string(out.join("StoreKit/Products.storekit")).unwrap(), "{}");

        // Without the key (or the section), none, and the earlier copy goes.
        assert_eq!(storekit(&dir, Some(&table("products = []")), &out).unwrap(), None);
        assert_eq!(storekit(&dir, None, &out).unwrap(), None);
        assert!(!out.join("StoreKit").exists());

        for (toml, says) in [
            ("storekit-config = \"store/Missing.storekit\"", "no such file"),
            ("storekit-config = \"store/Products.json\"", "a .storekit file"),
            ("storekit-config = \"store/a\\\"b.storekit\"", "without quotes"),
            ("storekit-config = 'store/a\\b.storekit'", "without quotes"),
            ("storekit-config = 3", "a path in the app crate"),
            ("storekit_config = \"store/Products.storekit\"", "did you mean storekit-config"),
            ("storekit-configuration = \"store/Products.storekit\"", "did you mean storekit-config"),
        ] {
            let error = storekit(&dir, Some(&table(toml)), &out).unwrap_err();
            assert!(error.contains(says), "{toml}: {error}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    fn fragment(keys: &str) -> crate::plist::Dict {
        crate::plist::parse(&format!("<plist><dict>{keys}</dict></plist>")).unwrap()
    }

    /// Capabilities' fragments join the app's keys: arrays gain each entry once, the app's own
    /// URL scheme stays, and the result is the plist written.
    #[test]
    fn fragments_merge_into_the_partial_info_plist() {
        let links = "    <key>CFBundleURLTypes</key>\n    <array>\n        <dict>\n            <key>CFBundleURLName</key>\n            <string>com.example.app</string>\n            \
                     <key>CFBundleURLSchemes</key>\n            <array>\n                <string>app</string>\n            </array>\n        </dict>\n    </array>\n";
        let work = fragment("<key>UIBackgroundModes</key><array><string>fetch</string><string>processing</string></array>\
                             <key>LSApplicationQueriesSchemes</key><array><string>maps</string></array>");
        let push = fragment("<key>UIBackgroundModes</key><array><string>remote-notification</string><string>fetch</string></array>\
                             <key>CFBundleURLTypes</key><array><dict><key>CFBundleURLSchemes</key><array><string>com.googleusercontent.apps.1</string></array></dict></array>");
        let merged = merge_fragments(links, "", vec![("ferrotwin-work (ios/Info.plist)".into(), work), ("ferrotwin-push (ios/Info.plist)".into(), push)]).unwrap();
        assert!(merged.starts_with(links.trim_end_matches("    </array>\n")), "the app's own entry first, as written:\n{merged}");
        assert!(merged.contains("<string>com.googleusercontent.apps.1</string>"), "{merged}");
        let modes = merged.split("<key>UIBackgroundModes</key>").nth(1).unwrap().split("</array>").next().unwrap();
        assert_eq!(modes.matches("<string>").count(), 3, "fetch once:\n{modes}");
        assert!(merged.contains("    <key>LSApplicationQueriesSchemes</key>\n    <array>\n        <string>maps</string>\n    </array>\n"), "{merged}");
    }

    #[test]
    fn a_fragment_key_with_two_values_or_a_build_setting_is_an_error() {
        let one = fragment("<key>NSLocationTemporaryUsageDescriptionDictionary</key><dict><key>Run</key><string>a</string></dict>");
        let two = fragment("<key>NSLocationTemporaryUsageDescriptionDictionary</key><dict><key>Run</key><string>b</string></dict>");
        let error = merge_fragments("", "", vec![("ferrotwin-location".into(), one), ("ferrotwin-run".into(), two)]).unwrap_err();
        assert_eq!(error, "Info.plist NSLocationTemporaryUsageDescriptionDictionary.Run: ferrotwin-location gives \"a\", ferrotwin-run gives \"b\"; one key has one value");

        let app = "    <key>ITSAppUsesNonExemptEncryption</key>\n    <false/>\n";
        let error = merge_fragments(app, "", vec![("ferrotwin-x".into(), fragment("<key>ITSAppUsesNonExemptEncryption</key><true/>"))]).unwrap_err();
        assert!(error.contains("the app's ferrotwin.toml (or its theme or catalog) gives false, ferrotwin-x gives true"), "{error}");

        let settings = "        INFOPLIST_KEY_NSCameraUsageDescription: \"Photos\"\n";
        let error = merge_fragments("", settings, vec![("ferrotwin-x".into(), fragment("<key>NSCameraUsageDescription</key><string>c</string>"))]).unwrap_err();
        assert!(error.contains("ferrotwin-x gives NSCameraUsageDescription, which ferrotwin writes as a build setting"), "{error}");
        let error = merge_fragments("", "", vec![("ferrotwin-x".into(), fragment("<key>CFBundleIdentifier</key><string>c</string>"))]).unwrap_err();
        assert!(error.contains("gives CFBundleIdentifier"), "{error}");
        let error = merge_fragments("", "", vec![("ferrotwin-x".into(), fragment("<key>UIDeviceFamily</key><array/>"))]).unwrap_err();
        assert!(error.contains("gives UIDeviceFamily"), "{error}");
    }

    /// `Info.plist` always; `Info.<feature>.plist` for one feature; anything else is Swift's.
    #[test]
    fn info_fragments_are_found_by_name() {
        let ios = std::env::temp_dir().join(format!("ferrotwin-fragments-{}", std::process::id()));
        for name in ["Info.plist", "Info.background.plist", "Info.a.b.plist", "Info..plist", "Other.plist", "TwinX.swift"] {
            write(&ios.join(name), "").unwrap();
        }
        assert_eq!(info_fragments(&ios), [("Info.background.plist".to_string(), Some("background".to_string())), ("Info.plist".to_string(), None)]);
        std::fs::remove_dir_all(&ios).unwrap();
    }

    /// Release's own entitlements join the localizations' Release settings, or stand alone.
    #[test]
    fn release_entitlements_go_in_the_release_configuration() {
        assert_eq!(release_configs(String::new(), None), "");
        assert_eq!(
            release_configs(String::new(), Some("Notes.release.entitlements".into())),
            "      configs:\n        Release:\n          CODE_SIGN_ENTITLEMENTS: Notes.release.entitlements\n"
        );
        assert_eq!(
            release_configs("          EXCLUDED_SOURCE_FILE_NAMES: ['*/fr.lproj/*']\n".into(), Some("N.release.entitlements".into())),
            "      configs:\n        Release:\n          EXCLUDED_SOURCE_FILE_NAMES: ['*/fr.lproj/*']\n          CODE_SIGN_ENTITLEMENTS: N.release.entitlements\n"
        );
    }
}
