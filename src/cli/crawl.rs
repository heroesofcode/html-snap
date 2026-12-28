//! The pages of a site to check: the ones asked for and, when crawling, the
//! ones their links lead to. Links are only opened, nothing is clicked.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::VecDeque;
use std::path::Path;
use std::path::PathBuf;

use anyhow::Context;
use anyhow::Result;
use html_snap::url_snapshot_dir;
use url::Url;

/// Pages checked of the same route: `/product/1`, `/product/2`, `/product/3`.
const PER_ROUTE: usize = 3;

/// Links to these are files, not pages.
const FILE_EXTS: &[&str] = &[
	"7z", "apk", "avif", "bin", "csv", "css", "dmg", "doc", "docx", "eps", "epub", "exe", "gif",
	"gz", "ico", "ics", "jpeg", "jpg", "js", "json", "md", "mov", "mp3", "mp4", "msi", "ogg", "pdf",
	"png", "ppt", "pptx", "rar", "rss", "svg", "tar", "tgz", "txt", "wav", "webm", "webp", "xls",
	"xlsx", "xml", "zip",
];

/// Links found to pages of one route.
#[derive(Default)]
struct Route {
	checked: usize,
	skipped: usize,
	/// The first one skipped.
	example: String,
}

pub(crate) struct Pages {
	/// Pages to check for sure: the ones asked for.
	asked: VecDeque<Url>,
	/// Links to pages with a snapshot.
	saved: VecDeque<Url>,
	/// Links to the other pages. They wait for all of the above, so that a new
	/// page never takes the place of one with a snapshot.
	new: VecDeque<Url>,
	/// Every page in a queue, now or before, by the folder of its snapshots.
	seen: HashMap<PathBuf, Url>,
	checked: usize,
	routes: BTreeMap<String, Route>,
	crawl: Option<Crawl>,
	/// Links left out because of `max_pages`.
	over_limit: usize,
}

/// How to follow links.
pub(crate) struct Crawl {
	/// Paths not to follow: see [`matches`].
	pub(crate) skip: Vec<String>,
	pub(crate) max_pages: usize,
}

impl Pages {
	/// Starts with `urls`, which are always checked, and follows their links
	/// if `crawl` is set.
	pub(crate) fn new(urls: &[String], crawl: Option<Crawl>) -> Result<Self> {
		let mut pages = Self {
			asked: VecDeque::new(),
			saved: VecDeque::new(),
			new: VecDeque::new(),
			seen: HashMap::new(),
			checked: 0,
			routes: BTreeMap::new(),
			crawl,
			over_limit: 0,
		};

		for url in urls {
			let dir = folder(url)?;
			let url = Url::parse(url).with_context(|| format!("invalid URL {url}"))?;

			if pages.crawl.is_some()
				&& let Some(first) = pages.asked.front()
				&& first.origin() != url.origin()
			{
				anyhow::bail!("cannot crawl {first} and {url} together: they are different sites");
			}

			match pages.seen.get(&dir) {
				// `/a` and `/a/` save to the same folder: they would overwrite
				// each other.
				Some(other) if *other != url => anyhow::bail!(
					"{other} and {url} have the same snapshot, {}: check them apart, with a different --snapshots",
					dir.display()
				),
				Some(_) => {}
				None => {
					pages.seen.insert(dir, url.clone());
					pages.asked.push_back(url);
				}
			}
		}

		Ok(pages)
	}

	/// The next page to check. The links of each one are added before asking for
	/// another.
	pub(crate) fn next(&mut self) -> Option<Url> {
		if let Some(url) = self.asked.pop_front() {
			self.checked += 1;

			if let Some(route) = route(&url) {
				self.routes.entry(route).or_default().checked += 1;
			}

			return Some(url);
		}

		let max_pages = self.crawl.as_ref()?.max_pages;

		loop {
			let (url, saved) = match self.saved.pop_front() {
				Some(url) => (url, true),
				None => (self.new.pop_front()?, false),
			};

			let mut route = route(&url).map(|route| self.routes.entry(route).or_default());

			if let Some(route) = route.as_mut().filter(|r| !saved && r.checked >= PER_ROUTE) {
				if route.skipped == 0 {
					route.example = path_of(&url);
				}

				route.skipped += 1;

				continue;
			}

			if self.checked >= max_pages {
				self.over_limit += 1;

				continue;
			}

			if let Some(route) = route {
				route.checked += 1;
			}

			self.checked += 1;

			return Some(url);
		}
	}

