//! The file explorer: the songs folder as a tree, with one folder for each map.

use super::icons::Icon;
use super::new_map_dialog::is_song;
use super::open_dialog::is_image;
use crate::layout::{ACTIVE, DIM};
use egui::{Color32, FontId, Rect, Sense, Ui, pos2, vec2};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const ROW: f32 = 22.0;
const INDENT: f32 = 16.0;
const FILTER: &str = "explorer filter";

/// Folders inside a map deeper than this are not searched.
const MAX_DEPTH: usize = 6;

/// In the order in which they are listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Difficulty,
    /// Of another game mode, which cannot be edited.
    OtherMode,
    Audio,
    Image,
    Other,
    Folder,
}

impl Kind {
    fn icon(self, open: bool) -> Icon {
        match self {
            Self::Difficulty | Self::OtherMode => Icon::Difficulty,
            Self::Audio => Icon::Audio,
            Self::Image => Icon::Image,
            Self::Other => Icon::File,
            Self::Folder => {
                if open {
                    Icon::Open
                } else {
                    Icon::Closed
                }
            }
        }
    }
}

struct Node {
    path: PathBuf,
    name: String,
    kind: Kind,
    /// What the filter looks at, in lower case.
    words: String,
    open: bool,
    /// `None` until the folder is opened or searched.
    children: Option<Vec<Node>>,
}

struct Row {
    path: PathBuf,
    name: String,
    kind: Kind,
    depth: usize,
    open: bool,
}

/// What the start of an `.osu` file says.
#[derive(Clone, Default)]
pub struct Head {
    names: String,
    pub title: String,
    pub version: String,
    pub mode: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    Open {
        path: PathBuf,
        /// Whether it gets a permanent tab.
        keep: bool,
    },
    OpenAsText(PathBuf),
    /// Shows the file's folder in the file manager.
    ShowFolder(PathBuf),
    Hide,
}

#[derive(Default)]
pub struct Explorer {
    /// `None` if the songs folder was not found.
    root: Option<PathBuf>,
    maps: Vec<Node>,
    filter: String,
    /// What is shown. Made again only after a change.
    rows: Vec<Row>,
    heads: HashMap<PathBuf, (Option<SystemTime>, Head)>,
    /// The file that was last made visible.
    revealed: Option<PathBuf>,
    scroll_to: Option<usize>,
    /// The rows that were last on screen.
    visible: std::ops::Range<usize>,
}

impl Explorer {
    pub fn new(root: Option<PathBuf>) -> Self {
        let mut explorer = Self { root, ..Self::default() };
        explorer.refresh();
        explorer
    }

    /// Lists the open folders again.
    pub fn refresh(&mut self) {
        let Some(root) = self.root.clone() else { return };
        let old = std::mem::take(&mut self.maps);
        self.maps = self.list(&root, old, 0);
        self.make_rows();
    }

