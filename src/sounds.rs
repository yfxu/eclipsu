//! Finds the files behind a map's hitsounds, in the same places as stable: the map's
//! folder, the player's skin, and the sounds built into the game.

use osu_audio::{Sample, Sound, Source};
use osu_core::editor::{HitSound, SampleName};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

/// The game file with the built-in sounds. They belong to osu! and are read from the
/// user's own copy.
const GAME_FILE: &str = "osu!gameplay.dll";
const EXTENSIONS: [&str; 3] = ["wav", "ogg", "mp3"];

/// Paths of the files in a folder by lower case name.
type Listing = HashMap<String, PathBuf>;

fn list(folder: &Path) -> Listing {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    files.map(|f| (f.file_name().to_string_lossy().to_lowercase(), f.path())).collect()
}

pub struct SoundLibrary {
    map_folder: PathBuf,
    /// The folder of the chosen skin, if it exists.
    skin: Option<PathBuf>,
    built_in: HashMap<String, Arc<Sample>>,
    /// Samples by file, to decode each only once. A changed file is loaded again.
    files: HashMap<PathBuf, (Option<SystemTime>, Arc<Sample>)>,
}

impl SoundLibrary {
    /// `songs` is where stable's songs are, for maps that are kept somewhere else.
    pub fn new(map_folder: &Path, songs: &Path) -> Self {
        let game = game_folder(map_folder, songs).map(Path::to_path_buf);
        // The songs can be on another drive than the game.
        let game = game.or_else(|| crate::folders::games().into_iter().find(|g| g.join(GAME_FILE).is_file()));
        let built_in = game.map(|g| built_in_sounds(&g.join(GAME_FILE))).unwrap_or_default();
        Self { map_folder: map_folder.to_path_buf(), skin: None, built_in, files: HashMap::new() }
    }

    /// Chooses the folder of the skin. Without one, only the built-in sounds are used.
    pub fn set_skin(&mut self, folder: Option<PathBuf>) {
        self.skin = folder.filter(|f| f.is_dir());
    }

    pub fn map_folder(&self) -> &Path {
        &self.map_folder
    }

    pub fn has_built_in(&self) -> bool {
        !self.built_in.is_empty()
    }

    /// Looks up every sound. Those without a file are left out.
    pub fn resolve(&mut self, sounds: Vec<HitSound>) -> Vec<Sound> {
        // Listed every time, because mappers add sounds while editing.
        let map = list(&self.map_folder);
        let skin = self.skin.as_deref().map(list).unwrap_or_default();
        let mut found: HashMap<SampleName, Option<Arc<Sample>>> = HashMap::new();
        let mut out = Vec::with_capacity(sounds.len());
        for s in sounds {
            let sample = match found.get(&s.sample) {
                Some(sample) => sample.clone(),
                None => {
                    let sample = self.find(&s.sample, &map, &skin);
                    found.insert(s.sample, sample.clone());
                    sample
                }
            };
            out.extend(sample.map(|sample| Sound { time: s.time, until: s.until, volume: s.volume, sample }));
        }
        out
    }

    /// The sounds of a storyboard. Those without a file are left out.
    pub fn storyboard(&mut self, sounds: &[osu_core::storyboard::Sound]) -> Vec<Sound> {
        let mut found: HashMap<&str, Option<Arc<Sample>>> = HashMap::new();
        let mut out = vec![];
        for s in sounds {
            let sample = found.entry(&s.file).or_insert_with(|| {
                let file = osu_core::editor::find_file(&self.map_folder, &s.file);
                file.map(|f| self.load(&f))
            });
            let sample = sample.clone();
            out.extend(sample.map(|sample| Sound { time: s.time, until: None, volume: s.volume, sample }));
        }
        out
    }

    fn find(&mut self, name: &SampleName, map: &Listing, skin: &Listing) -> Option<Arc<Sample>> {
        let (set, name, index) = match name {
            SampleName::File(name) => return map.get(&name.to_lowercase()).map(|path| self.load(path)),
            SampleName::Named { set, name, index } => (set.name(), name, *index),
        };
        let plain = format!("{set}-{name}");
        let with_index = if index > 1 { format!("{plain}{index}") } else { plain.clone() };
        let any = |listing: &Listing, name: &str| {
            EXTENSIONS.iter().find_map(|e| listing.get(&format!("{name}.{e}")).cloned())
        };
        let own = if index > 0 { any(map, &with_index) } else { None };
        match own.or_else(|| any(skin, &plain)) {
            Some(path) => Some(self.load(&path)),
            None => self.built_in.get(&plain).cloned(),
        }
    }

