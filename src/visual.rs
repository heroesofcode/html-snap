use std::fs;
use std::path::Path;

use image::Rgba;
use image::RgbaImage;

use crate::Result;
use crate::UpdateMode;
use crate::VisualSettings;
use crate::dom::pending_path;
use crate::error::IoContext;
use crate::settings::Context;

pub(crate) const PNG_EXT: &str = "png";
pub(crate) const DIFF_SUFFIX: &str = "diff.png";

/// Result of comparing two images.
#[derive(Debug, Clone)]
pub struct VisualDiff {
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
}

impl VisualDiff {
	pub fn ratio(&self) -> f64 {
		let total = u64::from(self.width) * u64::from(self.height);
		if total == 0 {
			0.0
		} else {
			self.diff_pixels as f64 / total as f64
		}
	}

	/// Fails on any size change, whatever the ratio.
	pub fn passes(&self, settings: &VisualSettings) -> bool {
		!self.size_mismatch && self.ratio() <= settings.max_diff_ratio
	}
}

const CHANGED: Rgba<u8> = Rgba([255, 0, 0, 255]);
const OUT_OF_BOUNDS: Rgba<u8> = Rgba([255, 140, 0, 255]);
const OUTSIDE_BOTH: Rgba<u8> = Rgba([0, 0, 0, 0]);

/// Compares two images pixel by pixel. When the sizes differ, they are compared
/// on a canvas as large as both, aligned top-left.
pub fn compare_images(old: &RgbaImage, new: &RgbaImage, channel_tolerance: u8) -> VisualDiff {
	let w = old.width().max(new.width());
	let h = old.height().max(new.height());
	let mut diff = RgbaImage::new(w, h);
	let mut count = 0;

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

/// Backs [`assert_visual_snapshot!`](crate::assert_visual_snapshot). Panics on mismatch.
#[track_caller]
pub fn assert_visual(ctx: Context, png: &[u8], settings: &VisualSettings) {
	let dir = settings
		.snapshot_dir
		.clone()
		.unwrap_or_else(|| ctx.default_snapshot_dir());
	let base = dir.join(ctx.snapshot_name());
	let mode = settings.update_mode.unwrap_or_else(UpdateMode::from_env);
	match check(&base, png, settings, mode) {
		Ok(()) => {}
		Err(msg) => panic!("{msg}"),
	}
}

pub(crate) fn check(
	base: &Path,
	png: &[u8],
	settings: &VisualSettings,
	mode: UpdateMode,
) -> Result<(), String> {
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

	if mode == UpdateMode::New {
		write_png(&pending, png).map_err(|e| e.to_string())?;
		msg.push_str(&format!("\nWrote {}", pending.display()));
		if let Some(img) = diff.as_ref().map(|d| &d.diff_image) {
			img.save(&diff_path).map_err(|e| e.to_string())?;
			msg.push_str(&format!("\nDiff image: {}", diff_path.display()));
		}
		msg.push_str("\nRun `cargo html-snap review` to accept or reject it.");
	}
	Err(msg)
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
		assert!(!d.passes(&VisualSettings::default()));
		assert!(d.passes(&VisualSettings::new().max_diff_ratio(0.01)));
	}

	#[test]
	fn size_mismatch_fails_with_diff_image() {
		let d = compare_images(&solid(2, 2, [0; 4]), &solid(3, 2, [0; 4]), 255);
		assert!(d.size_mismatch);
		assert!(!d.passes(&VisualSettings::new().max_diff_ratio(1.0)));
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
		.unwrap_err();
		assert!(err.contains("4x4 -> 6x4"), "{err}");
		let diff = image::open(dir.path().join("mod__resized.diff.png")).unwrap();
		assert_eq!((diff.width(), diff.height()), (6, 4));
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

		check(&base, &blue, &settings, UpdateMode::New).unwrap_err();
		assert!(dir.path().join("mod__shot.png.new").exists());
		assert!(dir.path().join("mod__shot.diff.png").exists());

		// Back to matching: pending files are cleaned up.
		check(&base, &red, &settings, UpdateMode::No).unwrap();
		assert!(!dir.path().join("mod__shot.png.new").exists());
		assert!(!dir.path().join("mod__shot.diff.png").exists());
	}
}
