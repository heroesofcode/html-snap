use std::collections::HashSet;
use std::fmt::Write;

use ego_tree::NodeId;
use ego_tree::NodeRef;
use scraper::Html;
use scraper::Node;
use scraper::Selector;

use crate::Error;
use crate::Result;
use crate::Settings;

const VOID_ELEMENTS: &[&str] = &[
	"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
	"wbr",
];

/// Elements whose text is kept verbatim.
const RAW_TEXT_ELEMENTS: &[&str] = &["pre", "textarea", "script", "style"];

const INDENT: &str = "  ";

/// Parses `html` and prints it in a canonical form:
///
/// - one element per line, indented by depth;
/// - attributes sorted by name, `class` tokens sorted;
/// - whitespace in text collapsed (except inside `pre`, `textarea`, `script`, `style`);
/// - comments dropped unless [`Settings::keep_comments`];
/// - the removals and redactions in `settings` applied.
///
/// Full documents (starting with `<!doctype` or `<html`) are parsed as documents,
/// anything else as a fragment.
pub fn normalize_html(html: &str, settings: &Settings) -> Result<String> {
	let trimmed = html.trim_start().to_ascii_lowercase();
	let is_document = trimmed.starts_with("<!doctype") || trimmed.starts_with("<html");

	let doc = if is_document {
		Html::parse_document(html)
	} else {
		Html::parse_fragment(html)
	};

	let removed = select_ids(&doc, &settings.remove_selectors)?;
	let redacted = select_ids(&doc, &settings.redact_selectors)?;
	let printer = Printer {
		settings,
		removed,
		redacted,
	};

	let mut out = String::new();
	if is_document {
		for child in doc.tree.root().children() {
			printer.node(&mut out, child, 0, false);
		}
	} else {
		// Fragments are wrapped in a synthetic <html>; print only its content.
		for child in doc.root_element().children() {
			printer.node(&mut out, child, 0, false);
		}
	}
	Ok(out)
}

fn select_ids(doc: &Html, selectors: &[String]) -> Result<HashSet<NodeId>> {
	let mut ids = HashSet::new();
	for s in selectors {
		let selector = Selector::parse(s).map_err(|_| Error::Selector(s.clone()))?;
		ids.extend(doc.select(&selector).map(|el| el.id()));
	}
	Ok(ids)
}

struct Printer<'a> {
	settings: &'a Settings,
	removed: HashSet<NodeId>,
	redacted: HashSet<NodeId>,
}

impl Printer<'_> {
	fn node(&self, out: &mut String, node: NodeRef<'_, Node>, depth: usize, raw: bool) {
		match node.value() {
			Node::Doctype(doctype) => {
				let _ = writeln!(out, "<!DOCTYPE {}>", doctype.name());
			}
			Node::Comment(comment) => {
				if self.settings.keep_comments {
					let _ = writeln!(out, "{}<!--{}-->", INDENT.repeat(depth), comment.trim());
				}
			}
			Node::Text(text) => {
				if raw {
					out.push_str(&self.redact_text(text));
					return;
				}
				let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
				if !collapsed.is_empty() {
					let _ = writeln!(
						out,
						"{}{}",
						INDENT.repeat(depth),
						self.redact_text(&collapsed)
					);
				}
			}
			Node::Element(el) => {
				if self.removed.contains(&node.id()) {
					return;
				}
				let name = el.name();
				let pad = INDENT.repeat(depth);
				let open = format!("<{name}{}>", self.attributes(el));

				if VOID_ELEMENTS.contains(&name) {
					let _ = writeln!(out, "{pad}{open}");
					return;
				}
				if self.redacted.contains(&node.id()) {
					let _ = writeln!(out, "{pad}{open}[redacted]</{name}>");
					return;
				}
				if RAW_TEXT_ELEMENTS.contains(&name) {
					let mut inner = String::new();
					for child in node.children() {
						self.node(&mut inner, child, 0, true);
					}
					let _ = writeln!(out, "{pad}{open}{inner}</{name}>");
					return;
				}

				let mut inner = String::new();
				for child in node.children() {
					self.node(&mut inner, child, depth + 1, false);
				}
				if inner.is_empty() {
					let _ = writeln!(out, "{pad}{open}</{name}>");
				} else if inner.lines().count() == 1 && !inner.trim_start().starts_with('<') {
					// Short text-only element: keep on one line.
					let _ = writeln!(out, "{pad}{open}{}</{name}>", inner.trim());
				} else {
					let _ = write!(out, "{pad}{open}\n{inner}{pad}</{name}>\n");
				}
			}
			Node::Document | Node::Fragment | Node::ProcessingInstruction(_) => {
				for child in node.children() {
					self.node(out, child, depth, raw);
				}
			}
		}
	}

	fn attributes(&self, el: &scraper::node::Element) -> String {
		let mut attrs: Vec<(&str, String)> = el
			.attrs()
			.filter(|(name, _)| !self.is_ignored(name))
			.map(|(name, value)| {
				let value = if name == "class" {
					let mut classes: Vec<_> = value.split_whitespace().collect();
					classes.sort_unstable();
					classes.join(" ")
				} else {
					value.to_string()
				};
				(name, self.redact_attr(&value))
			})
			.collect();
		attrs.sort_by(|a, b| a.0.cmp(b.0));

		let mut out = String::new();
		for (name, value) in attrs {
			if value.is_empty() {
				let _ = write!(out, " {name}");
			} else {
				let _ = write!(out, " {name}=\"{}\"", value.replace('"', "&quot;"));
			}
		}
		out
	}

	fn is_ignored(&self, name: &str) -> bool {
		self
			.settings
			.ignore_attributes
			.iter()
			.any(|pattern| match pattern.strip_suffix('*') {
				Some(prefix) => name.starts_with(prefix),
				None => name == pattern,
			})
	}

	fn redact_attr(&self, value: &str) -> String {
		apply(&self.settings.attribute_redactions, value)
	}

	fn redact_text(&self, value: &str) -> String {
		apply(&self.settings.text_redactions, value)
	}
}