    /// The contents of a folder. Folders that were open in `old` stay open.
    fn list(&mut self, folder: &Path, mut old: Vec<Node>, depth: usize) -> Vec<Node> {
        let mut nodes = vec![];
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
            if name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                let before = old.iter().position(|n| n.path == path).map(|i| old.swap_remove(i));
                let (open, children) = before.map_or((false, None), |n| (n.open, n.children));
                let words = name.to_lowercase();
                let name = if depth == 0 { without_number(&name).into() } else { name };
                let mut node = Node { path, name, kind: Kind::Folder, words, open, children };
                if let Some(children) = node.children.take() {
                    self.fill(&mut node, children, depth);
                }
                nodes.push(node);
                continue;
            }
            // Files beside the maps are not part of any.
            if depth == 0 {
                continue;
            }
            let (kind, name, words) = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("osu")) {
                let head = self.head(&path);
                let kind = if head.mode == 0 { Kind::Difficulty } else { Kind::OtherMode };
                let words = format!("{} {} {name}", head.names, head.version).to_lowercase();
                (kind, if head.version.is_empty() { name } else { head.version }, words)
            } else if is_song(&path) {
                (Kind::Audio, name, String::new())
            } else if is_image(&path) {
                (Kind::Image, name, String::new())
            } else {
                (Kind::Other, name, String::new())
            };
            nodes.push(Node { path, name, kind, words, open: false, children: None });
        }
        nodes.sort_by_cached_key(|n| (n.kind, n.name.to_lowercase()));
        nodes
    }

    /// Reads the contents of a folder's node.
    fn fill(&mut self, node: &mut Node, old: Vec<Node>, depth: usize) {
        let children = self.list(&node.path, old, depth + 1);
        if depth == 0 {
            // Some folders have other names than their songs.
            let folder = node.path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            let names =
                children.iter().find(|c| c.kind == Kind::Difficulty).map(|c| self.head(&c.path).names);
            node.words = format!("{folder} {}", names.unwrap_or_default().to_lowercase());
        }
        node.children = Some(children);
    }

    fn head(&mut self, path: &Path) -> Head {
        let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        if let Some((time, head)) = self.heads.get(path)
            && *time == modified
        {
            return head.clone();
        }
        let head = read_head(path);
        self.heads.insert(path.into(), (modified, head.clone()));
        head
    }

    fn make_rows(&mut self) {
        let filter = self.filter.to_lowercase();
        let filter: Vec<&str> = filter.split_whitespace().collect();
        if !filter.is_empty() {
            let mut maps = std::mem::take(&mut self.maps);
            for node in maps.iter_mut().filter(|n| n.children.is_none()) {
                self.fill(node, vec![], 0);
            }
            self.maps = maps;
        }
        let has = |words: &str| filter.iter().all(|f| words.contains(f));
        self.rows.clear();
        for node in &self.maps {
            if has(&node.words) {
                add_rows(node, 0, node.open, &mut self.rows);
                continue;
            }
            // Only some of its difficulties fit.
            let children = node.children.iter().flatten();
            let fitting: Vec<&Node> = children.filter(|c| !c.words.is_empty() && has(&c.words)).collect();
            if fitting.is_empty() {
                continue;
            }
            self.rows.push(row(node, 0, true));
            for child in fitting {
                add_rows(child, 1, child.open, &mut self.rows);
            }
        }
    }

    fn toggle(&mut self, path: &Path) {
        let mut maps = std::mem::take(&mut self.maps);
        if let Some((node, depth)) = find(&mut maps, path, 0) {
            node.open = !node.open;
            if node.open && node.children.is_none() && depth < MAX_DEPTH {
                self.fill(node, vec![], depth);
            }
        }
        self.maps = maps;
        self.make_rows();
    }

    /// Opens the folders around a file and scrolls to it, once for each file.
    fn reveal(&mut self, path: Option<&Path>) {
        if self.revealed.as_deref() == path {
            return;
        }
        self.revealed = path.map(Path::to_path_buf);
        let Some(path) = path else { return };
        let folders: Vec<PathBuf> = path.ancestors().skip(1).map(Path::to_path_buf).collect();
        for folder in folders.iter().rev() {
            let mut maps = std::mem::take(&mut self.maps);
            let is_closed = find(&mut maps, folder, 0).is_some_and(|(n, _)| n.path == *folder && !n.open);
            self.maps = maps;
            if is_closed {
                self.toggle(folder);
            }
        }
        let row = self.rows.iter().position(|r| r.path == path);
        self.scroll_to = row.filter(|r| !self.visible.contains(r));
    }

    /// Lets the next keys go to the filter. What is in it is selected, so that typing replaces it.
    pub fn focus_filter(&self, ctx: &egui::Context) {
        use egui::text::{CCursor, CCursorRange};
        let id = egui::Id::unique(FILTER);
        let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
        let all = CCursorRange::two(CCursor::new(0), CCursor::new(self.filter.chars().count()));
        state.cursor.set_char_range(Some(all));
        state.store(ctx, id);
        ctx.memory_mut(|m| m.request_focus(id));
    }

    pub fn show(&mut self, ui: &mut Ui, active: Option<&Path>) -> Option<Request> {
        self.reveal(active);
        let mut request = None;
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.label(egui::RichText::new("SONGS").size(11.0).strong().color(DIM).extra_letter_spacing(1.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(4.0);
                let hide = egui::Button::new(egui::RichText::new("‹").size(15.0)).frame(false);
                if ui.add(hide).on_hover_text("Hide the explorer (Ctrl+Shift+E)").clicked() {
                    request = Some(Request::Hide);
                }
            });
        });
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            let field = egui::TextEdit::singleline(&mut self.filter)
                .id(egui::Id::unique(FILTER))
                .hint_text("Filter by artist, title or difficulty")
                .desired_width(ui.available_width() - 10.0);
            if ui.add(field).changed() {
                self.make_rows();
            }
        });
        ui.add_space(4.0);
        if self.root.is_none() {
            ui.add(egui::Label::new("The songs folder was not found. Set OSU_SONGS_DIR to it.").wrap());
            return request;
        }
        if self.rows.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                ui.weak(if self.filter.trim().is_empty() { "No maps here." } else { "Nothing found." });
            });
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt("explorer");
        if let Some(row) = self.scroll_to.take() {
            area = area.vertical_scroll_offset((row as f32 * ROW - ui.available_height() / 2.0).max(0.0));
        }
        let mut toggle = None;
        area.show_rows(ui, ROW, self.rows.len(), |ui, rows| {
            // The first and last one can be cut off.
            self.visible = rows.start + 1..rows.end.saturating_sub(2);
            for row in &self.rows[rows] {
                let response = show_row(ui, row, active == Some(&row.path));
                if row.kind == Kind::Folder {
                    if response.clicked() {
                        toggle = Some(row.path.clone());
                    }
                } else if response.double_clicked() {
                    request = Some(Request::Open { path: row.path.clone(), keep: true });
                } else if response.clicked() {
                    request = Some(Request::Open { path: row.path.clone(), keep: false });
                }
                response.context_menu(|ui| {
                    if matches!(row.kind, Kind::Difficulty | Kind::OtherMode)
                        && ui.button("Open as text").clicked()
                    {
                        request = Some(Request::OpenAsText(row.path.clone()));
                        ui.close();
                    }
                    if ui.button("Show in file manager").clicked() {
                        request = Some(Request::ShowFolder(row.path.clone()));
                        ui.close();
                    }
                });
            }
        });
        if let Some(path) = toggle {
            self.toggle(&path);
        }
        request
    }

    #[cfg(test)]
    pub fn names(&self) -> Vec<String> {
        self.rows.iter().map(|r| format!("{}{}", " ".repeat(r.depth), r.name)).collect()
    }

    #[cfg(test)]
    pub fn filter(&self) -> &str {
        &self.filter
    }

    #[cfg(test)]
    pub fn set_filter(&mut self, filter: &str) {
        self.filter = filter.into();
        self.make_rows();
    }
}

