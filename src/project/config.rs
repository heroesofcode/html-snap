//! `html-snap.toml`, at the project root: the site to check, if the pages are
//! served at a URL, and the scenarios.

use std::collections::BTreeMap;
use std::collections::HashSet;
use std::path::Path;

use crate::Step;
use anyhow::Context;
use anyhow::Result;
use anyhow::bail;
use serde::Deserialize;
use toml::Value;
use toml::value::Datetime;
use toml::value::Offset;

use super::fixtures;
use super::fixtures::FixtureConfig;

const FILE: &str = "html-snap.toml";

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Config {
	/// Where the site is served. Set, `test` checks it instead of files.
	pub url: Option<String>,
	/// Whether to follow the links. Default: yes.
	pub crawl: Option<bool>,
	/// Paths to check besides the ones found, such as an error page.
	pub pages: Vec<String>,
	/// Paths whose links are not followed.
	pub skip: Vec<String>,
	/// CSS selectors of elements to leave out of the snapshots.
	pub(crate) ignore: Vec<String>,
	pub max_pages: Option<usize>,
	/// The time it always is in the pages: see [`Config::date`].
	date: Option<Value>,
	/// Whether to block the requests to other sites.
	pub(crate) offline: bool,
	#[serde(rename = "scenario")]
	pub(crate) scenarios: Vec<Scenario>,
	#[serde(rename = "session")]
	pub(super) sessions: BTreeMap<String, SessionConfig>,
	pub(super) fixtures: Vec<FixtureConfig>,
}

/// A `[[scenario]]`: a page to check after some steps.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct Scenario {
	pub(crate) name: String,
	/// The path it starts at.
	pub(crate) page: String,
	pub(crate) steps: Vec<StepConfig>,
	/// Whether the screenshots are of the whole page or only of the screen.
	#[serde(default = "yes")]
	pub(crate) full_page: bool,
	/// The time it always is in this scenario, instead of [`Config::date`].
	date: Option<Value>,
	pub(super) session: Option<String>,
	#[serde(default)]
	pub(super) fixtures: Vec<FixtureConfig>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(super) struct SessionConfig {
	pub(super) page: String,
	pub(super) steps: Vec<StepConfig>,
}

fn yes() -> bool {
	true
}

/// One step, such as `{ click = "button" }`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct StepConfig {
	fill: Option<String>,
	/// What to write, with `fill`.
	with: Option<String>,
	click: Option<String>,
	hover: Option<String>,
	press: Option<String>,
	wait_for: Option<String>,
	checkpoint: Option<String>,
	/// Optional screenshot target, with `checkpoint`.
	selector: Option<String>,
}

const STEPS: &str = "{ fill = \"<selector>\", with = \"<text>\" }, { click = \"<selector>\" }, { hover = \"<selector>\" }, { press = \"<key>\" }, { wait-for = \"<selector>\" }, { checkpoint = \"<name>\" } (optionally with selector)";

impl StepConfig {
	fn step(&self) -> Option<Step> {
		if self.selector.is_some() && self.checkpoint.is_none() {
			return None;
		}

		let fields = (
			&self.fill,
			&self.with,
			&self.click,
			&self.hover,
			&self.press,
			&self.wait_for,
			&self.checkpoint,
		);

		Some(match fields {
			(Some(selector), Some(value), None, None, None, None, None) => Step::Fill {
				selector: selector.clone(),
				value: value.clone(),
			},
			(None, None, Some(selector), None, None, None, None) => Step::Click {
				selector: selector.clone(),
			},
			(None, None, None, Some(selector), None, None, None) => Step::Hover {
				selector: selector.clone(),
			},
			(None, None, None, None, Some(key), None, None) => Step::Press { key: key.clone() },
			(None, None, None, None, None, Some(selector), None) => Step::WaitFor {
				selector: selector.clone(),
			},
			(None, None, None, None, None, None, Some(name)) => Step::Checkpoint {
				name: name.clone(),
				selector: self.selector.clone(),
			},
			_ => return None,
		})
	}
}

impl Scenario {
	pub(crate) fn steps(&self) -> Result<Vec<Step>> {
		steps(&self.steps, &format!("scenario {:?}", self.name))
	}

	/// Its own `date`, in milliseconds since 1970.
	pub(super) fn date(&self) -> Result<Option<i64>> {
		date(self.date.as_ref()).with_context(|| format!("scenario {:?}", self.name))
	}
}

impl SessionConfig {
	pub(super) fn steps(&self, name: &str) -> Result<Vec<Step>> {
		let steps = steps(&self.steps, &format!("session {name:?}"))?;
		if steps
			.iter()
			.any(|step| matches!(step, Step::Checkpoint { .. }))
		{
			bail!("session {name:?} cannot contain checkpoints");
		}

		Ok(steps)
	}
}