	/// Queues the links of `page`, looking in `snapshots` for the ones with a
	/// snapshot.
	pub(crate) fn add_links(&mut self, page: &Url, links: &[String], snapshots: &Path) {
		let Some(crawl) = &self.crawl else {
			return;
		};

		for link in links {
			let Some(url) = page_link(page, link) else {
				continue;
			};

			let Ok(dir) = folder(url.as_str()) else {
				continue;
			};

			if self.seen.contains_key(&dir) || crawl.skip.iter().any(|skip| matches(skip, &url)) {
				continue;
			}

			if snapshots.join(&dir).join(html_snap::SNAP_FILE).exists() {
				self.saved.push_back(url.clone());
			} else {
				self.new.push_back(url.clone());
			}

			self.seen.insert(dir, url);
		}
	}

	/// What was left out, to tell the user.
	pub(crate) fn notes(&self) -> Vec<String> {
		let mut notes = Vec::new();

		for route in self.routes.values().filter(|r| r.skipped > 0) {
			notes.push(format!(
				"{} more like {} not checked: {} of the same route are",
				route.skipped, route.example, route.checked
			));
		}

		if let Some(crawl) = &self.crawl {
			if self.over_limit > 0 {
				notes.push(format!(
					"{} more pages not checked: the limit is {} (--max-pages)",
					self.over_limit, crawl.max_pages
				));
			}

			if self.seen.len() == 1 {
				notes.push(
					"no links to other pages found. Pages opened by a button can be listed in `pages`, in html-snap.toml"
						.to_string(),
				);
			}
		}

		notes
	}
}

fn folder(url: &str) -> Result<PathBuf> {
	url_snapshot_dir(url, Path::new("")).map_err(anyhow::Error::msg)
}

fn path_of(url: &Url) -> String {
	url[url::Position::BeforePath..].to_string()
}

/// `link` as the URL of a page of the same site as `page`, if it is one.
fn page_link(page: &Url, link: &str) -> Option<Url> {
	let mut url = Url::parse(link).ok()?;

	if url.origin() != page.origin() {
		return None;
	}

	let file = url.path().rsplit('/').next().unwrap_or_default();

	if let Some((_, ext)) = file.rsplit_once('.')
		&& FILE_EXTS.contains(&ext.to_ascii_lowercase().as_str())
	{
		return None;
	}

	if hash_route(&url).is_none() {
		url.set_fragment(None);
	}

	Some(url)
}

/// Whether the page at `url` is `skip` or is under it. `*` is any one part:
/// `/product/*/delete`. Pages with a hash are written with it: `/#/logout`.
fn matches(skip: &str, url: &Url) -> bool {
	let parts = |path: &str| -> Vec<String> {
		path
			.replace('#', "/#/")
			.split('/')
			.filter(|p| !p.is_empty())
			.map(str::to_string)
			.collect()
	};

	let skip = parts(skip);
	let page = parts(&match hash_route(url) {
		Some((path, _)) => format!("{}#{path}", url.path()),
		None => url.path().to_string(),
	});

	// `/` is the home page, not the whole site.
	if skip.is_empty() {
		return page.is_empty();
	}

	page.len() >= skip.len() && skip.iter().zip(&page).all(|(s, p)| s == "*" || s == p)
}

/// The path and the query inside the hash of `url`: `/#/blog?page=2` has
/// `/blog` and `page=2`. `None` for `#plans`, which is a place in the page.
fn hash_route(url: &Url) -> Option<(&str, &str)> {
	let fragment = url
		.fragment()
		.filter(|f| f.len() > 1 && (f.starts_with('/') || f.starts_with("!/")))?;

	Some(fragment.split_once('?').unwrap_or((fragment, "")))
}

/// The route of a page that is one of many, `None` for a page of its own:
/// `/product/12/` is `/product/*`, `/blog?page=2` is `/blog?page`.
fn route(url: &Url) -> Option<String> {
	let mut many = false;
	let mut part_of = |part: &str| {
		if is_id(part) {
			many = true;

			"*".to_string()
		} else {
			part.to_string()
		}
	};

	let mut out: Vec<_> = url
		.path()
		.split('/')
		.filter(|p| !p.is_empty())
		.map(&mut part_of)
		.collect();

	let (hash_path, hash_query) = hash_route(url).unwrap_or_default();

	if !hash_path.is_empty() {
		out.push("#".to_string());
		out.extend(
			hash_path
				.split('/')
				.filter(|p| !p.is_empty())
				.map(&mut part_of),
		);
	}

	let mut keys: Vec<_> = url
		.query_pairs()
		.chain(url::form_urlencoded::parse(hash_query.as_bytes()))
		.map(|(key, _)| key.into_owned())
		.collect();
	keys.sort();
	keys.dedup();

	if !keys.is_empty() {
		many = true;
	}

	many.then(|| format!("/{}?{}", out.join("/"), keys.join("&")))
}

