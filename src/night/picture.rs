//! The summary as a picture (PNG data URL), drawn here in the browser: nothing is uploaded.

use super::summary::NightSummary;

/// `text`, or as much of it as `fits`, ending in "…".
pub fn fit(text: &str, fits: impl Fn(&str) -> bool) -> String {
    if fits(text) {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while chars.pop().is_some() {
        let shorter: String = chars.iter().collect::<String>().trim_end().to_string() + "…";
        if fits(&shorter) {
            return shorter;
        }
    }
    String::new()
}

/// Draw the summary; `None` when the browser has no canvas (and on the host).
pub async fn draw(summary: &NightSummary, room: &str, date: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        web::draw(summary, room, date).await
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (summary, room, date);
        None
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::JsCast;
    use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

    use super::{fit, NightSummary};

    const WIDTH: f64 = 1080.0;
    const MARGIN: f64 = 72.0;
    const ROW: f64 = 112.0;
    const AWARD: f64 = 76.0;
    const HEADER: f64 = 324.0;
    const FOOTER: f64 = 96.0;
    /// Singers drawn; the rest are counted.
    const SHOWN: usize = 12;

    const INK: &str = "#f4f6fb";
    const DIM: &str = "#a3adc2";
    const CYAN: &str = "#38bdf8";
    const AMBER: &str = "#f59e0b";

    struct Pen(CanvasRenderingContext2d);

    impl Pen {
        /// Text on the baseline `y`, cut to `max` wide; `right` puts its end at `x`.
        fn write(&self, text: &str, (x, y): (f64, f64), (weight, size): (u32, u32), colour: &str, max: f64, right: bool) {
            self.0.set_font(&format!("{weight} {size}px Kanit, sans-serif"));
            self.0.set_fill_style_str(colour);
            self.0.set_text_align(if right { "right" } else { "left" });
            let shown = fit(text, |t| self.0.measure_text(t).is_ok_and(|m| m.width() <= max));
            let _ = self.0.fill_text(&shown, x, y);
        }

        fn bar(&self, y: f64, height: f64, colour: &str) {
            self.0.set_fill_style_str(colour);
            self.0.fill_rect(MARGIN, y, WIDTH - 2.0 * MARGIN, height);
        }
    }

    pub async fn draw(summary: &NightSummary, room: &str, date: &str) -> Option<String> {
        let document = web_sys::window()?.document()?;
        // A canvas does not wait for fonts: without this the first picture could be in another one
        for font in ["400 30px Kanit", "700 30px Kanit"] {
            let _ = wasm_bindgen_futures::JsFuture::from(document.fonts().load_with_text(font, "กA")).await;
        }
        let awards: Vec<String> = [
            summary.top_score().map(|(name, score, title)| format!("🏆 {name} · {score} · {title}")),
            summary.most_songs().map(|(name, songs)| format!("🔥 {name} · {songs} songs")),
            summary.most_cheered().map(|(name, n)| format!("👏 {name} · {n} {}", if n == 1 { "cheer" } else { "cheers" })),
        ]
        .into_iter()
        .flatten()
        .collect();
        let shown = summary.singers.len().min(SHOWN);
        let hidden = summary.singers.len() - shown;
        let rest: Vec<String> = [
            (hidden > 0).then(|| format!("+{hidden} more singers")),
            summary.unnamed_text(),
        ]
        .into_iter()
        .flatten()
        .collect();
        let height = HEADER + AWARD * awards.len() as f64 + ROW * shown as f64 + if rest.is_empty() { 0.0 } else { 60.0 } + FOOTER;

        let canvas: HtmlCanvasElement = document.create_element("canvas").ok()?.dyn_into().ok()?;
        canvas.set_width(WIDTH as u32);
        canvas.set_height(height as u32);
        let pen = Pen(canvas.get_context("2d").ok()??.dyn_into().ok()?);
        let full = WIDTH - 2.0 * MARGIN;

        pen.0.set_fill_style_str("#0b0d13");
        pen.0.fill_rect(0.0, 0.0, WIDTH, height);
        pen.0.set_fill_style_str(CYAN);
        pen.0.fill_rect(0.0, 0.0, WIDTH, 12.0);
        pen.write("KARAOKE NIGHT", (MARGIN, 96.0), (700, 34), CYAN, full, false);
        pen.write(room, (MARGIN, 172.0), (700, 68), INK, full, false);
        pen.write(&format!("{date} · {}", summary.headline()), (MARGIN, 232.0), (400, 34), DIM, full, false);

        let mut y = HEADER;
        for award in &awards {
            pen.write(award, (MARGIN, y), (700, 42), AMBER, full, false);
            y += AWARD;
        }
        y -= 24.0;
        for singer in &summary.singers[..shown] {
            pen.bar(y, 2.0, "#262e40");
            let score_room = 150.0;
            pen.write(&singer.name, (MARGIN, y + 52.0), (700, 40), INK, full - score_room, false);
            if let Some((score, _)) = &singer.best {
                pen.write(&score.to_string(), (WIDTH - MARGIN, y + 66.0), (700, 56), AMBER, score_room - 20.0, true);
            }
            pen.write(&singer.songs.join(" · "), (MARGIN, y + 92.0), (400, 28), DIM, full - score_room, false);
            y += ROW;
        }
        if !rest.is_empty() {
            pen.write(&rest.join(" · "), (MARGIN, y + 40.0), (400, 28), DIM, full, false);
        }
        pen.write("KTV-RS", (WIDTH - MARGIN, height - 40.0), (700, 26), DIM, full, true);
        canvas.to_data_url().ok()
    }
}