fn apply(redactions: &[(regex::Regex, String)], value: &str) -> String {
	let mut value = value.to_string();
	for (re, replacement) in redactions {
		value = re.replace_all(&value, replacement.as_str()).into_owned();
	}
	value
}

#[cfg(test)]
mod tests {
	use super::*;

	fn norm(html: &str) -> String {
		normalize_html(html, &Settings::default()).unwrap()
	}

	#[test]
	fn pretty_prints_and_sorts_attributes() {
		let out = norm(r#"<div id="a" class="z  b"><p>Hi   there</p><br></div>"#);
		assert_eq!(
			out,
			"<div class=\"b z\" id=\"a\">\n  <p>Hi there</p>\n  <br>\n</div>\n"
		);
	}

	#[test]
	fn same_markup_different_formatting_is_equal() {
		let a = norm("<ul><li>One</li><li>Two</li></ul>");
		let b = norm("<ul>\n    <li>  One </li>\n\n  <li>Two</li>\n</ul>");
		assert_eq!(a, b);
	}

	#[test]
	fn drops_comments_by_default() {
		assert_eq!(norm("<p><!-- x -->a</p>"), "<p>a</p>\n");
	}

	#[test]
	fn keeps_pre_verbatim() {
		assert_eq!(norm("<pre>  a\n  b</pre>"), "<pre>  a\n  b</pre>\n");
	}

	#[test]
	fn documents_keep_doctype() {
		let out = norm("<!doctype html><html><head><title>T</title></head><body></body></html>");
		assert!(out.starts_with("<!DOCTYPE html>\n<html>\n  <head>\n    <title>T</title>"));
	}

	#[test]
	fn applies_settings() {
		let settings = Settings::new()
			.ignore_attribute("nonce")
			.ignore_attribute("data-v-*")
			.remove(".ad")
			.redact("time")
			.redact_attribute_values(r"css-[a-z0-9]+", "css-[hash]")
			.redact_text(r"\d{4}-\d{2}-\d{2}", "[date]");
		let out = normalize_html(
			r#"<main data-v-123 nonce="abc"><div class="ad">buy</div>
               <span class="css-9f8e7d">on 2026-01-02</span><time>now</time></main>"#,
			&settings,
		)
		.unwrap();
		assert_eq!(
			out,
			"<main>\n  <span class=\"css-[hash]\">on [date]</span>\n  <time>[redacted]</time>\n</main>\n"
		);
	}

	#[test]
	fn invalid_selector_is_an_error() {
		let settings = Settings::new().remove("[[[");
		assert!(matches!(
			normalize_html("<p></p>", &settings),
			Err(Error::Selector(_))
		));
	}
}