    fn load(&mut self, path: &Path) -> Arc<Sample> {
        let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        if let Some((time, sample)) = self.files.get(path)
            && *time == modified
        {
            return sample.clone();
        }
        let sample = Arc::new(Sample::new(Source::File(path.to_path_buf())));
        self.files.insert(path.to_path_buf(), (modified, sample.clone()));
        sample
    }
}

fn game_folder<'a>(map_folder: &'a Path, songs: &'a Path) -> Option<&'a Path> {
    map_folder.ancestors().chain(songs.ancestors()).find(|d| d.join(GAME_FILE).is_file())
}

/// Where stable keeps its skins.
pub fn skins_folder(songs: &Path) -> Option<PathBuf> {
    let beside = game_folder(songs, songs).map(|g| g.join("Skins"));
    beside.or_else(|| crate::folders::games().iter().map(|g| g.join("Skins")).find(|p| p.is_dir()))
}

/// Finds the hitsounds in the game file. Returns nothing if it has another format.
fn built_in_sounds(file: &Path) -> HashMap<String, Arc<Sample>> {
    use std::io::Read;
    /// The names are near the start of the file, which is otherwise large.
    const HEAD: u64 = 1 << 20;
    let mut head = vec![];
    if std::fs::File::open(file).and_then(|f| f.take(HEAD).read_to_end(&mut head)).is_err() {
        return HashMap::new();
    }
    let is_hitsound = |n: &str| ["normal-", "soft-", "drum-"].iter().any(|s| n.starts_with(s));
    let entries = resource_entries(&head).unwrap_or_default().into_iter().filter(|(n, _)| is_hitsound(n));
    entries
        .map(|(name, start)| {
            let source = Source::Resource { file: file.to_path_buf(), start: start as u64 };
            (name, Arc::new(Sample::new(source)))
        })
        .collect()
}

