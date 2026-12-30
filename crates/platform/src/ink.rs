//! What Windows makes of a few strokes. It knows words better than sums, so it is only asked about single signs.
use windows::core::Result;
use windows::Foundation::Point;
use windows::UI::Input::Inking::*;

/// Asks Windows, if handwriting is installed for a language. It belongs to the thread that made it.
pub struct Reader {
    how: InkRecognizerContainer,
    pen: InkStrokeBuilder,
}
impl Reader {
    pub fn new() -> Option<Reader> {
        let how = InkRecognizerContainer::new().ok()?;
        let all = how.GetRecognizers().ok()?;
        // Digits are written alike everywhere, but only some know them next to Latin letters.
        let known = |r: &InkRecognizer| r.Name().is_ok_and(|n| n.to_string().contains("English"));
        let first = (0..all.Size().ok()?).filter_map(|i| all.GetAt(i).ok()).max_by_key(known)?;
        how.SetDefaultRecognizer(&first).ok()?;
        Some(Reader { how, pen: InkStrokeBuilder::new().ok()? })
    }
    /// The words somebody has written, and where. In whatever language Windows takes by itself.
    pub fn words(&self, strokes: &[Vec<(f32, f32)>]) -> Vec<(String, (f32, f32, f32, f32))> {
        let ask = || {
            let mut out = vec![];
            for r in InkRecognizerContainer::new()?.RecognizeAsync(&self.page(strokes.iter())?, InkRecognitionTarget::All)?.join()? {
                let (b, t) = (r.BoundingRect()?, r.GetTextCandidates()?.GetAt(0)?.to_string());
                out.push((t, (b.X, b.Y, b.Width, b.Height)));
            }
            Result::Ok(out)
        };
        ask().unwrap_or_default()
    }
    /// The signs this may be, the most likely first.
    pub fn signs(&self, strokes: &[&Vec<(f32, f32)>]) -> Vec<char> {
        self.ask(strokes).unwrap_or_default()
    }
    fn page<'a>(&self, strokes: impl Iterator<Item = &'a Vec<(f32, f32)>>) -> Result<InkStrokeContainer> {
        let page = InkStrokeContainer::new()?;
        for s in strokes {
            let points: Vec<Point> = s.iter().map(|p| Point { X: p.0, Y: p.1 }).collect();
            let points: windows_collections::IIterable<Point> = points.into();
            page.AddStroke(&self.pen.CreateStroke(&points)?)?;
        }
        Ok(page)
    }
    fn ask(&self, strokes: &[&Vec<(f32, f32)>]) -> Result<Vec<char>> {
        let page = self.page(strokes.iter().copied())?;
        let mut out = vec![];
        // They are one sign to whoever asks. Should Windows see several, the first says little, but it does no harm.
        let Some(r) = self.how.RecognizeAsync(&page, InkRecognitionTarget::All)?.join()?.into_iter().next() else { return Ok(out) };
        for t in r.GetTextCandidates()? {
            let t = t.to_string();
            let mut c = t.chars();
            if let (Some(c), None) = (c.next(), c.next()) {
                if !out.contains(&c) {
                    out.push(c);
                }
            }
        }
        out.truncate(8);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Not on every computer: `cargo test -p smooth-platform reads_signs -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn reads_signs() {
        let r = Reader::new().expect("no handwriting here");
        let seven = vec![(0.0, 0.0), (20.0, 0.0), (40.0, 1.0), (30.0, 25.0), (20.0, 60.0)];
        let t = std::time::Instant::now();
        let v = r.signs(&[&seven]);
        println!("{v:?} in {:?}", t.elapsed());
        assert!(v.iter().take(3).any(|c| *c == '7'));
    }
    /// `cargo test -p smooth-platform reads_words -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn reads_words() {
        let r = Reader::new().expect("no handwriting here");
        // `Hill`, in plain strokes.
        let up = |x: f32, a: f32, b: f32| (0..12).map(|i| (x, a + (b - a) * i as f32 / 11.0)).collect::<Vec<_>>();
        let bar: Vec<_> = (0..8).map(|i| (i as f32 * 4.0, 30.0)).collect();
        let v = r.words(&[up(0.0, 0.0, 60.0), bar, up(30.0, 0.0, 60.0), up(46.0, 28.0, 60.0), vec![(46.0, 14.0), (46.5, 15.0)], up(60.0, 0.0, 60.0), up(74.0, 0.0, 60.0)]);
        println!("{v:?}");
        assert!(v.len() == 1 && v[0].0.to_lowercase().starts_with('h'));
    }
}
