use std::collections::BTreeMap;
use std::collections::HashSet;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;

use anyhow::Context;
use anyhow::Result;
use anyhow::bail;
use base64::Engine;
use headless_chrome::protocol::cdp::Fetch;
use headless_chrome::protocol::cdp::Network;
use serde::Deserialize;
use url::Origin;
use url::Url;

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub(super) struct FixtureConfig {
	path: String,
	method: String,
	status: u16,
	file: Option<PathBuf>,
	content_type: Option<String>,
	headers: BTreeMap<String, String>,
}

impl Default for FixtureConfig {
	fn default() -> Self {
		Self {
			path: String::new(),
			method: "GET".into(),
			status: 200,
			file: None,
			content_type: None,
			headers: BTreeMap::new(),
		}
	}
}

#[derive(Debug, PartialEq, Eq, Hash)]
enum Target {
	Site { path: String, query: Option<String> },
	Absolute(Url),
}

pub(crate) struct Fixture {
	target: Target,
	method: String,
	status: u16,
	body: Option<String>,
	headers: Vec<Fetch::HeaderEntry>,
}

impl Fixture {
	fn matches(&self, method: &str, url: &Url, site: &Origin) -> bool {
		self.method == method
			&& match &self.target {
				Target::Site { path, query } => {
					url.origin() == *site && url.path() == path && url.query() == query.as_deref()
				}
				Target::Absolute(target) => url == target,
			}
	}

	fn response(&self, request_id: Fetch::RequestId) -> Fetch::FulfillRequest {
		Fetch::FulfillRequest {
			request_id,
			response_code: self.status.into(),
			response_headers: Some(self.headers.clone()),
			binary_response_headers: None,
			body: self.body.clone(),
			response_phrase: None,
		}
	}

	fn preflight(&self, request_id: Fetch::RequestId) -> Fetch::FulfillRequest {
		let mut headers: Vec<_> = self
			.headers
			.iter()
			.filter(|header| {
				header
					.name
					.to_ascii_lowercase()
					.starts_with("access-control-")
			})
			.cloned()
			.collect();
		if !headers.iter().any(|header| {
			header
				.name
				.eq_ignore_ascii_case("Access-Control-Allow-Methods")
		}) {
			headers.push(Fetch::HeaderEntry {
				name: "Access-Control-Allow-Methods".into(),
				value: self.method.clone(),
			});
		}

		Fetch::FulfillRequest {
			request_id,
			response_code: 204,
			response_headers: Some(headers),
			binary_response_headers: None,
			body: None,
			response_phrase: None,
		}
	}
}

pub(crate) fn response<'a>(
	mut fixtures: impl Iterator<Item = &'a Fixture>,
	request: &Network::Request,
	request_id: Fetch::RequestId,
	url: &Url,
	site: &Origin,
) -> Option<Fetch::FulfillRequest> {
	let preflight = preflight_method(request);
	let method = preflight.unwrap_or(&request.method);
	let fixture = fixtures.find(|fixture| fixture.matches(method, url, site))?;

	Some(if preflight.is_some() {
		fixture.preflight(request_id)
	} else {
		fixture.response(request_id)
	})
}

fn preflight_method(request: &Network::Request) -> Option<&str> {
	if request.method != "OPTIONS" {
		return None;
	}

	let headers = request.headers.0.as_ref()?.as_object()?;
	let header = |name: &str| {
		headers
			.iter()
			.find(|(key, _)| key.eq_ignore_ascii_case(name))
			.and_then(|(_, value)| value.as_str())
	};

	header("Origin")?;
	header("Access-Control-Request-Method")
}

impl FixtureConfig {
	fn target(&self) -> Result<Target> {
		if self.path.starts_with('/') && !self.path.starts_with("//") && !self.path.contains('\\') {
			let url = Url::parse(&format!("http://fixture.invalid{}", self.path))?;

			if url.fragment().is_none() {
				return Ok(Target::Site {
					path: url.path().into(),
					query: url.query().map(str::to_owned),
				});
			}
		} else if let Ok(url) = Url::parse(&self.path)
			&& matches!(url.scheme(), "http" | "https")
			&& url.fragment().is_none()
			&& url.username().is_empty()
			&& url.password().is_none()
		{
			return Ok(Target::Absolute(url));
		}

		bail!("fixture path must be a site path or HTTP(S) URL without a fragment");
	}