/// Reads names and positions from the first .NET resource table in `data`.
/// Format: `System.Resources.ResourceReader`, version 2.
fn resource_entries(data: &[u8]) -> Option<Vec<(String, usize)>> {
    const MAGIC: [u8; 4] = 0xBEEF_CACE_u32.to_le_bytes();
    let start = data.windows(4).position(|w| w == MAGIC)?;
    let mut r = Reader { data, at: start + 4 };
    r.number()?;
    let skip = r.number()?;
    r.at = r.at.checked_add(skip)?;
    if r.number()? != 2 {
        return None;
    }
    let (count, types) = (r.number()?, r.number()?);
    for _ in 0..types {
        r.text()?;
    }
    // Padding, then a hash for each name.
    r.at = (start + (r.at - start).next_multiple_of(8)).checked_add(count.checked_mul(4)?)?;
    let mut positions = vec![];
    for _ in 0..count {
        positions.push(r.number()?);
    }
    let values = r.number()?;
    let names = r.at;
    let mut out = vec![];
    for position in positions {
        r.at = names.checked_add(position)?;
        let wide: Vec<u16> = r.text()?.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        out.push((String::from_utf16_lossy(&wide), start.checked_add(values)?.checked_add(r.number()?)?));
    }
    Some(out)
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let bytes = self.data.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(bytes)
    }

    fn number(&mut self) -> Option<usize> {
        usize::try_from(i32::from_le_bytes(self.take(4)?.try_into().ok()?)).ok()
    }

    /// Bytes with their length in front, seven bits at a time.
    fn text(&mut self) -> Option<&'a [u8]> {
        let mut length = 0;
        for shift in (0..28).step_by(7) {
            let byte = self.take(1)?[0];
            length |= usize::from(byte & 127) << shift;
            if byte < 128 {
                return self.take(length);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use osu_core::editor::SampleSet;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str, files: &[&str]) -> Self {
            let folder = std::env::temp_dir().join(format!("osu-sounds-{}-{name}", std::process::id()));
            for file in files {
                let path = folder.join(file);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, "").unwrap();
            }
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn looks_in_the_map_then_the_skin() {
        let game = Folder::new(
            "order",
            &[
                GAME_FILE,
                "Skins/Mine/soft-hitclap.WAV",
                "Songs/map/Soft-HitClap.ogg",
                "Songs/map/soft-hitclap2.wav",
            ],
        );
        let map = game.0.join("Songs/map");
        let mut library = SoundLibrary::new(&map, Path::new("/nonexistent"));
        assert!(!library.has_built_in(), "an unknown game file is not an error");
        let skins = skins_folder(&map).unwrap();
        library.set_skin(Some(skins.join("Missing")));
        assert_eq!(library.skin, None);
        assert_eq!(crate::rendering::skin::skins(&skins), ["Mine"]);
        library.set_skin(Some(skins.join("Mine")));
        let mut path = |index| {
            let name = SampleName::Named { set: SampleSet::Soft, name: "hitclap", index };
            let sound = HitSound { time: 0.0, until: None, sample: name, volume: 1.0 };
            library.resolve(vec![sound]);
            let mut used: Vec<_> = library.files.drain().map(|(p, _)| p).collect();
            used.pop().unwrap().strip_prefix(&game.0).unwrap().to_string_lossy().replace('\\', "/")
        };
        assert_eq!(path(0), "Skins/Mine/soft-hitclap.WAV", "index 0 ignores the map");
        assert_eq!(path(1), "Songs/map/Soft-HitClap.ogg");
        assert_eq!(path(2), "Songs/map/soft-hitclap2.wav");
        assert_eq!(path(3), "Skins/Mine/soft-hitclap.WAV", "missing in the map");
    }

    #[test]
    fn samples_are_shared_and_unknown_ones_left_out() {
        let map = Folder::new("shared", &["A.wav"]);
        let mut library = SoundLibrary::new(&map.0, Path::new("/nonexistent"));
        let sound = |name: &str| HitSound {
            time: 0.0,
            until: None,
            sample: SampleName::File(name.into()),
            volume: 1.0,
        };
        let found = library.resolve(vec![sound("a.wav"), sound("b.wav"), sound("a.wav")]);
        assert_eq!(found.len(), 2);
        assert!(Arc::ptr_eq(&found[0].sample, &found[1].sample));
    }

    #[test]
    fn damaged_game_files_are_handled() {
        // A table with one entry, named "ab".
        let mut data = b"junk".to_vec();
        data.extend(0xBEEF_CACE_u32.to_le_bytes());
        for n in [1, 0, 2, 1, 0] {
            data.extend(i32::to_le_bytes(n));
        }
        // 24 bytes, so no padding. Then the hash, the position and the values' start.
        for n in [7, 0, 100] {
            data.extend(i32::to_le_bytes(n));
        }
        data.extend(b"\x04a\0b\0");
        data.extend(i32::to_le_bytes(5));
        assert_eq!(resource_entries(&data), Some(vec![("ab".to_string(), 4 + 100 + 5)]));
        for end in 0..data.len() {
            assert_eq!(resource_entries(&data[..end]), None);
        }
        for i in 4..data.len() {
            let mut damaged = data.clone();
            damaged[i] ^= 0xFF;
            // Any answer is fine, as long as it does not panic.
            resource_entries(&damaged);
        }
    }

    /// Checks the user's own copy of the game, if `OSU_CORPUS` points into it.
    #[test]
    fn finds_all_built_in_sounds() {
        let Ok(songs) = std::env::var("OSU_CORPUS") else { return };
        let songs = Path::new(songs.split(':').next().unwrap());
        let library = SoundLibrary::new(songs, songs);
        assert_eq!(library.built_in.len(), 21);
        for (name, sample) in &library.built_in {
            assert!(sample.seconds() > 0.01, "{name} is empty");
        }
        let (mut total, mut missing) = (0, 0);
        for folder in std::fs::read_dir(songs).unwrap().flatten() {
            let mut library = SoundLibrary::new(&folder.path(), songs);
            for file in
                list(&folder.path()).into_values().filter(|p| p.extension().is_some_and(|e| e == "osu"))
            {
                let Ok(editor) = osu_core::editor::Editor::open(&file) else { continue };
                let sounds = editor.hit_sounds();
                total += sounds.len();
                missing += sounds.len();
                missing -= library.resolve(sounds).len();
            }
        }
        println!("{missing} of {total} sounds have no file");
        assert!(missing * 100 < total);
    }
}
