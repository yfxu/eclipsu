//! Bookmarks in the song.

use super::Editor;
use super::undo::{Edit, SectionEdit};

/// Removing a bookmark takes the nearest one closer than this, in milliseconds.
const REACH: f64 = 2000.0;

impl Editor {
    pub fn bookmarks(&self) -> Vec<f64> {
        let list = self.map.get("Editor", "Bookmarks").unwrap_or("");
        list.split(',').filter_map(|s| s.trim().parse().ok()).filter(|t: &f64| t.is_finite()).collect()
    }

    /// Jumps to the next (`1`) or previous (`-1`) bookmark.
    pub fn seek_bookmark(&mut self, direction: i32) {
        let mut marks = self.bookmarks();
        marks.sort_by(f64::total_cmp);
        let found = if direction > 0 {
            marks.into_iter().find(|&t| t > self.time + 1.0)
        } else {
            marks.into_iter().rfind(|&t| t < self.time - 1.0)
        };
        if let Some(t) = found {
            self.seek(t);
        }
    }

    /// Adds a bookmark at the current time. Returns false if there already is one.
    pub fn add_bookmark(&mut self) -> bool {
        let time = self.time.floor();
        let mut marks = self.bookmarks();
        if marks.contains(&time) {
            return false;
        }
        marks.push(time);
        self.set_bookmarks(marks)
    }

    /// Removes the bookmark nearest to the current time. Returns false if none is close.
    pub fn remove_bookmark(&mut self) -> bool {
        let mut marks = self.bookmarks();
        let distance = |t: f64| (t - self.time).abs();
        let nearest = (0..marks.len()).min_by(|&a, &b| distance(marks[a]).total_cmp(&distance(marks[b])));
        let Some(i) = nearest.filter(|&i| distance(marks[i]) < REACH) else { return false };
        marks.remove(i);
        self.set_bookmarks(marks)
    }

    /// Writes the list like stable: sorted, in whole milliseconds, and without the line if
    /// there are none.
    fn set_bookmarks(&mut self, mut marks: Vec<f64>) -> bool {
        marks.sort_by(f64::total_cmp);
        let list: Vec<String> = marks.iter().map(|&t| (t as i32).to_string()).collect();
        let mut changed = self.map.only_settings();
        if list.is_empty() {
            changed.remove("Editor", "Bookmarks");
        } else {
            changed.set_first("Editor", "Bookmarks", &list.join(","));
        }
        let settings = SectionEdit::between(&self.map, &changed, &["Editor"]);
        if settings.is_empty() {
            return false;
        }
        self.commit(Edit { settings, ..Edit::default() }, vec![]);
        true
    }
}