fn row(node: &Node, depth: usize, open: bool) -> Row {
    Row { path: node.path.clone(), name: node.name.clone(), kind: node.kind, depth, open }
}

fn add_rows(node: &Node, depth: usize, open: bool, rows: &mut Vec<Row>) {
    rows.push(row(node, depth, open));
    if open {
        node.children.iter().flatten().for_each(|c| add_rows(c, depth + 1, c.open, rows));
    }
}

/// The node of a folder or file, and how deep it is.
fn find<'a>(nodes: &'a mut [Node], path: &Path, depth: usize) -> Option<(&'a mut Node, usize)> {
    let node = nodes.iter_mut().find(|n| path.starts_with(&n.path))?;
    if node.path == path {
        return Some((node, depth));
    }
    find(node.children.as_mut()?, path, depth + 1)
}

fn show_row(ui: &mut Ui, row: &Row, active: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    // No clip area of its own: each one is sent to the graphics chip separately.
    let painter = ui.painter().clone();
    if active {
        painter.rect_filled(rect, 0.0, ACTIVE);
    } else if response.hovered() {
        painter.rect_filled(rect, 0.0, Color32::from_gray(0x26));
    }
    let left = rect.left() + 11.0 + row.depth as f32 * INDENT;
    let quiet = !matches!(row.kind, Kind::Folder | Kind::Difficulty);
    let strong = ui.visuals().strong_text_color();
    let colour = match (active, quiet) {
        (true, _) => strong,
        (_, true) => DIM,
        _ => ui.visuals().text_color(),
    };
    row.kind.icon(row.open).paint(&painter, pos2(left, rect.center().y), DIM);
    let mut job =
        egui::text::LayoutJob::simple_singleline(row.name.clone(), FontId::proportional(13.0), colour);
    job.wrap = egui::text::TextWrapping::truncate_at_width((rect.right() - left - 16.0).max(10.0));
    let galley = painter.layout_job(job);
    let cut = galley.elided;
    let at = Rect::from_min_size(rect.min, galley.size());
    painter.galley(pos2(left + 12.0, rect.center().y - at.height() / 2.0), galley, colour);
    if cut { response.on_hover_text(&row.name) } else { response }
}

