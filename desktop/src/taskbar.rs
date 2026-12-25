//! The window's button in the taskbar: a small number over its icon for the
//! tabs that are waiting, and the flash when another one starts to.
//!
//! Only ever a number. What a session says never leaves the window.

use tauri::{UserAttentionType, WebviewWindow};

/// Show on the taskbar button that `tabs` tabs are waiting (0 takes the number away).
pub fn show_waiting(window: &WebviewWindow, tabs: u32) -> tauri::Result<()> {
    #[cfg(windows)]
    {
        // The size Windows wants for a small icon on this screen.
        let size = (16.0 * window.scale_factor()?).round() as u32;
        let icon = badge(tabs, size).map(|rgba| tauri::image::Image::new_owned(rgba, size, size));
        window.set_overlay_icon(icon)
    }
    #[cfg(not(windows))]
    window.set_badge_count((tabs > 0).then_some(tabs.into()))
}

/// Flash the taskbar button a few times. It stays lit until the user comes back.
pub fn flash(window: &WebviewWindow) -> tauri::Result<()> {
    window.request_user_attention(Some(UserAttentionType::Informational))
}

/// `tabs` in a disc of `size` pixels, as RGBA, or `None` when no tab is waiting.
/// Above nine it says `9+`: there's no room for more.
#[cfg(any(windows, test))]
fn badge(tabs: u32, size: u32) -> Option<Vec<u8>> {
    let size_px = size as f32;
    // Each sign with the left edge and the height it gets, as parts of the disc.
    let signs: &[(char, f32, f32)] = match tabs {
        0 => return None,
        1..=9 => &[(char::from_digit(tabs, 10)?, 0.33, 0.56)],
        _ => &[('9', 0.17, 0.5), ('+', 0.55, 0.5)],
    };
    let mut lines = Vec::new();
    for &(sign, left, height) in signs {
        let at = |(x, y): (f32, f32)| {
            let top = (1.0 - height) / 2.0;
            ((left + x * height) * size_px, (top + y * height) * size_px)
        };
        for stroke in strokes(sign) {
            lines.extend(stroke.windows(2).map(|ends| (at(ends[0]), at(ends[1]))));
        }
    }
    let pen = 0.065 * size_px;
    let middle = size_px / 2.0;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let point = (x as f32 + 0.5, y as f32 + 0.5);
            // How much of the pixel is inside: 1 is all of it, so edges come out smooth.
            let inside = |radius: f32, distance: f32| (radius - distance + 0.5).clamp(0.0, 1.0);
            let disc = inside(middle, (point.0 - middle).hypot(point.1 - middle));
            let nearest = lines
                .iter()
                .map(|&(from, to)| distance(point, from, to))
                .fold(f32::MAX, f32::min);
            let ink = inside(pen, nearest);
            for (disc, ink_color) in DISC.into_iter().zip(INK) {
                rgba.push((disc + (ink_color - disc) * ink).round() as u8);
            }
            rgba.push((disc * 255.0).round() as u8);
        }
    }
    Some(rgba)
}

/// The orange of the waiting dot (`--accent-2` in style.css), and the number on it.
#[cfg(any(windows, test))]
const DISC: [f32; 3] = [245.0, 158.0, 11.0];
#[cfg(any(windows, test))]
const INK: [f32; 3] = [22.0, 24.0, 29.0];

