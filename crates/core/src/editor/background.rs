//! Choosing the background image.

use super::Editor;
use super::file::{is_taken, safe_name};
use super::undo::{Edit, SectionEdit};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

/// The usual extension for an image that stable can show.
fn extension(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\xff\xd8\xff") {
        Some("jpg")
    } else {
        data.starts_with(b"\x89PNG\r\n\x1a\n").then_some("png")
    }
}

impl Editor {
    /// Uses an image as the background of this difficulty. It is copied next to the map
    /// unless it is there already. Never overwrites a file. Undoing it keeps the copy.
    pub fn set_background(&mut self, image: &Path) -> Result<(), String> {
        let failed = |e: io::Error| format!("The background was not changed: {e}");
        let data = fs::read(image).map_err(failed)?;
        let extension = extension(&data).ok_or("Only JPEG and PNG images can be used.")?;
        let name = self.place_image(image, &data, extension).map_err(failed)?;
        let mut changed = self.map.only_settings();
        changed.set_background(&name);
        let settings = SectionEdit::between(&self.map, &changed, &["Events"]);
        if !settings.is_empty() {
            self.commit(Edit { settings, ..Edit::default() }, vec![]);
        }
        Ok(())
    }

    /// Makes sure that the image is in the map's folder and returns its name there.
    fn place_image(&self, image: &Path, data: &[u8], extension: &str) -> io::Result<String> {
        let folder = self.path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let own = image.file_name().and_then(|n| n.to_str()).filter(|n| safe_name(n) == *n);
        if let (Some(name), Some(parent)) = (own, image.canonicalize()?.parent())
            && parent == folder.canonicalize()?
        {
            return Ok(name.into());
        }
        let stem = safe_name(&image.file_stem().unwrap_or_default().to_string_lossy());
        let stem = if stem.is_empty() { "background".into() } else { stem };
        let mut number = 1;
        loop {
            let name = match number {
                1 => format!("{stem}.{extension}"),
                n => format!("{stem} ({n}).{extension}"),
            };
            let target = folder.join(&name);
            if !is_taken(&target, None)? {
                let mut file = OpenOptions::new().write(true).create_new(true).open(&target)?;
                if let Err(e) = file.write_all(data).and_then(|()| file.sync_all()) {
                    // Only our own half-written file; nothing to do if that fails too.
                    let _ = fs::remove_file(&target);
                    return Err(e);
                }
                return Ok(name);
            }
            // The same image may have been added for another difficulty.
            if fs::read(&target).is_ok_and(|other| other == data) {
                return Ok(name);
            }
            number += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beatmap::Beatmap;

    #[test]
    fn copies_the_image_without_overwriting() {
        let root = std::env::temp_dir().join(format!("osu-set-background-{}", std::process::id()));
        let folder = root.join("map");
        fs::create_dir_all(&folder).unwrap();
        let (one, two) = (b"\xff\xd8\xffone".as_slice(), b"\xff\xd8\xfftwo".as_slice());
        let image = root.join("My, image.jpeg");
        let text = "osu file format v14\n\n[Events]\n//Background and Video events\nVideo,0,\"a.avi\"\n\n[HitObjects]\n";
        let mut e = Editor::new(Beatmap::parse(text.as_bytes()).unwrap(), folder.join("map.osu"));
        for (data, name) in [(one, "My, image.jpg"), (two, "My, image (2).jpg"), (one, "My, image.jpg")] {
            fs::write(&image, data).unwrap();
            e.set_background(&image).unwrap();
            assert_eq!(e.map().background(), Some(name));
            assert_eq!(fs::read(e.background_path().unwrap()).unwrap(), data);
        }
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
        let line = "events\n0,0,\"My, image.jpg\",0,0\nVideo";
        assert_eq!(e.map().serialize(), text.replace("events\nVideo", line));
        // An image in the folder is used as it is.
        e.set_background(&folder.join("My, image (2).jpg")).unwrap();
        assert_eq!(e.map().background(), Some("My, image (2).jpg"));
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
        while e.undo() {}
        assert_eq!(e.map().serialize(), text);
        fs::write(&image, "text").unwrap();
        assert!(e.set_background(&image).is_err());
        assert!(!e.is_dirty());
        fs::remove_dir_all(&root).unwrap();
    }
}
