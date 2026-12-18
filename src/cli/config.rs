//! `html-snap.toml`, at the project root: what to check when the pages are
//! served at a URL.

use std::collections::HashSet;
use std::path::Path;

use anyhow::Context;
use anyhow::Result;
use html_snap::Step;
use serde::Deserialize;

const FILE: &str = "html-snap.toml";

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct Config {
	/// Where the site is served. Set, `test` checks it instead of files.
	pub(crate) url: Option<String>,
	/// Whether to follow the links. Default: yes.
	pub(crate) crawl: Option<bool>,
	/// Paths to check besides the ones found, such as an error page.
	pub(crate) pages: Vec<String>,
	/// Paths whose links are not followed.
	pub(crate) skip: Vec<String>,
	/// CSS selectors of elements to leave out of the snapshots.
	pub(crate) ignore: Vec<String>,
	pub(crate) max_pages: Option<usize>,
	#[serde(rename = "scenario")]
	pub(crate) scenarios: Vec<Scenario>,
}

/// A `[[scenario]]`: a page to check after some steps.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Scenario {
	pub(crate) name: String,
	/// The path it starts at.
	pub(crate) page: String,
	pub(crate) steps: Vec<StepConfig>,
}

/// One step, such as `{ click = "button" }`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct StepConfig {
	fill: Option<String>,
	/// What to write, with `fill`.
	with: Option<String>,
	click: Option<String>,
	wait_for: Option<String>,
}

impl StepConfig {
	fn step(&self) -> Option<Step> {
		match (&self.fill, &self.with, &self.click, &self.wait_for) {
			(Some(selector), Some(value), None, None) => Some(Step::Fill {
				selector: selector.clone(),
				value: value.clone(),
			}),
			(None, None, Some(selector), None) => Some(Step::Click {
				selector: selector.clone(),
			}),
			(None, None, None, Some(selector)) => Some(Step::WaitFor {
				selector: selector.clone(),
			}),
			_ => None,
		}
	}
}

impl Scenario {
	pub(crate) fn steps(&self) -> Result<Vec<Step>> {
		self
			.steps
			.iter()
			.enumerate()
			.map(|(i, step)| {
				step.step().with_context(|| {
					format!(
						"step {} of scenario {:?} must be one of: {{ fill = \"<selector>\", with = \"<text>\" }}, {{ click = \"<selector>\" }}, {{ wait-for = \"<selector>\" }}",
						i + 1,
						self.name
					)
				})
			})
			.collect()
	}
}

impl Config {
	/// The file in `root`, or the defaults if there is none.
	pub(crate) fn read(root: &Path) -> Result<Self> {
		let path = root.join(FILE);

		match std::fs::read_to_string(&path) {
			Ok(text) => Self::parse(&text).with_context(|| format!("invalid {}", path.display())),
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
			Err(e) => Err(e).with_context(|| format!("could not read {}", path.display())),
		}
	}

	fn parse(text: &str) -> Result<Self> {
		let config: Self = toml::from_str(text)?;

		for path in config.pages.iter().chain(&config.skip) {
			if !path.starts_with('/') {
				anyhow::bail!("{path:?} in `pages` or `skip` must be a path starting with /");
			}
		}

		let mut names = HashSet::new();

		for scenario in &config.scenarios {
			scenario.steps()?;

			if scenario.name.is_empty() || !names.insert(&scenario.name) {
				anyhow::bail!(
					"every scenario needs a name of its own: {:?}",
					scenario.name
				);
			}

			if !scenario.page.starts_with('/') {
				anyhow::bail!(
					"`page` of scenario {:?} must be a path starting with /",
					scenario.name
				);
			}
		}

		Ok(config)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn reads_every_field() {
		let config = Config::parse(
			"url = 'http://localhost:8000'\ncrawl = false\npages = ['/404']\nskip = ['/admin']\n\
			 ignore = ['time']\nmax-pages = 5\n",
		)
		.unwrap();

		assert_eq!(config.url.as_deref(), Some("http://localhost:8000"));
		assert_eq!(config.crawl, Some(false));
		assert_eq!(config.pages, ["/404"]);
		assert_eq!(config.skip, ["/admin"]);
		assert_eq!(config.ignore, ["time"]);
		assert_eq!(config.max_pages, Some(5));
	}

	#[test]
	fn reads_scenarios() {
		let config = Config::parse(
			"[[scenario]]\nname = 'a'\npage = '/login'\nsteps = [\n  { fill = '#user', with = 'x' },\n  \
			 { click = 'button' },\n  { wait-for = '.error' },\n]\n",
		)
		.unwrap();

		assert_eq!(
			config.scenarios[0].steps().unwrap(),
			[
				Step::Fill {
					selector: "#user".into(),
					value: "x".into()
				},
				Step::Click {
					selector: "button".into()
				},
				Step::WaitFor {
					selector: ".error".into()
				},
			]
		);
	}

	#[test]
	fn rejects_mistakes_in_scenarios() {
		let scenario = |name: &str, page: &str, step: &str| {
			format!("[[scenario]]\nname = '{name}'\npage = '{page}'\nsteps = [{step}]\n")
		};
		let ok = scenario("a", "/", "{ click = 'a' }");
		assert!(Config::parse(&ok).is_ok());

		for text in [
			scenario("", "/", ""),
			scenario("a", "login", ""),
			scenario("a", "/", "{ fill = '#user' }"),
			scenario("a", "/", "{ click = 'a', wait-for = 'b' }"),
			scenario("a", "/", "{ press = 'a' }"),
			scenario("a", "/", "{}"),
			format!("{ok}{ok}"),
		] {
			assert!(Config::parse(&text).is_err(), "{text}");
		}
	}

	#[test]
	fn rejects_mistakes() {
		for text in [
			"page = ['/a']",
			"pages = ['a']",
			"skip = ['http://x/a']",
			"url = 1",
		] {
			assert!(Config::parse(text).is_err(), "{text}");
		}
	}

	#[test]
	fn file_is_optional() {
		let dir = tempfile::tempdir().unwrap();
		assert!(Config::read(dir.path()).unwrap().url.is_none());

		std::fs::write(dir.path().join(FILE), "nope").unwrap();
		let err = format!("{:#}", Config::read(dir.path()).unwrap_err());
		assert!(err.contains(FILE), "{err}");
	}
}