fn steps(configs: &[StepConfig], description: &str) -> Result<Vec<Step>> {
	let steps = configs
		.iter()
		.enumerate()
		.map(|(i, config)| {
			let step = config
				.step()
				.with_context(|| format!("step {} of {description} must be one of: {STEPS}", i + 1,))?;

			if let Some(selector) = step.selector() {
				let example = match selector.trim() {
					"" => Some("\"#submit\""),
					"@" => Some("\"@submit\""),
					"text=" => Some("\"text=Send\""),
					"label=" => Some("\"label=Email\""),
					_ => None,
				};

				if let Some(example) = example {
					bail!(
						"step {} of {description}: write what to find, such as {example}",
						i + 1,
					);
				}
			}

			if config.press.as_deref() == Some("") {
				bail!(
					"step {} of {description}: write the key to press, such as \"Enter\"",
					i + 1,
				);
			}

			Ok(step)
		})
		.collect::<Result<Vec<_>>>()?;
	crate::url::validate_checkpoints(&steps)
		.map_err(anyhow::Error::msg)
		.with_context(|| description.to_owned())?;
	Ok(steps)
}

impl Config {
	/// The file in `root`, or the defaults if there is none.
	pub fn read(root: &Path) -> Result<Self> {
		read(root, Self::parse)
	}

	/// Only the `date` of the file in `root`: a mistake in a scenario is no
	/// reason to fail a page checked without one.
	pub(crate) fn read_date(root: &Path) -> Result<Option<i64>> {
		read(root, |text| {
			date(toml::from_str::<toml::Table>(text)?.get("date"))
		})
	}

	/// `date` in milliseconds since 1970.
	pub(crate) fn date(&self) -> Result<Option<i64>> {
		date(self.date.as_ref())
	}