/// `12`, `12-blue-shirt`, `blue-shirt-12`, or a UUID or other long hex id.
fn is_id(part: &str) -> bool {
	let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
	let hex = part.len() >= 8
		&& part.bytes().any(|b| b.is_ascii_digit())
		&& part.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');

	hex
		|| number(part)
		|| part.split('-').next().is_some_and(number)
		|| part.rsplit('-').next().is_some_and(number)
}

#[cfg(test)]
mod tests {
	use super::*;

	const SITE: &str = "http://localhost:8000";

	fn crawl(skip: &[&str], max_pages: usize) -> Option<Crawl> {
		Some(Crawl {
			skip: skip.iter().map(|s| s.to_string()).collect(),
			max_pages,
		})
	}

	fn urls(paths: &[&str]) -> Vec<String> {
		paths.iter().map(|p| format!("{SITE}{p}")).collect()
	}

	/// The pages checked after the home page, whose links are `links`.
	fn follow(pages: &mut Pages, links: &[&str], snapshots: &Path) -> Vec<String> {
		let home = pages.next().unwrap();
		pages.add_links(&home, &urls(links), snapshots);

		std::iter::from_fn(|| pages.next())
			.map(|url| path_of(&url))
			.collect()
	}

	#[test]
	fn follows_links_to_pages_once() {
		let mut pages = Pages::new(&urls(&["/"]), crawl(&["/admin", "/x/*/delete"], 100)).unwrap();
		let found = follow(
			&mut pages,
			&[
				"/about",
				"/about/",
				"/about#team",
				"/#top",
				"/#/login",
				"/#/",
				"/menu.PDF",
				"/admin/users",
				"/administrator",
				"/x/a/delete",
				"/x/a",
			],
			Path::new(""),
		);

		assert_eq!(found, ["/about", "/#/login", "/administrator", "/x/a"]);
		assert!(pages.notes().is_empty());
	}

	#[test]
	fn stays_on_the_site() {
		let page = Url::parse(SITE).unwrap();

		for link in [
			"http://localhost:9000/a",
			"https://localhost:8000/a",
			"https://example.com/",
			"mailto:a@example.com",
			"javascript:void(0)",
		] {
			assert!(page_link(&page, link).is_none(), "{link}");
		}
	}

	#[test]
	fn checks_a_few_pages_of_a_route() {
		let mut pages = Pages::new(&urls(&["/"]), crawl(&[], 100)).unwrap();
		let found = follow(
			&mut pages,
			&[
				"/p/1",
				"/p/2",
				"/p/3",
				"/p/4",
				"/p/5",
				"/p/new",
				"/b?page=1",
				"/b?page=2",
				"/b?page=3",
				"/b?page=4",
				"/b",
			],
			Path::new(""),
		);

		assert_eq!(
			found,
			[
				"/p/1",
				"/p/2",
				"/p/3",
				"/p/new",
				"/b?page=1",
				"/b?page=2",
				"/b?page=3",
				"/b"
			]
		);

		let notes = pages.notes().join("\n");
		assert!(notes.contains("2 more like /p/4"), "{notes}");
		assert!(notes.contains("1 more like /b?page=4"), "{notes}");
	}

	#[test]
	fn keeps_the_pages_of_a_route_with_a_snapshot() {
		let dir = tempfile::tempdir().unwrap();
		let saved = url_snapshot_dir(&format!("{SITE}/p/9"), dir.path()).unwrap();
		std::fs::create_dir_all(&saved).unwrap();
		std::fs::write(saved.join(html_snap::SNAP_FILE), "").unwrap();

		let mut pages = Pages::new(&urls(&["/"]), crawl(&[], 100)).unwrap();
		let found = follow(&mut pages, &["/p/12", "/p/11", "/p/10", "/p/9"], dir.path());

		assert_eq!(found, ["/p/9", "/p/12", "/p/11"]);
	}

	/// `/new` comes first and links to new products; the saved one is only
	/// linked by `/old`, later on.
	#[test]
	fn new_pages_never_replace_one_with_a_snapshot() {
		let dir = tempfile::tempdir().unwrap();

		for path in ["/old", "/p/9"] {
			let saved = url_snapshot_dir(&format!("{SITE}{path}"), dir.path()).unwrap();
			std::fs::create_dir_all(&saved).unwrap();
			std::fs::write(saved.join(html_snap::SNAP_FILE), "").unwrap();
		}

		let links = |page: &str| match page {
			"/" => urls(&["/p/1", "/p/2", "/p/3", "/new", "/old"]),
			"/old" => urls(&["/p/9"]),
			_ => Vec::new(),
		};

		let checked = |max_pages| {
			let mut pages = Pages::new(&urls(&["/"]), crawl(&[], max_pages)).unwrap();
			let mut checked = Vec::new();

			while let Some(url) = pages.next() {
				let path = path_of(&url);
				pages.add_links(&url, &links(&path), dir.path());
				checked.push(path);
			}

			checked
		};

		assert_eq!(checked(100), ["/", "/old", "/p/9", "/p/1", "/p/2", "/new"]);
		assert_eq!(checked(3), ["/", "/old", "/p/9"]);
	}

