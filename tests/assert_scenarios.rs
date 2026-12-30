//! The scenarios of `html-snap.toml`, checked from `cargo test`. Needs a
//! Chromium-based browser. Run with `mise test-browser`.

use html_snap::Device;
use html_snap::UpdateMode;
use html_snap::project::check_scenarios;

#[test]
#[ignore = "needs a browser"]
fn checks_the_scenarios_of_the_project() {
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	let snapshots = root.join("tests/snapshots");
	let page = |text: &str| {
		std::fs::create_dir_all(root.join("site")).unwrap();
		std::fs::write(
			root.join("site/form.html"),
			format!("<button onclick=\"out.textContent = '{text}'\">Send</button><p id=out></p>"),
		)
		.unwrap();
	};

	let check = |mode| {
		check_scenarios(root, &snapshots, &[Device::Desktop], mode)
			.unwrap()
			.into_iter()
			.map(|(name, check)| (name, check.passed()))
			.collect::<Vec<_>>()
	};

	let none = check_scenarios(root, &snapshots, &[Device::Desktop], UpdateMode::No);
	assert!(none.unwrap_err().to_string().contains("no [[scenario]]"));

	std::fs::write(
		root.join("html-snap.toml"),
		"[[scenario]]\nname = 'sent'\npage = '/site/form.html'\nsteps = [{ click = 'button' }]\n",
	)
	.unwrap();
	page("Sent");

	assert_eq!(check(UpdateMode::Always), [("sent".to_string(), true)]);
	let snap = html_snap::scenario_snapshot_dir("sent", &snapshots).join("page.snap");
	assert!(std::fs::read_to_string(snap).unwrap().contains("Sent"));
	assert_eq!(check(UpdateMode::No), [("sent".to_string(), true)]);

	page("Failed");
	assert_eq!(check(UpdateMode::No), [("sent".to_string(), false)]);
}

#[test]
#[ignore = "needs a browser"]
fn a_scenario_can_have_its_own_date() {
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	let snapshots = root.join("tests/snapshots");
	std::fs::write(
		root.join("page.html"),
		"<p id=out></p><script>out.textContent = new Date().toISOString()</script>",
	)
	.unwrap();
	std::fs::write(
		root.join("html-snap.toml"),
		"date = '2026-06-10T12:00:00Z'\n\
		 [[scenario]]\nname = 'christmas'\npage = '/page.html'\ndate = '2026-12-25'\nsteps = []\n\
		 [[scenario]]\nname = 'usual'\npage = '/page.html'\nsteps = []\n",
	)
	.unwrap();

	check_scenarios(root, &snapshots, &[Device::Desktop], UpdateMode::Always).unwrap();

	for (name, date) in [("christmas", "2026-12-25T00"), ("usual", "2026-06-10T12")] {
		let snap = html_snap::scenario_snapshot_dir(name, &snapshots).join("page.snap");
		let text = std::fs::read_to_string(snap).unwrap();
		assert!(text.contains(date), "{name}: {text}");
	}
}