/// Folders of downloaded maps start with a number.
pub fn without_number(name: &str) -> &str {
    let rest = name.trim_start_matches(|c: char| c.is_ascii_digit());
    rest.strip_prefix(' ').map(str::trim).filter(|r| rest.len() < name.len() && !r.is_empty()).unwrap_or(name)
}

/// Reads only up to the difficulty settings. The rest is most of the file.
pub fn read_head(path: &Path) -> Head {
    let mut head = Head::default();
    let Ok(file) = std::fs::File::open(path) else { return head };
    for line in BufReader::new(file).split(b'\n').map_while(Result::ok) {
        let line = String::from_utf8_lossy(&line);
        let line = line.trim();
        if matches!(line, "[Difficulty]" | "[Events]" | "[TimingPoints]" | "[HitObjects]") {
            break;
        }
        let Some((key, value)) = line.split_once(':') else { continue };
        let value = value.trim();
        match key.trim() {
            "Mode" => head.mode = value.parse().unwrap_or(0),
            "Version" => head.version = value.into(),
            "Title" if head.title.is_empty() => {
                head.title = value.into();
                head.names.push_str(value);
                head.names.push(' ');
            }
            "Title" | "TitleUnicode" | "Artist" | "ArtistUnicode" => {
                head.names.push_str(value);
                head.names.push(' ');
            }
            _ => {}
        }
    }
    head
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_folders_when_they_are_opened_and_filters_them() {
        let root = std::env::temp_dir().join(format!("osu-explorer-{}", std::process::id()));
        let write = |name: &str, text: &str| {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let map = |mode: i32, artist: &str, version: &str| {
            format!(
                "osu file format v14\n[General]\nMode: {mode}\n[Metadata]\nArtist:{artist}\nVersion:{version}\n[Difficulty]\n"
            )
        };
        write("12 Aoi - Night/x [b].osu", &map(0, "Aoi", "Insane"));
        write("12 Aoi - Night/x [a].osu", &map(0, "Aoi", "Easy"));
        write("12 Aoi - Night/t.osu", &map(1, "Aoi", "Taiko"));
        write("12 Aoi - Night/bg.JPG", "");
        write("12 Aoi - Night/audio.mp3", "");
        write("12 Aoi - Night/notes.txt", "");
        write("12 Aoi - Night/sb/a.png", "");
        write("2024/y.osu", &map(0, "Kaze", "Insane"));
        write("beside.txt", "");
        let mut e = Explorer::new(Some(root.clone()));
        assert_eq!(e.names(), ["2024", "Aoi - Night"]);
        let folder = root.join("12 Aoi - Night");
        e.toggle(&folder);
        let files =
            [" Easy", " Insane", " Taiko", " audio.mp3", " bg.JPG", " notes.txt", " sb"].map(String::from);
        assert_eq!(e.names()[2..], files);
        // New files show up, and folders stay open.
        write("12 Aoi - Night/x [c].osu", &map(0, "Aoi", "Hard"));
        e.refresh();
        assert_eq!(e.names()[3], " Hard");
        e.toggle(&folder.join("sb"));
        assert_eq!(e.names().last().unwrap(), "  a.png");
        e.toggle(&folder);
        assert_eq!(e.names().len(), 2);

        for (filter, expected) in [
            ("insane", vec!["2024", " Insane", "Aoi - Night", " Insane"]),
            ("KAZE", vec!["2024"]),
            ("aoi hard", vec!["Aoi - Night", " Hard"]),
            ("nothing", vec![]),
        ] {
            e.set_filter(filter);
            assert_eq!(e.names(), expected, "{filter}");
        }
        e.set_filter("");
        e.reveal(Some(&root.join("2024/y.osu")));
        assert_eq!(e.names(), ["2024", " Insane", "Aoi - Night"]);
        std::fs::remove_dir_all(&root).unwrap();
        e.refresh();
        assert!(e.names().is_empty());
    }
}