	#[test]
	fn stops_at_the_limit() {
		let mut pages = Pages::new(&urls(&["/"]), crawl(&[], 3)).unwrap();
		let found = follow(
			&mut pages,
			&["/p/1", "/p/2", "/p/3", "/p/4", "/a", "/b"],
			Path::new(""),
		);

		assert_eq!(found, ["/p/1", "/p/2"]);
		let notes = pages.notes().join("\n");
		assert!(notes.contains("the limit is 3"), "{notes}");
	}

	#[test]
	fn pages_asked_for_are_always_checked() {
		let asked = urls(&["/", "/p/1", "/p/2", "/p/3", "/p/4", "/admin"]);
		let mut pages = Pages::new(&asked, crawl(&["/admin"], 1)).unwrap();
		assert_eq!(std::iter::from_fn(|| pages.next()).count(), asked.len());
	}

	#[test]
	fn pages_asked_for_count_for_their_route() {
		let mut pages = Pages::new(&urls(&["/p/1", "/p/2"]), crawl(&[], 100)).unwrap();
		let mut checked = Vec::new();

		while let Some(url) = pages.next() {
			pages.add_links(&url, &urls(&["/p/3", "/p/4"]), Path::new(""));
			checked.push(path_of(&url));
		}

		assert_eq!(checked, ["/p/1", "/p/2", "/p/3"]);
		let notes = pages.notes().join("\n");
		assert!(
			notes.contains("1 more like /p/4 not checked: 3 of"),
			"{notes}"
		);
	}

	#[test]
	fn without_crawling_no_link_is_followed() {
		let mut pages = Pages::new(&urls(&["/", "/"]), None).unwrap();
		assert!(follow(&mut pages, &["/a"], Path::new("")).is_empty());
		assert!(pages.notes().is_empty());
	}

	#[test]
	fn rejects_pages_that_would_overwrite_each_other() {
		assert!(Pages::new(&urls(&["/a", "/a/"]), None).is_err());
		assert!(Pages::new(&["http://a/".into(), "http://b/x".into()], crawl(&[], 9)).is_err());
		assert!(Pages::new(&["localhost:8000".into()], None).is_err());
	}

	#[test]
	fn routes() {
		let route = |path: &str| route(&Url::parse(&format!("{SITE}{path}")).unwrap());

		assert_eq!(route("/p/12/"), route("/p/13"));
		assert_eq!(route("/p/12-blue-shirt"), route("/p/ball-13"));
		assert_eq!(
			route("/u/3f2b8c1e-5a6d-4e7f-8a9b-0c1d2e3f4a5b"),
			route("/u/9")
		);
		assert_eq!(route("/b?a=1&c=2"), route("/b?c=5&a=3"));
		assert_eq!(route("/#/p/1"), route("/#/p/2"));
		assert_eq!(route("/#/b?page=1"), route("/#/b?page=2"));
		assert!(route("/#/b?page=1").is_some());
		assert_eq!(route("/p/1#reviews"), route("/p/2"));
		assert_ne!(route("/p/1"), route("/p/1/edit"));
		assert_ne!(route("/p/1"), route("/q/1"));

		for own in ["/", "/about", "/decade", "/html5", "/#/login", "/a#b-1"] {
			assert_eq!(route(own), None, "{own}");
		}
	}

	#[test]
	fn skip_paths() {
		let matches =
			|skip: &str, path: &str| matches(skip, &Url::parse(&format!("{SITE}{path}")).unwrap());

		assert!(matches("/admin/", "/admin"));
		assert!(matches("/admin", "/admin/users/"));
		assert!(!matches("/admin", "/administrator"));
		assert!(matches("/p/*/delete", "/p/3/delete/"));
		assert!(!matches("/p/*/delete", "/p/3"));
		assert!(matches("/", "/"));
		assert!(!matches("/", "/a"));
		assert!(!matches("/", "/#/a"));
		assert!(matches("/#/logout", "/#/logout"));
		assert!(matches("/#/logout", "/#/logout?next=/"));
		assert!(matches("/logout", "/logout?next=/"));
		assert!(matches("/#/admin", "/#/admin/users"));
		assert!(matches("/#!/admin", "/#!/admin/users"));
		assert!(!matches("/#/logout", "/#/login"));
		assert!(matches("/app", "/app/#/a"));
	}
}