	fn parse(text: &str) -> Result<Self> {
		let config: Self = toml::from_str(text)?;
		config.date()?;
		fixtures::validate(&config.fixtures)?;

		for (name, setup) in &config.sessions {
			if name.trim().is_empty() || !setup.page.starts_with('/') {
				bail!("session {name:?} needs a name and a page starting with /");
			}

			setup.steps(name)?;
		}

		for path in config.pages.iter().chain(&config.skip) {
			if !path.starts_with('/') {
				anyhow::bail!("{path:?} in `pages` or `skip` must be a path starting with /");
			}
		}

		let mut names = HashSet::new();

		for scenario in &config.scenarios {
			scenario.steps()?;
			scenario.date()?;
			fixtures::validate(&scenario.fixtures)
				.with_context(|| format!("scenario {:?}", scenario.name))?;
			if let Some(session) = &scenario.session
				&& !config.sessions.contains_key(session)
			{
				bail!(
					"scenario {:?} refers to unknown session {session:?}",
					scenario.name
				);
			}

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

/// What `parse` makes of the file in `root`, or the default if there is none.
fn read<T: Default>(root: &Path, parse: impl FnOnce(&str) -> Result<T>) -> Result<T> {
	let path = root.join(FILE);

	match std::fs::read_to_string(&path) {
		Ok(text) => parse(&text).with_context(|| format!("invalid {}", path.display())),
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
		Err(e) => Err(e).with_context(|| format!("could not read {}", path.display())),
	}
}

/// A `date` in milliseconds since 1970. With no offset, it is in UTC.
fn date(value: Option<&Value>) -> Result<Option<i64>> {
	let Some(value) = value else {
		return Ok(None);
	};

	let date = match value {
		Value::Datetime(date) => Some(*date),
		Value::String(text) => text.parse().ok(),
		_ => None,
	};

	date
		.and_then(|date| millis(&date))
		.map(Some)
		.with_context(|| format!("`date` must be like \"2026-06-10T12:00:00Z\", not {value}"))
}

/// Milliseconds from 1970 to `date`, `None` if it is only a time.
fn millis(date: &Datetime) -> Option<i64> {
	let day = date.date?;
	// Years start in March here, so that a leap day is the last of its year.
	let month = (i64::from(day.month) + 9) % 12;
	let year = i64::from(day.year) - i64::from(day.month <= 2);
	let days = year * 365 + year.div_euclid(4) - year.div_euclid(100)
		+ year.div_euclid(400)
		+ (month * 153 + 2) / 5
		+ i64::from(day.day)
		- 1
		- 719_468;

	let (mut minutes, mut millis) = (days * 24 * 60, 0);

	if let Some(time) = date.time {
		minutes += i64::from(time.hour) * 60 + i64::from(time.minute);
		millis = i64::from(time.second.unwrap_or(0)) * 1000
			+ i64::from(time.nanosecond.unwrap_or(0)) / 1_000_000;
	}

	if let Some(Offset::Custom { minutes: offset }) = date.offset {
		minutes -= i64::from(offset);
	}

	Some(minutes * 60_000 + millis)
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
	fn reads_the_date() {
		let date = |value: &str| Config::parse(&format!("date = {value}"))?.date();

		assert_eq!(Config::parse("").unwrap().date().unwrap(), None);

		for (value, millis) in [
			("'2026-06-10T12:00:00Z'", 1_781_092_800_000),
			("2026-06-10T12:00:00Z", 1_781_092_800_000),
			("'2026-06-10T09:00:00-03:00'", 1_781_092_800_000),
			("'2026-06-10T12:00:00'", 1_781_092_800_000),
			("'2026-06-10'", 1_781_049_600_000),
			("'2024-02-29T23:59:59.5Z'", 1_709_251_199_500),
			("'2024-03-01'", 1_709_251_200_000),
			("'1970-01-01'", 0),
			("'1969-12-31'", -86_400_000),
		] {
			assert_eq!(date(value).unwrap(), Some(millis), "{value}");
		}

		for value in ["'today'", "'12:00:00'", "2026", "'2026-02-30'"] {
			assert!(date(value).is_err(), "{value}");
		}
	}

	#[test]
	fn a_scenario_can_have_its_own_date() {
		let scenario = |more: &str| {
			Config::parse(&format!(
				"date = '2026-06-10'\n[[scenario]]\nname = 'a'\npage = '/'\nsteps = []\n{more}"
			))
		};
		let date = |more: &str| scenario(more).unwrap().scenarios[0].date().unwrap();

		assert_eq!(date(""), None);
		assert_eq!(date("date = '1970-01-02'"), Some(86_400_000));

		let err = format!("{:#}", scenario("date = 'today'").unwrap_err());
		assert!(
			err.contains("scenario \"a\"") && err.contains("`date`"),
			"{err}"
		);
	}

	#[test]
	fn reads_scenarios() {
		let config = Config::parse(
			"[[scenario]]\nname = 'a'\npage = '/login'\nsteps = [\n  { fill = '#user', with = 'x' },\n  \
			 { click = 'button' },\n  { hover = '#menu' },\n  { press = 'Enter' },\n  { wait-for = '@error' },\n  \
			 { checkpoint = 'form' },\n  { checkpoint = 'error', selector = '@error' },\n]\n",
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
				Step::Hover {
					selector: "#menu".into()
				},
				Step::Press {
					key: "Enter".into()
				},
				Step::WaitFor {
					selector: "@error".into()
				},
				Step::Checkpoint {
					name: "form".into(),
					selector: None,
				},
				Step::Checkpoint {
					name: "error".into(),
					selector: Some("@error".into()),
				},
			]
		);
	}

	#[test]
	fn screenshots_are_of_the_whole_page_by_default() {
		let full_page = |more: &str| {
			let text = format!("[[scenario]]\nname = 'a'\npage = '/'\nsteps = []\n{more}");

			Config::parse(&text).unwrap().scenarios[0].full_page
		};

		assert!(full_page(""));
		assert!(full_page("full-page = true"));
		assert!(!full_page("full-page = false"));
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
			scenario("a", "/", "{ drag = 'a' }"),
			scenario("a", "/", "{}"),
			scenario("a", "/", "{ click = '@' }"),
			scenario("a", "/", "{ hover = '@' }"),
			scenario("a", "/", "{ click = 'text=' }"),
			scenario("a", "/", "{ fill = 'label= ', with = 'x' }"),
			scenario("a", "/", "{ press = '' }"),
			scenario("a", "/", "{ press = 'Enter', with = 'x' }"),
			scenario("a", "/", "{ hover = 'a', click = 'b' }"),
			scenario("a", "/", "{ click = 'a', selector = 'a' }"),
			scenario("a", "/", "{ click = 'a', checkpoint = 'a' }"),
			scenario("a", "/", "{ checkpoint = ' ' }"),
			scenario("a", "/", "{ checkpoint = 'a', selector = '@' }"),
			scenario("a", "/", "{ checkpoint = 'a' }, { checkpoint = 'a' }"),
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
	fn rejects_invalid_sessions_and_fixtures() {
		for text in [
			"[[scenario]]\nname = 'a'\npage = '/'\nsession = 'missing'\nsteps = []",
			"[session.member]\npage = '/'\nsteps = [{ checkpoint = 'setup' }]",
			"fixtures = [{ path = 'orders', file = 'orders.json' }]",
			"fixtures = [{ path = '/orders#today', file = 'orders.json' }]",
			"fixtures = [{ path = '/orders', file = '../orders.json' }]",
			"fixtures = [{ path = '/orders', status = 204, file = 'orders.json' }]",
			"fixtures = [{ path = '/orders', status = 700 }]",
			"fixtures = [{ path = '/orders', method = 'get' }]",
			"fixtures = [{ path = '/orders' }, { path = '/orders' }]",
			"fixtures = [{ path = '/orders', headers = { 'X-Test' = \"one\\r\\nBad: two\" } }]",
		] {
			assert!(Config::parse(text).is_err(), "{text}");
		}
	}

	#[test]
	fn reads_the_date_despite_mistakes_elsewhere() {
		let dir = tempfile::tempdir().unwrap();
		let read = |text: &str| {
			std::fs::write(dir.path().join(FILE), text).unwrap();
			Config::read_date(dir.path())
		};

		let broken = "[[scenario]]\nname = ''\n";
		assert!(Config::parse(broken).is_err());
		assert_eq!(read(broken).unwrap(), None);
		assert_eq!(
			read(&format!("date = '1970-01-02'\n{broken}")).unwrap(),
			Some(86_400_000)
		);
		assert!(read("date = 'today'").is_err());

		std::fs::remove_file(dir.path().join(FILE)).unwrap();
		assert_eq!(Config::read_date(dir.path()).unwrap(), None);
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
