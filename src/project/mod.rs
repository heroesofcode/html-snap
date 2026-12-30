//! What `html-snap.toml` says to check, for the command and for
//! [`assert_scenarios`](crate::assert_scenarios). Not part of the API: it may
//! change in any version.

mod config;
pub(crate) mod fixtures;
mod server;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use anyhow::Context;
use anyhow::Result;
use url::Url;

pub use self::config::Config;
use crate::Device;
use crate::PageCheck;
use crate::Scenario;
use crate::UpdateMode;
use crate::UrlChecker;
use crate::url::ScenarioSetup;
use crate::url::Session;

pub struct ConfiguredScenario {
	scenario: Scenario,
	session: Option<Arc<Session>>,
	fixtures: Arc<[fixtures::Fixture]>,
	date: Option<i64>,
}

impl ConfiguredScenario {
	pub fn name(&self) -> &str {
		&self.scenario.name
	}

	pub fn check(
		&self,
		checker: &UrlChecker,
		snapshots: &Path,
		devices: &[Device],
		mode: UpdateMode,
	) -> PageCheck {
		checker.check_configured_scenario(
			&self.scenario,
			snapshots,
			devices,
			mode,
			ScenarioSetup {
				session: self.session.as_deref(),
				fixtures: Arc::clone(&self.fixtures),
				date: self.date,
			},
		)
	}
}

/// Checks every scenario of `html-snap.toml` in `root`, as
/// [`assert_scenarios`](crate::assert_scenarios) does. Fails if there is none.
pub fn check_scenarios(
	root: &Path,
	snapshots: &Path,
	devices: &[Device],
	mode: UpdateMode,
) -> Result<Vec<(String, PageCheck)>> {
	let config = Config::read(root)?;

	if config.scenarios.is_empty() {
		anyhow::bail!(
			"there is no [[scenario]] in {}",
			root.join("html-snap.toml").display()
		);
	}

	let scenarios = if config.url.is_some() {
		site_scenarios(root, &[], false, &[], &config)?
	} else {
		file_scenarios(root, &[], &config)?
	};

	let checker = checker(root, &config, &[])?;

	Ok(
		scenarios
			.iter()
			.map(|s| {
				(
					s.name().to_owned(),
					s.check(&checker, snapshots, devices, mode),
				)
			})
			.collect(),
	)
}

/// What checks the pages in the browser, as `html-snap.toml` says.
pub fn checker(root: &Path, config: &Config, ignore: &[String]) -> Result<UrlChecker> {
	let fixtures = fixtures::load(root, &config.fixtures)?;
	let ignore: Vec<_> = config.ignore.iter().chain(ignore).cloned().collect();
	let mut checker = UrlChecker::new(&ignore).map_err(anyhow::Error::msg)?;

	if let Some(date) = config.date()? {
		checker = checker.fixed_date(date);
	}

	if config.offline {
		checker = checker.offline();
	}

	Ok(checker.fixtures(fixtures))
}

/// The scenarios to check: the ones in `names`, or all of them with the whole
/// site.
pub fn site_scenarios(
	root: &Path,
	urls: &[String],
	crawl: bool,
	names: &[String],
	config: &Config,
) -> Result<Vec<ConfiguredScenario>> {
	let start = urls.first().or(config.url.as_ref());
	let start = start.context("scenarios need the address of the site")?;

	scenarios(root, start, crawl || urls.is_empty(), names, config, false)
}

/// The scenarios to check when the pages are files: the ones in `names`, or all
/// of them. Serves the files of the project for them.
pub fn file_scenarios(
	root: &Path,
	names: &[String],
	config: &Config,
) -> Result<Vec<ConfiguredScenario>> {
	if names.is_empty() && config.scenarios.is_empty() {
		return Ok(Vec::new());
	}

	scenarios(root, &server::serve(root)?, true, names, config, true)
}

/// The scenarios in `names`, or all of them if there are no names and `all` is
/// set, with their pages at the site of `start`.
fn scenarios(
	root: &Path,
	start: &str,
	all: bool,
	names: &[String],
	config: &Config,
	local: bool,
) -> Result<Vec<ConfiguredScenario>> {
	for name in names {
		if !config.scenarios.iter().any(|s| s.name == *name) {
			anyhow::bail!("there is no scenario {name:?} in html-snap.toml");
		}
	}

	let start = Url::parse(start)?;
	let mut sessions = HashMap::<&str, Arc<Session>>::new();
	config
		.scenarios
		.iter()
		.filter(|s| names.contains(&s.name) || (names.is_empty() && all))
		.map(|s| {
			let url = page(
				root,
				&start,
				&s.page,
				&format!("scenario {:?}", s.name),
				local,
			)?;
			if let Some(name) = s.session.as_deref()
				&& !sessions.contains_key(name)
			{
				let setup = &config.sessions[name];
				let url = page(
					root,
					&start,
					&setup.page,
					&format!("session {name:?}"),
					local,
				)?;
				sessions.insert(
					name,
					Arc::new(Session::new(name.into(), url, setup.steps(name)?)),
				);
			}

			Ok(ConfiguredScenario {
				scenario: Scenario {
					name: s.name.clone(),
					url: url.into(),
					steps: s.steps()?,
					full_page: s.full_page,
				},
				session: s.session.as_deref().map(|name| Arc::clone(&sessions[name])),
				fixtures: fixtures::load(root, &s.fixtures)
					.with_context(|| format!("scenario {:?}", s.name))?
					.into(),
				date: s.date()?,
			})
		})
		.collect()
}

fn page(root: &Path, start: &Url, path: &str, description: &str, local: bool) -> Result<Url> {
	let url = start
		.join(path)
		.with_context(|| format!("invalid page {path} of {start}"))?;
	if url.origin() != start.origin() {
		anyhow::bail!("`page` of {description} must be a path: {path}");
	}

	// The server redirects `/blog` to `/blog/`.
	if local
		&& server::find_file(root, url.path()).is_none()
		&& server::find_file(root, &format!("{}/", url.path())).is_none()
	{
		anyhow::bail!(
			"the page of {description} is not a file of the project: {}. If it is served by an app, set `url` in html-snap.toml",
			url.path()
		);
	}

	Ok(url)
}
