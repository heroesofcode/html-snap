//! Finding a Chromium-based browser to take screenshots with: `CHROME`, the
//! default browser, what `headless_chrome` finds, then other usual places.
//!
//! What to look for depends on [`Os`] and [`Dirs`], and [`Search::found`] takes
//! the check that a file exists, so all of it is tested on any system.

use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

/// Words in the file name of a Chromium-based browser, as in `Brave Browser`,
/// `google-chrome-stable`, `msedge.exe` or `com.vivaldi.Vivaldi`.
const CHROMIUM_WORDS: &[&str] = &[
	"arc", "brave", "chrome", "chromium", "edge", "msedge", "opera", "vivaldi",
];

/// App names, which are also the names of their executables.
const MAC_APPS: &[&str] = &[
	"Google Chrome",
	"Google Chrome Beta",
	"Google Chrome Dev",
	"Google Chrome Canary",
	"Chromium",
	"Microsoft Edge",
	"Microsoft Edge Beta",
	"Microsoft Edge Dev",
	"Microsoft Edge Canary",
	"Brave Browser",
	"Brave Browser Beta",
	"Brave Browser Nightly",
	"Vivaldi",
	"Opera",
	"Opera GX",
	"Arc",
	"Google Chrome for Testing",
];

/// Includes every command `headless_chrome` looks for: it only gives the first
/// one it finds, and the others are needed in case that one does not start.
const LINUX_COMMANDS: &[&str] = &[
	"google-chrome",
	"google-chrome-stable",
	"google-chrome-beta",
	"google-chrome-dev",
	"google-chrome-unstable",
	"chromium",
	"chromium-browser",
	"chrome",
	"chrome-browser",
	"microsoft-edge",
	"microsoft-edge-stable",
	"microsoft-edge-beta",
	"microsoft-edge-dev",
	"msedge",
	"brave-browser",
	"brave-browser-stable",
	"brave",
	"vivaldi",
	"vivaldi-stable",
	"opera",
	"opera-stable",
];

const FLATPAK_APPS: &[&str] = &[
	"com.google.Chrome",
	"org.chromium.Chromium",
	"com.microsoft.Edge",
	"com.brave.Browser",
	"com.vivaldi.Vivaldi",
	"com.opera.Opera",
];

