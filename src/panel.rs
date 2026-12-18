//! The failure image written as `<device>.diff.png`: the stored screenshot,
//! the new one and the changed pixels side by side, each with a title, and a
//! box around the changed region in all three.

use image::Rgba;
use image::RgbaImage;

use crate::visual::Bounds;
use crate::visual::VisualDiff;

const BACKGROUND: Rgba<u8> = Rgba([245, 245, 245, 255]);
const TEXT: Rgba<u8> = Rgba([40, 40, 40, 255]);
const BOX: Rgba<u8> = Rgba([0, 110, 255, 255]);

/// `Reference | Failure | Difference`, aligned top-left like the comparison.
pub(crate) fn render(old: &RgbaImage, new: &RgbaImage, diff: &VisualDiff) -> RgbaImage {
	let (w, h) = (diff.width, diff.height);
	// Titles and spacing grow with the screenshot so they stay readable.
	let scale = (w / 256).clamp(2, 6);
	let pad = scale * 4;
	let header = GLYPH_H * scale + 2 * pad;

	let mut panel = RgbaImage::from_pixel(3 * w + 4 * pad, header + h + pad, BACKGROUND);

	let columns = [
		(format!("REFERENCE {}X{}", old.width(), old.height()), old),
		(format!("FAILURE {}X{}", new.width(), new.height()), new),
		("DIFFERENCE".to_string(), &diff.diff_image),
	];

	for (i, (title, img)) in columns.into_iter().enumerate() {
		let x = pad + i as u32 * (w + pad);
		draw_text(&mut panel, &title, x, pad, scale, x + w);
		image::imageops::overlay(&mut panel, img, i64::from(x), i64::from(header));

		if let Some(bounds) = diff.bounds {
			draw_box(&mut panel, bounds, x, header, w, h, scale);
		}
	}

	panel
}

/// Outline around `bounds`, a little outside it so the changed pixels stay
/// visible, clipped to the column.
fn draw_box(panel: &mut RgbaImage, b: Bounds, ox: u32, oy: u32, w: u32, h: u32, scale: u32) {
	let t = (scale * 2 / 3).max(2);
	let margin = t + 2;
	let x0 = b.x0.saturating_sub(margin);
	let y0 = b.y0.saturating_sub(margin);
	let x1 = (b.x1 + margin).min(w - 1);
	let y1 = (b.y1 + margin).min(h - 1);

	for y in y0..=y1 {
		for x in x0..=x1 {
			let edge = x < x0 + t || x + t > x1 || y < y0 + t || y + t > y1;

			if edge {
				panel.put_pixel(ox + x, oy + y, BOX);
			}
		}
	}
}

/// Draws `text` in the built-in 5x7 font, scaled, stopping at `max_x`.
fn draw_text(panel: &mut RgbaImage, text: &str, x: u32, y: u32, scale: u32, max_x: u32) {
	let mut cx = x;

	for c in text.chars() {
		if let Some(rows) = glyph(c) {
			for (row, bits) in rows.iter().enumerate() {
				for col in 0..GLYPH_W {
					if bits & (1 << (GLYPH_W - 1 - col)) == 0 {
						continue;
					}

					for dy in 0..scale {
						for dx in 0..scale {
							let px = cx + col * scale + dx;
							let py = y + row as u32 * scale + dy;

							if px < max_x.min(panel.width()) && py < panel.height() {
								panel.put_pixel(px, py, TEXT);
							}
						}
					}
				}
			}
		}

		cx += (GLYPH_W + 1) * scale;
	}
}

const GLYPH_W: u32 = 5;
const GLYPH_H: u32 = 7;

/// Rows of a 5x7 glyph, high bit on the left. Only the characters the titles use.
fn glyph(c: char) -> Option<[u8; 7]> {
	Some(match c {
		'A' => [
			0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
		],
		'C' => [
			0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
		],
		'D' => [
			0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110,
		],
		'E' => [
			0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
		],
		'F' => [
			0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
		],
		'I' => [
			0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
		],
		'L' => [
			0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
		],
		'N' => [
			0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
		],
		'R' => [
			0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
		],
		'U' => [
			0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
		],
		'X' => [
			0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
		],
		'0' => [
			0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
		],
		'1' => [
			0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
		],
		'2' => [
			0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111,
		],
		'3' => [
			0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
		],
		'4' => [
			0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
		],
		'5' => [
			0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
		],
		'6' => [
			0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
		],
		'7' => [
			0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
		],
		'8' => [
			0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
		],
		'9' => [
			0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
		],
		_ => return None,
	})
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::visual::compare_images;

	#[test]
	fn three_columns_with_box_around_the_change() {
		let old = RgbaImage::from_pixel(40, 30, Rgba([255, 255, 255, 255]));
		let mut new = old.clone();
		new.put_pixel(20, 15, Rgba([0, 0, 0, 255]));

		let diff = compare_images(&old, &new, 0);
		let panel = render(&old, &new, &diff);

		let (scale, pad) = (2, 8);
		let header = GLYPH_H * scale + 2 * pad;
		assert_eq!(panel.dimensions(), (3 * 40 + 4 * pad, header + 30 + pad));

		// The new image sits in the middle column, with its change.
		let mid = pad + 40 + pad;
		assert_eq!(
			*panel.get_pixel(mid + 20, header + 15),
			Rgba([0, 0, 0, 255])
		);
		// Box drawn around the change in every column, not over it.
		for i in 0..3 {
			let x = pad + i * (40 + pad);
			assert_eq!(*panel.get_pixel(x + 20 - 3, header + 15), BOX);
			assert_ne!(*panel.get_pixel(x + 20, header + 15), BOX);
		}
	}

	#[test]
	fn no_box_without_changes_and_text_is_drawn() {
		let img = RgbaImage::from_pixel(600, 10, Rgba([255, 255, 255, 255]));
		let diff = compare_images(&img, &img, 0);
		let panel = render(&img, &img, &diff);

		assert!(!panel.pixels().any(|p| *p == BOX));
		assert!(panel.pixels().any(|p| *p == TEXT));
	}
}
