use std::fs;
use std::path::Path;
use std::path::PathBuf;

use image::Rgba;
use image::RgbaImage;

use crate::Result;
use crate::error::IoContext;
use crate::settings::UpdateMode;
use crate::settings::VisualSettings;

pub(crate) const PNG_EXT: &str = "png";
pub(crate) const DIFF_SUFFIX: &str = "diff.png";

/// Result of comparing two images.
#[derive(Debug, Clone)]
pub(crate) struct VisualDiff {
	/// Size of the comparison canvas: the larger of the two images in each dimension.
	pub width: u32,
	pub height: u32,
	/// Pixels whose difference exceeds the tolerance, plus pixels that exist
	/// in only one of the images.
	pub diff_pixels: u64,
	/// The old image faded, with differing pixels in red, pixels present in
	/// only one image in orange, and the area outside both transparent.
	pub diff_image: RgbaImage,
	pub size_mismatch: bool,
	/// Smallest rectangle holding every differing pixel; `None` if there are none.
	pub bounds: Option<Bounds>,
}

/// A rectangle on the comparison canvas, corners included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Bounds {
	pub x0: u32,
	pub y0: u32,
	pub x1: u32,
	pub y1: u32,
}

impl Bounds {
	fn include(bounds: &mut Option<Self>, x: u32, y: u32) {
		*bounds = Some(match *bounds {
			None => Self {
				x0: x,
				y0: y,
				x1: x,
				y1: y,
			},
			Some(b) => Self {
				x0: b.x0.min(x),
				y0: b.y0.min(y),
				x1: b.x1.max(x),
				y1: b.y1.max(y),
			},
		});
	}
}

impl VisualDiff {
	pub(crate) fn ratio(&self) -> f64 {
		let total = u64::from(self.width) * u64::from(self.height);

		if total == 0 {
			0.0
		} else {
			self.diff_pixels as f64 / total as f64
		}
	}

	/// Fails on any size change, whatever the ratio.
	pub(crate) fn passes(&self, settings: &VisualSettings) -> bool {
		!self.size_mismatch && self.ratio() <= settings.max_diff_ratio
	}
}

const CHANGED: Rgba<u8> = Rgba([255, 0, 0, 255]);
const OUT_OF_BOUNDS: Rgba<u8> = Rgba([255, 140, 0, 255]);
const OUTSIDE_BOTH: Rgba<u8> = Rgba([0, 0, 0, 0]);

/// Compares two images pixel by pixel. When the sizes differ, they are compared
/// on a canvas as large as both, aligned top-left.
pub(crate) fn compare_images(
	old: &RgbaImage,
	new: &RgbaImage,
	channel_tolerance: u8,
) -> VisualDiff {
	let w = old.width().max(new.width());
	let h = old.height().max(new.height());
	let mut diff = RgbaImage::new(w, h);
	let mut count = 0;
	let mut bounds = None;

	for y in 0..h {
		for x in 0..w {
			let a = pixel_at(old, x, y);
			let b = pixel_at(new, x, y);
			let pixel = match (a, b) {
				(Some(a), Some(b)) => {
					let differs = a
						.0
						.iter()
						.zip(b.0.iter())
						.any(|(p, q)| p.abs_diff(*q) > channel_tolerance);
					if differs { CHANGED } else { faded(a) }
				}
				(Some(_), None) | (None, Some(_)) => OUT_OF_BOUNDS,
				// Corner outside both images: nothing to compare.
				(None, None) => OUTSIDE_BOTH,
			};

			if pixel == CHANGED || pixel == OUT_OF_BOUNDS {
				count += 1;
				Bounds::include(&mut bounds, x, y);
			}

			diff.put_pixel(x, y, pixel);
		}
	}

	VisualDiff {
		width: w,
		height: h,
		diff_pixels: count,
		diff_image: diff,
		size_mismatch: old.dimensions() != new.dimensions(),
		bounds,
	}
}

fn pixel_at(img: &RgbaImage, x: u32, y: u32) -> Option<&Rgba<u8>> {
	(x < img.width() && y < img.height()).then(|| img.get_pixel(x, y))
}

fn faded(p: &Rgba<u8>) -> Rgba<u8> {
	let gray = (u16::from(p[0]) + u16::from(p[1]) + u16::from(p[2])) / 3;
	let v = (200 + gray / 5) as u8;

	Rgba([v, v, v, 255])
}

/// Why a screenshot did not match.
#[derive(Debug)]
pub(crate) struct Mismatch {
	pub message: String,
	/// The `.diff.png`, if this comparison wrote one.
	pub diff_image: Option<PathBuf>,
	/// Whether there is no stored screenshot. Not set for errors.
	pub is_new: bool,
}