/// Relative to `Program Files` or `%LOCALAPPDATA%`.
const WINDOWS_PROGRAMS: &[&str] = &[
	"Google/Chrome/Application/chrome.exe",
	"Chromium/Application/chrome.exe",
	"Microsoft/Edge/Application/msedge.exe",
	"BraveSoftware/Brave-Browser/Application/brave.exe",
	"Vivaldi/Application/vivaldi.exe",
	"Opera/opera.exe",
	"Programs/Opera/opera.exe",
	"Programs/Opera GX/opera.exe",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Os {
	Mac,
	Windows,
	/// Linux and other Unix systems.
	Linux,
}

impl Os {
	fn current() -> Self {
		if cfg!(target_os = "macos") {
			Self::Mac
		} else if cfg!(windows) {
			Self::Windows
		} else {
			Self::Linux
		}
	}
}

/// The folders of this system and user where browsers are looked up.
#[derive(Debug, Default)]
struct Dirs {
	home: Option<PathBuf>,
	/// `PATH`.
	path: Vec<PathBuf>,
	/// Windows: `Program Files`, 64 and 32 bits, and `%LOCALAPPDATA%`.
	programs: Vec<PathBuf>,
}

impl Dirs {
	fn from_env() -> Self {
		let var = |name| {
			std::env::var_os(name)
				.filter(|v| !v.is_empty())
				.map(PathBuf::from)
		};

		Self {
			home: var("HOME"),
			path: std::env::var_os("PATH")
				.map(|path| std::env::split_paths(&path).collect())
				.unwrap_or_default(),
			programs: ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
				.into_iter()
				.filter_map(var)
				.collect(),
		}
	}
}

/// Candidates that are looked up together.
#[derive(Debug)]
struct Place {
	/// Shown when no browser is found.
	label: String,
	paths: Vec<PathBuf>,
}

/// Everywhere a browser is looked for, in order.
#[derive(Debug, Default)]
pub(crate) struct Search {
	/// `CHROME`.
	chrome: Option<PathBuf>,
	/// The executable of the default browser, whatever its engine.
	default: Option<PathBuf>,
	/// What `headless_chrome` finds.
	builtin: Option<PathBuf>,
	extra: Vec<Place>,
}

impl Search {
	/// The places to look in on this system.
	pub(crate) fn new() -> Self {
		let os = Os::current();
		let dirs = Dirs::from_env();
		let chrome = std::env::var_os("CHROME")
			.filter(|v| !v.is_empty())
			.map(PathBuf::from);

		// `CHROME` is the only one used then: skip asking the system.
		if chrome.as_deref().is_some_and(Path::is_file) {
			return Self {
				chrome,
				..Self::default()
			};
		}

		let mut extra = extra_places(os, &dirs);

		if os == Os::Windows {
			extra.insert(
				0,
				Place {
					label: "App Paths in the registry".to_string(),
					paths: registry::app_paths(),
				},
			);
		}

		Self {
			chrome,
			default: default_browser(os, &dirs),
			builtin: headless_chrome::browser::default_executable().ok(),
			extra,
		}
	}

	/// The browsers found, best first: only `CHROME` when it exists, else all of
	/// them, so the next one can be tried if one does not start.
	pub(crate) fn found(&self, exists: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
		if let Some(chrome) = self.chrome.as_ref().filter(|p| exists(p)) {
			return vec![chrome.clone()];
		}

		let default = self.default.iter().filter(|p| is_chromium(p));
		let extra = self.extra.iter().flat_map(|place| &place.paths);
		let mut found: Vec<PathBuf> = Vec::new();

		for path in default.chain(&self.builtin).chain(extra) {
			if !found.contains(path) && exists(path) {
				found.push(path.clone());
			}
		}

		found
	}

	/// What was searched, one place per line, for when nothing was found.
	pub(crate) fn describe(&self) -> String {
		let chrome = match &self.chrome {
			Some(path) => format!("{} does not exist", path.display()),
			None => "not set".to_string(),
		};

		let default = match &self.default {
			Some(path) if is_chromium(path) => format!("{} does not exist", path.display()),
			Some(path) => format!("{} is not Chromium-based", path.display()),
			None => "unknown".to_string(),
		};

		let mut out = format!(
			"- CHROME: {chrome}\n- the default browser: {default}\n- the usual commands and folders of Chrome, Chromium and Edge"
		);

		for place in &self.extra {
			out.push_str(&format!("\n- {}", place.label));
		}

		out
	}
}

/// Whether an executable is a Chromium-based browser, by its file name.
fn is_chromium(exe: &Path) -> bool {
	// Windows paths are split here too, for the tests on other systems.
	let path = exe.to_string_lossy().to_lowercase();
	let name = path.rsplit(['/', '\\']).next().unwrap_or_default();

	name
		.split(|c: char| !c.is_alphanumeric())
		.any(|word| CHROMIUM_WORDS.contains(&word))
}

/// Where `headless_chrome` does not look.
fn extra_places(os: Os, dirs: &Dirs) -> Vec<Place> {
	match os {
		Os::Mac => {
			let mut folders = vec![PathBuf::from("/Applications")];
			folders.extend(dirs.home.iter().map(|home| home.join("Applications")));

			folders
				.into_iter()
				.map(|folder| Place {
					label: format!("{}: {}", folder.display(), MAC_APPS.join(", ")),
					paths: MAC_APPS
						.iter()
						.map(|app| folder.join(format!("{app}.app/Contents/MacOS/{app}")))
						.collect(),
				})
				.collect()
		}
		Os::Linux => {
			let mut places = vec![Place {
				label: format!("PATH: {}", LINUX_COMMANDS.join(", ")),
				paths: LINUX_COMMANDS
					.iter()
					.flat_map(|command| dirs.path.iter().map(move |dir| dir.join(command)))
					.collect(),
			}];

			places.extend(flatpak_exports(dirs).into_iter().map(|exports| {
				let bin = exports.join("bin");

				Place {
					label: format!("{}: {}", bin.display(), FLATPAK_APPS.join(", ")),
					paths: FLATPAK_APPS.iter().map(|app| bin.join(app)).collect(),
				}
			}));

			places
		}
		Os::Windows => dirs
			.programs
			.iter()
			.map(|folder| Place {
				label: format!(
					"{}: Chrome, Chromium, Edge, Brave, Vivaldi, Opera",
					folder.display()
				),
				paths: WINDOWS_PROGRAMS
					.iter()
					.map(|exe| folder.join(exe))
					.collect(),
			})
			.collect(),
	}
}

/// Where Flatpak puts the commands (`bin`) and `.desktop` files (`share`) of
/// the apps installed for the system and for the user.
fn flatpak_exports(dirs: &Dirs) -> Vec<PathBuf> {
	let mut exports = vec![PathBuf::from("/var/lib/flatpak/exports")];
	exports.extend(
		dirs
			.home
			.iter()
			.map(|home| home.join(".local/share/flatpak/exports")),
	);

	exports
}

/// The executable of the user's default browser, whatever its engine.
fn default_browser(os: Os, dirs: &Dirs) -> Option<PathBuf> {
	match os {
		Os::Mac => {
			// LaunchServices' own answer for `https`, with the app resolved to its
			// executable.
			const JS: &str = "ObjC.import('AppKit'); \
				const url = $.NSURL.URLWithString('https://example.com'); \
				const app = $.NSWorkspace.sharedWorkspace.URLForApplicationToOpenURL(url); \
				$.NSBundle.bundleWithURL(app).executablePath.js";

			output("/usr/bin/osascript", &["-l", "JavaScript", "-e", JS]).map(PathBuf::from)
		}
		Os::Linux => {
			let id = output("xdg-settings", &["get", "default-web-browser"])?;
			let entry = desktop_dirs(dirs)
				.iter()
				.find_map(|dir| std::fs::read_to_string(dir.join(&id)).ok())?;

			linux_executable(&id, &entry, dirs, Path::is_file)
		}
		Os::Windows => windows_executable(&registry::default_browser_command()?),
	}
}

/// What a command prints, trimmed; `None` if it fails or prints nothing.
fn output(program: &str, args: &[&str]) -> Option<String> {
	let out = Command::new(program).args(args).output().ok()?;
	let text = String::from_utf8(out.stdout).ok()?.trim().to_string();

	(out.status.success() && !text.is_empty()).then_some(text)
}

/// Folders with `.desktop` files, the user's first.
fn desktop_dirs(dirs: &Dirs) -> Vec<PathBuf> {
	let var = |name| std::env::var_os(name).filter(|v| !v.is_empty());

	let user = var("XDG_DATA_HOME")
		.map(PathBuf::from)
		.or_else(|| dirs.home.as_ref().map(|home| home.join(".local/share")));
	let system = var("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());

	user
		.into_iter()
		.chain(std::env::split_paths(&system))
		.chain(flatpak_exports(dirs).iter().map(|dir| dir.join("share")))
		.map(|dir| dir.join("applications"))
		.chain([PathBuf::from("/var/lib/snapd/desktop/applications")])
		.collect()
}

/// The executable a `.desktop` file runs. `id` is its file name.
fn linux_executable(
	id: &str,
	entry: &str,
	dirs: &Dirs,
	exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
	let exec = entry
		.lines()
		.skip_while(|line| line.trim() != "[Desktop Entry]")
		.skip(1)
		// The next groups are the actions, like "New private window".
		.take_while(|line| !line.starts_with('['))
		.find_map(|line| {
			let (key, value) = line.split_once('=')?;

			(key.trim() == "Exec").then(|| value.trim())
		})?;

	// `env NAME=value command`, as in the entries of snaps.
	let program = split_exec(exec)
		.into_iter()
		.find(|arg| arg != "env" && !arg.ends_with("/env") && !arg.contains('='))?;

	// `flatpak run ... com.brave.Browser`: the app has a command of its own.
	if program.rsplit('/').next() == Some("flatpak") {
		let app = id.strip_suffix(".desktop").unwrap_or(id);

		return flatpak_exports(dirs)
			.iter()
			.map(|exports| exports.join("bin").join(app))
			.find(|path| exists(path));
	}

	if program.contains('/') {
		return Some(PathBuf::from(program));
	}

	dirs
		.path
		.iter()
		.map(|dir| dir.join(&program))
		.find(|path| exists(path))
}

/// Splits an `Exec=` line into its arguments, which may be in double quotes.
fn split_exec(exec: &str) -> Vec<String> {
	let mut args = Vec::new();
	let mut arg = String::new();
	let mut quoted = false;
	let mut chars = exec.chars();

	while let Some(c) = chars.next() {
		match c {
			'"' => quoted = !quoted,
			'\\' if quoted => arg.extend(chars.next()),
			c if c.is_whitespace() && !quoted => {
				if !arg.is_empty() {
					args.push(std::mem::take(&mut arg));
				}
			}
			c => arg.push(c),
		}
	}

	if !arg.is_empty() {
		args.push(arg);
	}

	args
}

/// The executable of a command in the registry: `"C:\...\chrome.exe" -- "%1"`,
/// where the quotes may be missing.
fn windows_executable(command: &str) -> Option<PathBuf> {
	let command = command.trim();

	let exe = match command.strip_prefix('"') {
		Some(rest) => rest.split('"').next()?,
		None => {
			let end = command.to_ascii_lowercase().find(".exe")? + ".exe".len();

			&command[..end]
		}
	};

	(!exe.is_empty()).then(|| PathBuf::from(exe))
}

#[cfg(windows)]
mod registry {
	use std::path::PathBuf;

	use winreg::RegKey;
	use winreg::enums::HKEY_CLASSES_ROOT;
	use winreg::enums::HKEY_CURRENT_USER;
	use winreg::enums::HKEY_LOCAL_MACHINE;

	const APP_PATHS: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths";
	const HTTPS_CHOICE: &str =
		r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice";

	/// The command that opens `https` links.
	pub(super) fn default_browser_command() -> Option<String> {
		let prog_id: String = RegKey::predef(HKEY_CURRENT_USER)
			.open_subkey(HTTPS_CHOICE)
			.and_then(|key| key.get_value("ProgId"))
			.ok()?;

		RegKey::predef(HKEY_CLASSES_ROOT)
			.open_subkey(format!(r"{prog_id}\shell\open\command"))
			.and_then(|key| key.get_value(""))
			.ok()
	}

	/// Browsers registered by their installers, for the user and the machine.
	pub(super) fn app_paths() -> Vec<PathBuf> {
		let exes = [
			"chrome.exe",
			"msedge.exe",
			"brave.exe",
			"vivaldi.exe",
			"opera.exe",
		];

		exes
			.iter()
			.flat_map(|exe| [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].map(|root| (root, exe)))
			.filter_map(|(root, exe)| {
				RegKey::predef(root)
					.open_subkey(format!(r"{APP_PATHS}\{exe}"))
					.and_then(|key| key.get_value::<String, _>(""))
					.ok()
			})
			.map(|path| PathBuf::from(path.trim_matches('"')))
			.collect()
	}
}

#[cfg(not(windows))]
mod registry {
	use std::path::PathBuf;

	pub(super) fn default_browser_command() -> Option<String> {
		None
	}

	pub(super) fn app_paths() -> Vec<PathBuf> {
		Vec::new()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn dirs() -> Dirs {
		Dirs {
			home: Some("/home/me".into()),
			path: vec!["/usr/local/bin".into(), "/usr/bin".into()],
			programs: vec![
				"C:/Program Files".into(),
				"C:/Users/me/AppData/Local".into(),
			],
		}
	}

	fn search(os: Os) -> Search {
		Search {
			extra: extra_places(os, &dirs()),
			..Search::default()
		}
	}

	/// What is found when only `installed` exist.
	fn found(search: &Search, installed: &[&str]) -> Vec<PathBuf> {
		search.found(|path| installed.iter().any(|i| Path::new(i) == path))
	}

	#[test]
	fn order() {
		let mut search = search(Os::Linux);
		search.chrome = Some("/my/chrome".into());
		search.default = Some("/usr/bin/vivaldi".into());
		search.builtin = Some("/usr/bin/chromium".into());

		let mut installed = vec![
			"/usr/bin/brave-browser",
			"/usr/bin/vivaldi",
			"/usr/bin/chromium",
		];

		// `vivaldi`, also one of the extra commands, is not repeated.
		assert_eq!(
			found(&search, &installed),
			[
				"/usr/bin/vivaldi",
				"/usr/bin/chromium",
				"/usr/bin/brave-browser"
			]
			.map(PathBuf::from)
		);

		installed.push("/my/chrome");
		assert_eq!(found(&search, &installed), [PathBuf::from("/my/chrome")]);
	}

	#[test]
	fn default_browser_of_another_engine_is_skipped() {
		let mut search = search(Os::Linux);
		search.default = Some("/usr/bin/firefox".into());
		search.builtin = Some("/usr/bin/chromium".into());

		assert_eq!(
			found(&search, &["/usr/bin/firefox", "/usr/bin/chromium"]),
			[PathBuf::from("/usr/bin/chromium")]
		);
	}

	#[test]
	fn extra_candidates() {
		for (os, path) in [
			(
				Os::Mac,
				"/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
			),
			(
				Os::Mac,
				"/home/me/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
			),
			(Os::Linux, "/usr/bin/opera"),
			(Os::Linux, "/usr/bin/microsoft-edge-stable"),
			(Os::Linux, "/usr/bin/chrome-browser"),
			(Os::Linux, "/var/lib/flatpak/exports/bin/com.google.Chrome"),
			(
				Os::Linux,
				"/home/me/.local/share/flatpak/exports/bin/com.brave.Browser",
			),
			(
				Os::Windows,
				"C:/Users/me/AppData/Local/Google/Chrome/Application/chrome.exe",
			),
			(
				Os::Windows,
				"C:/Program Files/Microsoft/Edge/Application/msedge.exe",
			),
		] {
			assert_eq!(found(&search(os), &[path]), [PathBuf::from(path)]);
		}
	}

	#[test]
	fn nothing_found_says_what_was_searched() {
		let mut search = search(Os::Linux);
		search.chrome = Some("/my/chrome".into());
		search.default = Some("/usr/bin/firefox".into());
		assert!(found(&search, &[]).is_empty());

		let text = search.describe();
		for part in [
			"CHROME: /my/chrome does not exist",
			"/usr/bin/firefox is not Chromium-based",
			"PATH: google-chrome, google-chrome-stable",
			"com.vivaldi.Vivaldi",
		] {
			assert!(text.contains(part), "{part}: {text}");
		}
	}

	#[test]
	fn chromium_based() {
		for exe in [
			"/Applications/Arc.app/Contents/MacOS/Arc",
			"/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
			"/usr/bin/google-chrome-stable",
			"/snap/bin/chromium",
			"/var/lib/flatpak/exports/bin/com.brave.Browser",
			r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
			r"C:\Users\me\AppData\Local\Programs\Opera\opera.exe",
		] {
			assert!(is_chromium(Path::new(exe)), "{exe}");
		}

		for exe in [
			"/Applications/Safari.app/Contents/MacOS/Safari",
			"/Applications/Firefox.app/Contents/MacOS/firefox",
			"/opt/chrome/search",
			r"C:\Program Files\Mozilla Firefox\firefox.exe",
		] {
			assert!(!is_chromium(Path::new(exe)), "{exe}");
		}
	}

	#[test]
	fn desktop_entries() {
		let exe = |id: &str, exec: &str| {
			let entry = format!(
				"[Desktop Entry]\nName=Browser\nExec={exec}\n\n[Desktop Action new]\nExec=/other\n"
			);
			linux_executable(id, &entry, &dirs(), |path| {
				path.starts_with("/usr/bin") || path.starts_with("/var/lib/flatpak")
			})
		};

		for (id, exec, expected) in [
			(
				"google-chrome.desktop",
				"/usr/bin/google-chrome-stable %U",
				"/usr/bin/google-chrome-stable",
			),
			(
				"brave-browser.desktop",
				"brave-browser %U",
				"/usr/bin/brave-browser",
			),
			(
				"opera.desktop",
				r#""/opt/my apps/opera" %U"#,
				"/opt/my apps/opera",
			),
			(
				"chromium_chromium.desktop",
				"env BAMF_DESKTOP_FILE_HINT=/x.desktop /snap/bin/chromium %U",
				"/snap/bin/chromium",
			),
			(
				"com.brave.Browser.desktop",
				"/usr/bin/flatpak run --command=brave com.brave.Browser @@u %U @@",
				"/var/lib/flatpak/exports/bin/com.brave.Browser",
			),
		] {
			assert_eq!(exe(id, exec), Some(expected.into()), "{exec}");
		}

		assert_eq!(
			linux_executable("a.desktop", "[Desktop Entry]\n", &dirs(), |_| true),
			None
		);
	}

	#[test]
	fn registry_commands() {
		let chrome = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
		for command in [
			format!(r#""{chrome}" --single-argument %1"#),
			format!("{chrome} -- %1"),
			chrome.to_string(),
		] {
			assert_eq!(
				windows_executable(&command),
				Some(chrome.into()),
				"{command}"
			);
		}

		assert_eq!(windows_executable(""), None);
	}
}