	fn validate(&self) -> Result<Target> {
		let target = self.target()?;

		if !token(&self.method) || self.method.bytes().any(|b| b.is_ascii_lowercase()) {
			bail!("fixture method must be an uppercase HTTP method");
		}

		if !(200..=599).contains(&self.status) {
			bail!("fixture status must be between 200 and 599");
		}

		if let Some(file) = &self.file {
			if !file
				.components()
				.all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
				|| file.as_os_str().is_empty()
			{
				bail!("fixture file must be relative to the project root");
			}

			if matches!(self.status, 204 | 205 | 304) {
				bail!("fixture status {} cannot have a body", self.status);
			}
		}

		let mut names = HashSet::new();

		for (name, value) in &self.headers {
			if !token(name) || !header_value(value) || !names.insert(name.to_ascii_lowercase()) {
				bail!("invalid or duplicate fixture header {name:?}");
			}

			if name.eq_ignore_ascii_case("content-type") {
				bail!("use content-type to set the fixture media type");
			}

			if name.eq_ignore_ascii_case("content-length")
				|| name.eq_ignore_ascii_case("transfer-encoding")
			{
				bail!("fixture header {name:?} is managed by the browser");
			}
		}

		if let Some(value) = &self.content_type
			&& (value.is_empty() || !header_value(value))
		{
			bail!("invalid fixture content-type");
		}

		Ok(target)
	}

	fn load(&self, root: &Path) -> Result<Fixture> {
		let body = self
			.file
			.as_ref()
			.map(|file| -> Result<_> {
				let path = root.join(file).canonicalize()?;

				if !path.starts_with(root) || !path.is_file() {
					bail!("fixture file must be a regular file inside the project root");
				}

				let bytes = std::fs::read(path)?;

				Ok(base64::prelude::BASE64_STANDARD.encode(bytes))
			})
			.transpose()
			.with_context(|| format!("could not read fixture file {:?}", self.file))?;
		let mut headers: Vec<_> = self
			.headers
			.iter()
			.map(|(name, value)| Fetch::HeaderEntry {
				name: name.clone(),
				value: value.clone(),
			})
			.collect();
		if let Some(content_type) = self.content_type.as_deref().or_else(|| {
			self
				.file
				.as_deref()
				.map(|file| super::server::mime(file).unwrap_or("application/octet-stream"))
		}) {
			headers.push(Fetch::HeaderEntry {
				name: "Content-Type".into(),
				value: content_type.into(),
			});
		}

		Ok(Fixture {
			target: self.target()?,
			method: self.method.clone(),
			status: self.status,
			body: body.filter(|_| self.method != "HEAD"),
			headers,
		})
	}
}

pub(super) fn validate(configs: &[FixtureConfig]) -> Result<()> {
	let mut seen = HashSet::new();

	for config in configs {
		let target = config
			.validate()
			.with_context(|| format!("fixture {} {:?}", config.method, config.path))?;
		if !seen.insert((&config.method, target)) {
			bail!("duplicate fixture {} {:?}", config.method, config.path);
		}
	}

	Ok(())
}

pub(super) fn load(root: &Path, configs: &[FixtureConfig]) -> Result<Vec<Fixture>> {
	if configs.is_empty() {
		return Ok(Vec::new());
	}

	let root = root.canonicalize()?;
	configs
		.iter()
		.map(|config| {
			config
				.load(&root)
				.with_context(|| format!("fixture {} {:?}", config.method, config.path))
		})
		.collect()
}

fn token(value: &str) -> bool {
	!value.is_empty()
		&& value
			.bytes()
			.all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^`_|~".contains(&b))
}

fn header_value(value: &str) -> bool {
	value.bytes().all(|b| b == b'\t' || b >= b' ' && b != 127)
}