impl From<String> for Mismatch {
	fn from(message: String) -> Self {
		Self {
			message,
			diff_image: None,
			is_new: false,
		}
	}
}

pub(crate) fn check(
	base: &Path,
	png: &[u8],
	settings: &VisualSettings,
	mode: UpdateMode,
) -> Result<(), Mismatch> {
	let path = with_suffix(base, PNG_EXT);
	let pending = pending_path(&path);
	let diff_path = with_suffix(base, DIFF_SUFFIX);

	let new = image::load_from_memory(png)
		.map_err(|e| format!("html-snap: invalid PNG: {e}"))?
		.to_rgba8();

	let old = path
		.exists()
		.then(|| image::open(&path).map(|i| i.to_rgba8()))
		.transpose()
		.map_err(|e| format!("html-snap: could not read {}: {e}", path.display()))?;

	let diff = old
		.as_ref()
		.map(|old| compare_images(old, &new, settings.channel_tolerance));

	if diff.as_ref().is_some_and(|d| d.passes(settings)) {
		cleanup(&pending, &diff_path);

		return Ok(());
	}

	if mode == UpdateMode::Always {
		write_png(&path, png).map_err(|e| e.to_string())?;
		cleanup(&pending, &diff_path);
		eprintln!("html-snap: updated {}", path.display());

		return Ok(());
	}

	let mut msg = match &diff {
		None => format!("html-snap: new visual snapshot: {}", path.display()),
		Some(d) if d.size_mismatch => format!(
			"html-snap: visual snapshot size changed: {} ({}x{} -> {}x{})",
			path.display(),
			old.as_ref().map_or(0, |o| o.width()),
			old.as_ref().map_or(0, |o| o.height()),
			new.width(),
			new.height(),
		),
		Some(d) => format!(
			"html-snap: visual snapshot mismatch: {}\n{} pixels differ ({:.3}%, allowed {:.3}%)",
			path.display(),
			d.diff_pixels,
			d.ratio() * 100.0,
			settings.max_diff_ratio * 100.0,
		),
	};

	if let Some(b) = diff.as_ref().and_then(|d| d.bounds) {
		msg.push_str(&format!(
			"\nChanged region: x {}..{}, y {}..{} ({}x{} px)",
			b.x0,
			b.x1,
			b.y0,
			b.y1,
			b.x1 - b.x0 + 1,
			b.y1 - b.y0 + 1,
		));
	}

	if mode == UpdateMode::New {
		write_png(&pending, png).map_err(|e| e.to_string())?;
		msg.push_str(&format!("\nWrote {}", pending.display()));
	}

	let mut diff_image = None;

	// Written even when nothing else is (on CI), to see what broke: it is not
	// a snapshot, so it changes nothing that gets accepted.
	if let (Some(old), Some(diff)) = (&old, &diff) {
		crate::panel::render(old, &new, diff)
			.save(&diff_path)
			.map_err(|e| e.to_string())?;
		msg.push_str(&format!("\nDiff image: {}", diff_path.display()));
		diff_image = Some(diff_path);
	}

	if mode == UpdateMode::New {
		msg.push_str(&crate::review::hint());
	}

	Err(Mismatch {
		message: msg,
		diff_image,
		is_new: old.is_none(),
	})
}

/// `x.png` -> `x.png.new`.
pub(crate) fn pending_path(path: &Path) -> PathBuf {
	let mut s = path.as_os_str().to_owned();
	s.push(".new");

	PathBuf::from(s)
}

/// `base` + `.` + `suffix`, without treating dots in the name as an extension.
pub(crate) fn with_suffix(base: &Path, suffix: &str) -> std::path::PathBuf {
	let mut s = base.as_os_str().to_owned();
	s.push(".");
	s.push(suffix);

	s.into()
}

fn write_png(path: &Path, png: &[u8]) -> Result<()> {
	if let Some(dir) = path.parent() {
		fs::create_dir_all(dir).at(dir)?;
	}

	fs::write(path, png).at(path)
}

fn cleanup(pending: &Path, diff: &Path) {
	let _ = fs::remove_file(pending);
	let _ = fs::remove_file(diff);
}

#[cfg(test)]
mod tests {
	use std::io::Cursor;

	use super::*;

	fn solid(w: u32, h: u32, color: [u8; 4]) -> RgbaImage {
		RgbaImage::from_pixel(w, h, Rgba(color))
	}

	fn encode(img: &RgbaImage) -> Vec<u8> {
		let mut buf = Cursor::new(Vec::new());
		img.write_to(&mut buf, image::ImageFormat::Png).unwrap();

		buf.into_inner()
	}

	#[test]
	fn identical_images_pass() {
		let a = solid(4, 4, [10, 20, 30, 255]);
		let d = compare_images(&a, &a, 0);
		assert_eq!(d.diff_pixels, 0);
		assert_eq!(d.bounds, None);
		assert!(d.passes(&VisualSettings::default()));
	}