/// How to draw `sign` with a pen: lines through these points, from (0, 0) top left to (0.6, 1).
#[cfg(any(windows, test))]
fn strokes(sign: char) -> &'static [&'static [(f32, f32)]] {
    match sign {
        '1' => &[&[(0.1, 0.2), (0.37, 0.0), (0.37, 1.0)]],
        '2' => &[&[
            (0.0, 0.25),
            (0.09, 0.07),
            (0.3, 0.0),
            (0.51, 0.07),
            (0.6, 0.27),
            (0.5, 0.5),
            (0.0, 1.0),
            (0.6, 1.0),
        ]],
        '3' => &[&[
            (0.0, 0.0),
            (0.56, 0.0),
            (0.26, 0.4),
            (0.5, 0.47),
            (0.6, 0.69),
            (0.51, 0.92),
            (0.28, 1.0),
            (0.0, 0.9),
        ]],
        '4' => &[&[(0.45, 1.0), (0.45, 0.0), (0.0, 0.69), (0.62, 0.69)]],
        '5' => &[&[
            (0.55, 0.0),
            (0.1, 0.0),
            (0.04, 0.44),
            (0.3, 0.37),
            (0.52, 0.46),
            (0.6, 0.68),
            (0.51, 0.92),
            (0.28, 1.0),
            (0.0, 0.9),
        ]],
        '6' => &[&[
            (0.48, 0.0),
            (0.2, 0.28),
            (0.02, 0.6),
            (0.06, 0.87),
            (0.3, 1.0),
            (0.53, 0.9),
            (0.6, 0.68),
            (0.52, 0.47),
            (0.3, 0.39),
            (0.1, 0.46),
        ]],
        '7' => &[&[(0.0, 0.0), (0.6, 0.0), (0.2, 1.0)]],
        '8' => &[&[
            (0.3, 0.45),
            (0.09, 0.36),
            (0.04, 0.2),
            (0.13, 0.05),
            (0.3, 0.0),
            (0.47, 0.05),
            (0.56, 0.2),
            (0.51, 0.36),
            (0.3, 0.45),
            (0.08, 0.55),
            (0.0, 0.74),
            (0.08, 0.92),
            (0.3, 1.0),
            (0.52, 0.92),
            (0.6, 0.74),
            (0.52, 0.55),
            (0.3, 0.45),
        ]],
        '9' => &[&[
            (0.12, 1.0),
            (0.4, 0.72),
            (0.58, 0.4),
            (0.54, 0.13),
            (0.3, 0.0),
            (0.07, 0.1),
            (0.0, 0.32),
            (0.08, 0.53),
            (0.3, 0.61),
            (0.5, 0.54),
        ]],
        '+' => &[&[(0.0, 0.5), (0.56, 0.5)], &[(0.28, 0.22), (0.28, 0.78)]],
        _ => &[],
    }
}

/// How far `point` is from the line between `from` and `to`.
#[cfg(any(windows, test))]
fn distance(point: (f32, f32), from: (f32, f32), to: (f32, f32)) -> f32 {
    let (along_x, along_y) = (to.0 - from.0, to.1 - from.1);
    let (x, y) = (point.0 - from.0, point.1 - from.1);
    let part = (x * along_x + y * along_y) / (along_x * along_x + along_y * along_y);
    let part = part.clamp(0.0, 1.0);
    (x - part * along_x).hypot(y - part * along_y)
}

#[cfg(test)]
mod tests {
    use super::badge;

    /// The picture as text: `#` where the number is, `o` where the disc is, a space outside.
    fn drawn(tabs: u32, size: u32) -> String {
        let Some(rgba) = badge(tabs, size) else {
            return "nothing".into();
        };
        assert_eq!(rgba.len(), (size * size * 4) as usize);
        let rows = rgba.chunks((size * 4) as usize).map(|row| {
            let row: String = row
                .chunks(4)
                .map(|pixel| match pixel {
                    [_, _, _, alpha] if *alpha < 128 => ' ',
                    [red, ..] if *red < 128 => '#',
                    _ => 'o',
                })
                .collect();
            row.trim_end().to_owned() + "\n"
        });
        rows.collect()
    }

    #[test]
    fn above_nine_it_reads_nine_plus() {
        let expected = "
         oooooo
      oooooooooooo
     oooooooooooooo
    oooooooooooooooo
   oooo#ooooooooooooo
  ooo#####oooooooooooo
 ooo########ooooooooooo
 oo#########oooo##ooooo
 oo###ooo###ooo###ooooo
ooo###ooo###ooo###oooooo
ooo###ooo###########oooo
ooo####o#############ooo
ooo##################ooo
oooo#######oo#######oooo
oooooo#####oooo###oooooo
 ooooo####ooooo###ooooo
 oooo####ooooooo##ooooo
 ooo####ooooooooooooooo
  oo###ooooooooooooooo
   oo#ooooooooooooooo
    oooooooooooooooo
     oooooooooooooo
      oooooooooooo
         oooooo
";
        assert_eq!(drawn(12, 24), expected.trim_start_matches('\n'));
    }

    #[test]
    fn no_number_when_no_tab_waits() {
        assert_eq!(drawn(0, 16), "nothing");
        assert_ne!(drawn(1, 16), "nothing");
    }

    #[test]
    fn every_number_up_to_nine_looks_different_and_above_it_is_nine_plus() {
        for size in [16, 20, 24, 32, 48] {
            let mut seen: Vec<String> = (1..=10).map(|tabs| drawn(tabs, size)).collect();
            assert_eq!(drawn(11, size), drawn(10, size), "9+ at {size}");
            assert_eq!(drawn(u32::MAX, size), drawn(10, size), "9+ at {size}");
            seen.sort();
            seen.dedup();
            assert_eq!(seen.len(), 10, "1 to 9 and 9+ at {size}");
        }
    }
}
