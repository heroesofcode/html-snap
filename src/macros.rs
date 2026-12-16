/// Asserts that HTML matches a stored DOM snapshot.
///
/// ```no_run
/// # use html_snap::{assert_html_snapshot, Settings};
/// let html = "<p>Hello</p>";
/// // Name taken from the test function:
/// assert_html_snapshot!(html);
/// // Explicit name:
/// assert_html_snapshot!("greeting", html);
/// // Explicit name and settings:
/// let settings = Settings::new().ignore_attribute("nonce");
/// assert_html_snapshot!("greeting", html, &settings);
/// ```
#[macro_export]
macro_rules! assert_html_snapshot {
	($name:literal, $html:expr, $settings:expr $(,)?) => {
		$crate::_macro_support::assert_html(
			$crate::_html_snap_context!(Some($name)),
			::std::convert::AsRef::<str>::as_ref(&$html),
			$settings,
		)
	};
	($name:literal, $html:expr $(,)?) => {
		$crate::assert_html_snapshot!($name, $html, &$crate::Settings::default())
	};
	($html:expr $(,)?) => {
		$crate::_macro_support::assert_html(
			$crate::_html_snap_context!(None),
			::std::convert::AsRef::<str>::as_ref(&$html),
			&$crate::Settings::default(),
		)
	};
}

/// Asserts that a PNG matches a stored visual snapshot.
///
/// ```no_run
/// # use html_snap::{assert_visual_snapshot, VisualSettings};
/// # let png: Vec<u8> = vec![];
/// assert_visual_snapshot!(png);
/// assert_visual_snapshot!("home", png);
/// let settings = VisualSettings::new().max_diff_ratio(0.001);
/// assert_visual_snapshot!("home", png, &settings);
/// ```
#[macro_export]
macro_rules! assert_visual_snapshot {
	($name:literal, $png:expr, $settings:expr $(,)?) => {
		$crate::_macro_support::assert_visual(
			$crate::_html_snap_context!(Some($name)),
			::std::convert::AsRef::<[u8]>::as_ref(&$png),
			$settings,
		)
	};
	($name:literal, $png:expr $(,)?) => {
		$crate::assert_visual_snapshot!($name, $png, &$crate::VisualSettings::default())
	};
	($png:expr $(,)?) => {
		$crate::_macro_support::assert_visual(
			$crate::_html_snap_context!(None),
			::std::convert::AsRef::<[u8]>::as_ref(&$png),
			&$crate::VisualSettings::default(),
		)
	};
}

#[doc(hidden)]
#[macro_export]
macro_rules! _html_snap_context {
	($name:expr) => {
		$crate::_macro_support::Context {
			manifest_dir: env!("CARGO_MANIFEST_DIR"),
			file: file!(),
			module_path: module_path!(),
			function: $crate::_function_name!(),
			name: $name,
		}
	};
}