	#[test]
	fn tolerance_and_ratio() {
		let a = solid(10, 10, [100, 100, 100, 255]);
		let mut b = a.clone();
		b.put_pixel(0, 0, Rgba([105, 100, 100, 255])); // within tolerance
		b.put_pixel(1, 0, Rgba([200, 100, 100, 255])); // outside
		let d = compare_images(&a, &b, 8);
		assert_eq!(d.diff_pixels, 1);
		assert_eq!(
			d.bounds,
			Some(Bounds {
				x0: 1,
				y0: 0,
				x1: 1,
				y1: 0
			})
		);
		assert!(!d.passes(&VisualSettings::default()));

		let lenient = VisualSettings {
			max_diff_ratio: 0.01,
			..VisualSettings::default()
		};

		assert!(d.passes(&lenient));
	}

	#[test]
	fn size_mismatch_fails_with_diff_image() {
		let d = compare_images(&solid(2, 2, [0; 4]), &solid(3, 2, [0; 4]), 255);
		assert!(d.size_mismatch);

		let anything = VisualSettings {
			max_diff_ratio: 1.0,
			..VisualSettings::default()
		};

		assert!(!d.passes(&anything));
		// Canvas covers both images; the extra column is out of bounds.
		assert_eq!(d.diff_image.dimensions(), (3, 2));
		assert_eq!(d.diff_pixels, 2);
		assert_eq!(*d.diff_image.get_pixel(2, 0), OUT_OF_BOUNDS);
		assert_ne!(*d.diff_image.get_pixel(0, 0), OUT_OF_BOUNDS);
	}

	#[test]
	fn corner_outside_both_images_is_not_a_diff() {
		// 3x1 vs 1x3: canvas is 3x3, only the cross shape exists in one image.
		let d = compare_images(&solid(3, 1, [0; 4]), &solid(1, 3, [0; 4]), 0);
		assert_eq!(d.diff_image.dimensions(), (3, 3));
		// (1,0) (2,0) only in old; (0,1) (0,2) only in new; (0,0) equal.
		assert_eq!(d.diff_pixels, 4);
		assert_eq!(*d.diff_image.get_pixel(2, 2), OUTSIDE_BOTH);
		assert_eq!(*d.diff_image.get_pixel(1, 1), OUTSIDE_BOTH);
	}

	#[test]
	fn size_change_writes_diff_image() {
		let dir = tempfile::tempdir().unwrap();
		let base = dir.path().join("mod__resized");
		let settings = VisualSettings::default();
		check(
			&base,
			&encode(&solid(4, 4, [0, 0, 0, 255])),
			&settings,
			UpdateMode::Always,
		)
		.unwrap();

		let err = check(
			&base,
			&encode(&solid(6, 4, [0, 0, 0, 255])),
			&settings,
			UpdateMode::New,
		)
		.unwrap_err()
		.message;
		assert!(err.contains("4x4 -> 6x4"), "{err}");

		// Reference, failure and difference side by side, each 6 wide.
		let diff = image::open(dir.path().join("mod__resized.diff.png")).unwrap();
		assert_eq!((diff.width(), diff.height()), (3 * 6 + 4 * 8, 30 + 4 + 8));
		assert!(err.contains("Changed region: x 4..5, y 0..3"), "{err}");
	}

	#[test]
	fn writes_pending_and_diff() {
		let dir = tempfile::tempdir().unwrap();
		let base = dir.path().join("mod__shot");
		let settings = VisualSettings::default();
		let red = encode(&solid(4, 4, [255, 0, 0, 255]));
		let blue = encode(&solid(4, 4, [0, 0, 255, 255]));

		check(&base, &red, &settings, UpdateMode::Always).unwrap();
		assert!(dir.path().join("mod__shot.png").exists());
		check(&base, &red, &settings, UpdateMode::No).unwrap();

		// On CI: only the diff image is written.
		let err = check(&base, &blue, &settings, UpdateMode::No)
			.unwrap_err()
			.message;
		assert!(err.contains("Diff image:"), "{err}");
		assert!(!dir.path().join("mod__shot.png.new").exists());
		assert!(dir.path().join("mod__shot.diff.png").exists());

		check(&base, &blue, &settings, UpdateMode::New).unwrap_err();
		assert!(dir.path().join("mod__shot.png.new").exists());
		assert!(dir.path().join("mod__shot.diff.png").exists());

		// Back to matching: pending files are cleaned up.
		check(&base, &red, &settings, UpdateMode::No).unwrap();
		assert!(!dir.path().join("mod__shot.png.new").exists());
		assert!(!dir.path().join("mod__shot.diff.png").exists());
	}
}
