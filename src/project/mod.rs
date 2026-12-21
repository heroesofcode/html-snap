//! What `html-snap.toml` says to check, for the command and for
//! [`assert_scenarios`](crate::assert_scenarios). Not part of the API: it may
//! change in any version.

mod config;
mod server;

use std::path::Path;

use anyhow::Context;
use anyhow::Result;

pub use self::config::Config;
use crate::Device;
use crate::PageCheck;
use crate::Scenario;
use crate::UpdateMode;
use crate::UrlChecker;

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
		site_scenarios(&[], false, &[], &config)?
	} else {
		file_scenarios(root, &[], &config)?
	};
	let checker = checker(&config, &[])?;

	Ok(
		scenarios
			.iter()
			.map(|s| {
				(
					s.name.clone(),
					checker.check_scenario(s, snapshots, devices, mode),
				)
			})
			.collect(),
	)
}

/// What checks the pages in the browser, as `html-snap.toml` says.
pub fn checker(config: &Config, ignore: &[String]) -> Result<UrlChecker> {
	let ignore: Vec<_> = config.ignore.iter().chain(ignore).cloned().collect();
	let mut checker = UrlChecker::new(&ignore).map_err(anyhow::Error::msg)?;

	if let Some(date) = config.date()? {
		checker = checker.fixed_date(date);
	}

	if config.offline {
		checker = checker.offline();
	}

	Ok(checker)
}

/// The scenarios to check: the ones in `names`, or all of them with the whole
/// site.
pub fn site_scenarios(
	urls: &[String],
	crawl: bool,
	names: &[String],
	config: &Config,
) -> Result<Vec<Scenario>> {
	let start = urls.first().or(config.url.as_ref());
	let start = start.context("scenarios need the address of the site")?;

	scenarios(start, crawl || urls.is_empty(), names, config)
}

/// The scenarios to check when the pages are files: the ones in `names`, or all
/// of them. Serves the files of the project for them.
pub fn file_scenarios(root: &Path, names: &[String], config: &Config) -> Result<Vec<Scenario>> {
	if names.is_empty() && config.scenarios.is_empty() {
		return Ok(Vec::new());
	}

	let scenarios = scenarios(&server::serve(root)?, true, names, config)?;

	for scenario in &scenarios {
		let url = url::Url::parse(&scenario.url)?;

		// The server redirects `/blog` to `/blog/`.
		if server::find_file(root, url.path()).is_none()
			&& server::find_file(root, &format!("{}/", url.path())).is_none()
		{
			anyhow::bail!(
				"the page of scenario {:?} is not a file of the project: {}. If it is served by an app, set `url` in html-snap.toml",
				scenario.name,
				url.path()
			);
		}
	}

	Ok(scenarios)
}

/// The scenarios in `names`, or all of them if there are no names and `all` is
/// set, with their pages at the site of `start`.
fn scenarios(start: &str, all: bool, names: &[String], config: &Config) -> Result<Vec<Scenario>> {
	for name in names {
		if !config.scenarios.iter().any(|s| s.name == *name) {
			anyhow::bail!("there is no scenario {name:?} in html-snap.toml");
		}
	}

	config
		.scenarios
		.iter()
		.filter(|s| names.contains(&s.name) || (names.is_empty() && all))
		.map(|s| {
			let url = url::Url::parse(start)
				.and_then(|start| start.join(&s.page))
				.with_context(|| format!("invalid page {} of {start}", s.page))?;

			// `//example.com` is another site.
			if url.origin() != url::Url::parse(start)?.origin() {
				anyhow::bail!("`page` of scenario {:?} must be a path: {}", s.name, s.page);
			}

			Ok(Scenario {
				name: s.name.clone(),
				url: url.into(),
				steps: s.steps()?,
				full_page: s.full_page,
			})
		})
		.collect()
}
