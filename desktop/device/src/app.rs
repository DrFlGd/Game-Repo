//! Game Repo Go's backend (docs/PLAN.md, "Phase 9b design", D96–D104): the commands its
//! pages call, the same on Windows and Android (the Windows app and the Android plugin
//! each pass [`App::call`] through), and the stand-in's (`gamerepo-cli device app`). It
//! holds the catalogue kept on the device (D98), the queue (D99), what ES-DE has on the
//! device (D100), removing safely (D101) and media on their own (D102), and the client's
//! settings, kept in its own data folder; the pairing token is kept by [`Secrets`].

use crate::atlas;
use crate::atlas_install;
use crate::background;
use crate::catalogue::{self, Catalogue};
use crate::installs;
use crate::launch;
use crate::packs;
use crate::pcgames;
use crate::queue::{self, Ctx, Queue};
use crate::removing::{self, Ask as RemoveAsk};
use crate::saves;
use crate::scan::{self, Found};
use crate::steam;
use crate::tailscale;
use crate::{client, AddOptions, Device, Server};
use anyhow::{anyhow, bail, Context, Result};
use base64::Engine;
use gamerepo_wire::api::{self, HeldFile, Identified, Info};
use gamerepo_wire::Plan;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

/// Where the pairing token is kept: Windows Credential Manager, Android's Keystore, or a
/// file for the stand-in and the tests ([`FileSecrets`]).
pub trait Secrets: Send + Sync {
    fn get(&self, name: &str) -> Option<String>;
    fn set(&self, name: &str, value: &str) -> Result<()>;
    fn delete(&self, name: &str) -> Result<()>;
}

/// Secrets in a file only its user can read: the stand-in's and the tests', and Game Repo
/// Go's on Linux (D108).
pub struct FileSecrets(pub PathBuf);

impl FileSecrets {
    fn all(&self) -> BTreeMap<String, String> {
        std::fs::read(&self.0).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
}

impl Secrets for FileSecrets {
    fn get(&self, name: &str) -> Option<String> {
        self.all().remove(name)
    }

    fn set(&self, name: &str, value: &str) -> Result<()> {
        let mut m = self.all();
        m.insert(name.into(), value.into());
        crate::write_private(&self.0, &serde_json::to_vec_pretty(&m)?)
    }

    fn delete(&self, name: &str) -> Result<()> {
        let mut m = self.all();
        if m.remove(name).is_some() {
            crate::write_private(&self.0, &serde_json::to_vec_pretty(&m)?)?;
        }
        Ok(())
    }
}

/// The client's settings (D103), kept in `settings.json` in its data folder.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// ES-DE's folder and the ROMs folder, when they aren't where they're found (C3)
    pub esde: String,
    pub roms: String,
    /// The media kinds ticked, as last time (C22), and manuals
    pub media: Vec<String>,
    pub manuals: bool,
    /// Files fetched at once (1–4)
    pub at_once: usize,
    /// The ES-DE custom collection games are put in (C16): none, one (`collection_name`,
    /// every game the client adds), or came-from (the collection they were added from)
    pub collection: String,
    pub collection_name: String,
    /// The picture cache's size, in MB
    pub pictures_mb: u64,
    /// Every system the library has, not only those ES-DE has a folder for (C6)
    pub show_every_system: bool,
    /// Games already on the device shown in the Library (C6)
    pub show_on_device: bool,
    /// The device's name on the library, and its screen's longest side (pictures are made
    /// for it)
    pub name: String,
    pub screen: u32,
    /// The library paired with (its name)
    pub library: String,
    /// Steam's folder, when it isn't where it's found, and the Steam user Game Repo Go's
    /// shortcuts are for (none: the one signed in most recently) (D109)
    pub steam: String,
    pub steam_user: String,
    /// The Proton a Windows program runs through (Steam's name for it, D112)
    pub proton: String,
    /// The PC games folder (empty: `C:\Games` on Windows, `~/Games` on Linux, D111)
    pub pc_games: String,
    /// Full screen (D127): usual (in Steam's Game Mode, else a window), always or never
    pub full_screen: String,
    /// Saves and states synced with the library (D186), and RetroArch's settings file when
    /// it isn't where it's looked for (D182)
    pub saves: bool,
    pub retroarch: String,
    /// Each emulator's own folder when it isn't where it's looked for (D193), by its
    /// profile's id
    pub save_folders: BTreeMap<String, String>,
    /// Saves synced with Game Repo Go closed too (D186): Windows' Task Scheduler, a systemd
    /// user timer on Linux and the Steam Deck
    pub background_saves: bool,
    /// Each game's RetroArch cheats put on the device with it (D200)
    pub cheats: bool,
    /// Each game's texture packs put in its emulator's folder with it (D204): off, as
    /// they're big
    pub textures: bool,
    /// PC games installed with their ticked mods over them (D205)
    pub mods: bool,
    /// Maps and guides for Atlas (D222): each game's ticked packs put in Atlas's packs folder
    /// with it, off at first as packs can be large; Windows and Linux only
    pub atlas_packs: bool,
    /// Atlas's packs folder, when it isn't where the contract says (empty: there)
    pub atlas_folder: String,
    /// Atlas's program, for *Show in Atlas* (D224): empty, the one registered for
    /// `.atlaspack` files on Windows
    pub atlas_program: String,
    /// Start Atlas with my games (D242, Linux): the contract's launch line in the launch
    /// options of the Steam shortcuts Go makes for its PC games. None: on when Atlas's
    /// AppImage is where the line names it, else off
    pub atlas_with_games: Option<bool>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            esde: String::new(),
            roms: String::new(),
            media: vec!["cover".into(), "screenshot".into(), "marquee".into()],
            manuals: false,
            at_once: 3,
            collection: "none".into(),
            collection_name: "Game Repo Go".into(),
            pictures_mb: 500,
            show_every_system: false,
            show_on_device: false,
            name: String::new(),
            screen: 1280,
            library: String::new(),
            steam: String::new(),
            steam_user: String::new(),
            proton: "proton_experimental".into(),
            pc_games: String::new(),
            full_screen: "usual".into(),
            saves: true,
            cheats: true,
            textures: false,
            mods: true,
            atlas_packs: false,
            atlas_folder: String::new(),
            atlas_program: String::new(),
            atlas_with_games: None,
            retroarch: String::new(),
            save_folders: BTreeMap::new(),
            background_saves: true,
        }
    }
}

/// A job in the background (reading the library, checking games from elsewhere): how far
/// it got.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Work {
    pub running: bool,
    pub done: u64,
    pub of: u64,
    /// What went wrong, the last time
    pub error: String,
    /// When it last finished (seconds since 1970)
    pub at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub synced: Option<catalogue::Synced>,
}

/// A game on the device (D100), as *On this device* shows it.
#[derive(Clone, Debug, Default, Serialize)]
pub struct OnDevice {
    /// Its path in the ROMs folder (what removing asks by)
    pub id: String,
    /// The library's game: the record's, or the one it was identified as
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
    /// library (added by the client), known (from elsewhere, but the library has it),
    /// elsewhere (the library doesn't have it), unchecked (not asked yet)
    pub from: String,
    pub name: String,
    pub system: String,
    pub size: u64,
    pub last_played: String,
    pub play_count: u32,
    /// When it came (seconds since 1970)
    pub added: i64,
    /// Each media kind it has, and its size
    pub media: Vec<(String, u64)>,
    pub files: usize,
    /// The record has it, but its files aren't on the device any more (its ROMs folder
    /// changed since, say): it can be added again, or removed from the record
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub missing: bool,
    /// Some of its files aren't on the device (deleted by hand, say): added again, they come
    /// back; its size is what's left
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub partial: bool,
}

pub struct App {
    data: PathBuf,
    kind: String,
    /// Where ES-DE's folder may be (the user's folder; Android's storage volumes)
    homes: Mutex<Vec<PathBuf>>,
    secrets: Box<dyn Secrets>,
    settings: Mutex<Settings>,
    pub catalogue: Arc<Catalogue>,
    pub queue: Arc<Queue>,
    sync: Mutex<Work>,
    checking: Mutex<Work>,
    /// The library's games on the device, while the record's as it was and for a while
    held: Mutex<Option<(std::time::Instant, Option<std::time::SystemTime>, HashSet<String>)>>,
    /// Told what changed (queue, sync, device, settings), for the page
    events: Box<dyn Fn(&str) + Send + Sync>,
    me: Weak<App>,
    /// When the library was last looked for at another address
    looked: Mutex<Option<std::time::Instant>>,
    /// Game Repo Go itself, for its own Steam shortcut (D107)
    own: Mutex<Own>,
    /// The folder Tailscale and SteamOS are looked for in (D179): `/`, or a stand-in for it
    root: Mutex<PathBuf>,
    /// A sync of saves going on (D186)
    saving: Mutex<bool>,
    /// The sync in the background (D186)
    background: Mutex<Option<Background>>,
    /// Opened for the sync in the background alone ([`App::open_with`])
    alone: bool,
    /// *Install Atlas* (D250): where Atlas's releases are (a stand-in's in the page test), and
    /// what an install is doing
    atlas_source: Mutex<atlas_install::Source>,
    atlas_progress: Mutex<atlas_install::Progress>,
    /// Why Go's packs in a folder used before weren't moved into Atlas's packs folder the
    /// last time they were to be (no room on its drive), for Settings; empty: nothing's left
    packs_not_moved: Mutex<String>,
}

/// Who sets the sync in the background up, what went wrong setting it up last, and whether
/// it was set up on.
struct Background {
    by: background::By,
    error: String,
    on: bool,
}

/// While Go is open, saves are synced this often (D186).
const SAVES_EVERY: Duration = Duration::from_secs(5 * 60);

/// Game Repo Go's own program and icon, and the command line of its Steam helper
/// ([`crate::steam::helper`]), as the app (or the stand-in) gives them.
#[derive(Clone, Debug, Default)]
pub struct Own {
    pub program: PathBuf,
    pub icon: PathBuf,
    pub helper: Vec<String>,
    /// Its own pictures for Steam's library (cover, banner, hero, logo), as files the app
    /// wrote beside its data: Steam's grid takes files
    pub art: Vec<(String, PathBuf)>,
}

/// Game Repo Go's own pictures for Steam's library written into `steam-art/` in its data
/// folder (media kind, file name, the picture), each only when it differs, so a newer
/// version's reach Steam; gives them for [`Own::art`].
pub fn own_art(data: &Path, pictures: &[(&str, &str, &[u8])]) -> Vec<(String, PathBuf)> {
    let dir = data.join("steam-art");
    let _ = std::fs::create_dir_all(&dir);
    pictures
        .iter()
        .filter_map(|(kind, name, bytes)| {
            let file = dir.join(name);
            if std::fs::read(&file).ok().as_deref() != Some(*bytes) && std::fs::write(&file, bytes).is_err() {
                return None;
            }
            Some((kind.to_string(), file))
        })
        .collect()
}

/// How often the library is looked for at another address while it can't be reached,
/// and how long each look lasts at most (it ends once the library answers).
const FIND_AGAIN: Duration = Duration::from_secs(60);
const FIND_WAIT: Duration = Duration::from_secs(8);

/// The library's packs as Go last read them (D225), in its data folder.
const PACKS_LIST: &str = "packs-library.json";

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn arg<T: for<'a> Deserialize<'a>>(args: &Value, name: &str) -> Result<T> {
    serde_json::from_value(args.get(name).cloned().unwrap_or(Value::Null)).with_context(|| format!("{name} isn't as it should be"))
}

fn arg_or<T: for<'a> Deserialize<'a> + Default>(args: &Value, name: &str) -> T {
    args.get(name).cloned().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

impl App {
    /// The client with its data in `data`, ES-DE looked for in `homes` (each with an
    /// `ES-DE` folder), `kind` being what it tells the library it is (windows, android).
    pub fn open(data: &Path, homes: Vec<PathBuf>, kind: &str, secrets: Box<dyn Secrets>, events: Box<dyn Fn(&str) + Send + Sync>) -> Result<Arc<App>> {
        Self::open_with(data, homes, kind, secrets, events, false)
    }

    /// The same, `alone` for the sync in the background (D186): no downloads, nothing on a
    /// timer, only what [`App::sync_saves_now`] asks for.
    pub fn open_with(data: &Path, homes: Vec<PathBuf>, kind: &str, secrets: Box<dyn Secrets>, events: Box<dyn Fn(&str) + Send + Sync>, alone: bool) -> Result<Arc<App>> {
        std::fs::create_dir_all(data)?;
        let settings: Settings = std::fs::read(data.join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let catalogue = Arc::new(Catalogue::open(data)?);
        catalogue.set_picture_limit(settings.pictures_mb << 20);
        catalogue.set_pc(kind != "android");
        let app = Arc::new_cyclic(|me: &Weak<App>| {
            let (a, b) = (me.clone(), me.clone());
            let queue = Queue::open(
                data.join("queue.json"),
                Box::new(move || a.upgrade().ok_or_else(|| anyhow!("Game Repo Go is closing."))?.ctx()),
                Box::new(move || {
                    if let Some(app) = b.upgrade() {
                        (app.events)("queue");
                    }
                }),
            );
            App { data: data.to_path_buf(), kind: kind.into(), homes: Mutex::new(homes), secrets, settings: Mutex::new(settings), catalogue, queue, sync: Mutex::default(), checking: Mutex::default(), held: Mutex::default(), events, me: me.clone(), looked: Mutex::default(), own: Mutex::default(), root: Mutex::new(PathBuf::from("/")), saving: Mutex::new(false), background: Mutex::default(), alone, atlas_source: Mutex::default(), atlas_progress: Mutex::default(), packs_not_moved: Mutex::default() }
        });
        if alone {
            return Ok(app);
        }
        let me = Arc::downgrade(&app);
        app.queue.on_away(Box::new(move || me.upgrade().is_some_and(|a| a.find_again())));
        // packs Go put in another folder (0.5.72's wrong one on Linux, or the one used
        // before the packs folder changed) go into the one it uses now (D230)
        let me = Arc::downgrade(&app);
        std::thread::spawn(move || {
            if let Some(a) = me.upgrade() {
                a.follow_packs_folder();
                // Atlas's launch line in Go's games as Atlas's settings say now (D242)
                a.follow_atlas_line();
            }
        });
        app.queue.start();
        // saves synced every few minutes while Go's open (D186)
        let me = Arc::downgrade(&app);
        std::thread::spawn(move || loop {
            std::thread::sleep(SAVES_EVERY);
            match me.upgrade() {
                Some(a) => a.sync_saves(),
                None => break,
            }
        });
        Ok(app)
    }

    /// Where ES-DE is looked for now (Android's storage volumes, known once the app's up and
    /// again as they change).
    pub fn set_homes(&self, homes: Vec<PathBuf>) {
        *self.homes.lock().unwrap_or_else(|e| e.into_inner()) = homes;
        self.changed("device");
    }

    /// What Game Repo Go is (its program, icon and Steam helper).
    pub fn set_own(&self, own: Own) {
        *self.own.lock().unwrap_or_else(|e| e.into_inner()) = own;
        // already in Steam: its shortcut brought up to date (a new place for the AppImage,
        // or pictures a newer version brings), written when Steam's next closed
        let had = steam::state(&self.data).wanted.into_iter().find(|w| w.key == steam::OWN);
        if let (Some(had), Some(now)) = (had, self.own_wanted()) {
            if had != now {
                let _ = steam::want(&self.data, steam::OWN, Some(now));
            }
        }
    }

    /// Game Repo Go's own shortcut in Steam: its program, its icon and its pictures for
    /// Steam's library. None where it can't add itself (no program).
    fn own_wanted(&self) -> Option<steam::Wanted> {
        let own = self.own();
        if own.program.as_os_str().is_empty() {
            return None;
        }
        let icon = own.icon.display().to_string();
        let mut art: BTreeMap<String, String> = own.art.iter().map(|(kind, p)| (kind.clone(), p.display().to_string())).collect();
        if !icon.is_empty() {
            art.insert("icon".into(), icon.clone());
        }
        Some(steam::Wanted {
            key: steam::OWN.into(),
            name: "Game Repo Go".into(),
            program: own.program.display().to_string(),
            start_dir: own.program.parent().map(|p| p.display().to_string()).unwrap_or_default(),
            icon,
            art,
            ..Default::default()
        })
    }

    fn own(&self) -> Own {
        self.own.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Where Tailscale and SteamOS's `os-release` are looked for: `/`, or (the page test's
    /// stand-in for the app) a folder standing in for it.
    pub fn set_root(&self, root: PathBuf) {
        *self.root.lock().unwrap_or_else(|e| e.into_inner()) = root;
    }

    /// Where Atlas's releases are for *Install Atlas* (D250): Atlas's own on GitHub, or (the
    /// page test's stand-in for the app, `gamerepo-cli client-ui`) a stand-in release server
    /// with a test key.
    pub fn set_atlas_source(&self, source: atlas_install::Source) {
        *self.atlas_source.lock().unwrap_or_else(|e| e.into_inner()) = source;
    }

    fn root(&self) -> PathBuf {
        self.root.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The library paired with. None: not paired.
    pub fn server(&self) -> Option<Server> {
        serde_json::from_str(&self.secrets.get("server")?).ok()
    }

    /// The device's ES-DE folders, found (or as Settings has them).
    pub fn device(&self) -> Result<Device> {
        let s = self.settings();
        let homes = self.homes.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut d = if !s.esde.is_empty() {
            let esde = PathBuf::from(&s.esde);
            let home = homes.iter().find(|h| esde.starts_with(h)).cloned().or_else(|| esde.parent().map(Path::to_path_buf)).unwrap_or_else(|| esde.clone());
            Device::open_esde(&esde, &home)?
        } else {
            // ES-DE as it set itself up, or as RetroDECK or EmuDeck did (D116); more than
            // one is asked about rather than guessed
            let mut found = installs::find(&homes);
            match found.len() {
                0 => bail!("ES-DE isn't installed on this device (no ES-DE folder with its settings was found). Install ES-DE and start it once, or choose its folder in Settings."),
                1 => found.remove(0).1,
                _ => bail!("ES-DE is set up more than once on this device ({}): choose which one Game Repo Go uses in Settings.", found.iter().map(|(i, _)| format!("{} in {}", i.by, i.esde.display())).collect::<Vec<_>>().join(", and ")),
            }
        };
        if !s.roms.is_empty() {
            d.places.insert("roms".into(), PathBuf::from(&s.roms));
        }
        // PC games' folders (D111), on Windows and Linux
        if self.pc() {
            let games = if s.pc_games.is_empty() { pcgames::default_folder(&d.home) } else { PathBuf::from(&s.pc_games) };
            d.places.insert("pc".into(), games);
            d.places.insert("pcmedia".into(), self.data.join("pc-media"));
            if let Some(m) = pcgames::start_menu().filter(|_| cfg!(windows)) {
                d.places.insert("startmenu".into(), m);
            }
        }
        // RetroArch's cheats folder (D200), from its settings file
        if s.cheats {
            let p = gamerepo_wire::saves::built_in().into_iter().find(|p| p.kind == "retroarch");
            if let Some(dir) = p.and_then(|p| saves::retroarch(&p, &homes, (!s.retroarch.is_empty()).then(|| Path::new(&s.retroarch)))).and_then(|ra| ra.cheats) {
                d.places.insert("cheats".into(), dir);
            }
        }
        // each emulator's folder that loads texture packs (D204): its folder in Settings ›
        // Saves, else where it usually is; RetroArch's beside its settings file
        if s.textures {
            for p in gamerepo_wire::saves::built_in().into_iter().filter(|p| !p.textures.is_empty()) {
                let set = s.save_folders.get(&p.id).filter(|f| !f.is_empty()).map(PathBuf::from);
                let dir = if p.kind == "retroarch" {
                    saves::retroarch(&p, &homes, (!s.retroarch.is_empty()).then(|| Path::new(&s.retroarch))).and_then(|ra| ra.config).and_then(|c| c.parent().map(Path::to_path_buf))
                } else {
                    saves::folder_of(&p, &homes, set.as_deref())
                };
                if let Some(dir) = dir {
                    d.places.insert(format!("textures-{}", p.id), dir);
                }
            }
        }
        // Atlas's packs folder (D222), with Maps and guides for Atlas on
        if self.packs_offered() {
            let (folder, from) = self.packs_folder_from(&d.home);
            if s.atlas_packs {
                d.places.insert(packs::PLACE.into(), folder.clone());
            }
            // one chosen in Atlas is never made (D230)
            if from == packs::FolderFrom::Atlas {
                d.places.insert(packs::SET_IN_ATLAS.into(), folder);
            }
        }
        d.data = Some(self.data.clone());
        Ok(d)
    }

    /// Whether PC games can go on this device (Windows and Linux, not Android, D110).
    fn pc(&self) -> bool {
        self.kind != "android"
    }

    /// Whether packs of maps and guides go to Atlas on this device (D222): on Windows and
    /// Linux; on Android not until the Atlas pack contract's trial T2 says how.
    fn packs_offered(&self) -> bool {
        self.kind != "android" && !cfg!(target_os = "android")
    }

    /// Atlas's packs folder (D230): the one set in Go's Settings, else the one chosen in
    /// Atlas (its settings file's `packsFolder`), else Atlas's usual one; worked out afresh
    /// each time, as either can change while Go runs ([`packs::choose_folder`]).
    fn packs_folder(&self, home: &Path) -> PathBuf {
        self.packs_folder_from(home).0
    }

    /// Atlas's packs folder and where it comes from ([`packs::choose_folder`]).
    fn packs_folder_from(&self, home: &Path) -> (PathBuf, packs::FolderFrom) {
        packs::choose_folder(&self.settings().atlas_folder, home)
    }

    /// The packs Go delivered into another folder than the packs folder it uses now, moved
    /// into it (D230): 0.5.72's guess on Linux, or the folder used before the one set in Go
    /// or in Atlas changed. As Go starts, after Settings change, before downloads and after
    /// each read of the library. Only the files in Go's record that are as it put them, never
    /// beside a newer copy, and a folder chosen in Atlas that isn't there isn't made
    /// ([`packs::move_from`]).
    fn follow_packs_folder(&self) {
        if !self.packs_offered() {
            return;
        }
        let home = self.home();
        let rec = packs::load(&self.data);
        let (now, from) = self.packs_folder_from(&home);
        let olds: std::collections::BTreeSet<PathBuf> = rec.delivered.iter().filter(|e| e.folder != now && e.there()).map(|e| e.folder.clone()).collect();
        let mut moved = 0;
        let mut why = vec![];
        for old in &olds {
            match packs::move_from(&self.data, old, &now, from != packs::FolderFrom::Atlas) {
                Ok(n) => moved += n,
                Err(e) => {
                    eprintln!("Game Repo Go: the packs in {} couldn't be moved into Atlas's packs folder {}: {e:#}", old.display(), now.display());
                    why.push(format!("{e:#}"));
                }
            }
        }
        // what's left where it was, and why, for Settings › Maps and guides for Atlas
        let why = why.join(" ");
        let told = std::mem::replace(&mut *self.packs_not_moved.lock().unwrap_or_else(|e| e.into_inner()), why.clone()) != why;
        // the status read again (Settings shows why, or no longer)
        if moved > 0 || told {
            self.changed("device");
        }
    }

    /// Whether Atlas can be started with Go's games through Steam's launch options (D242):
    /// on Linux (the Steam Deck), where PC games get Steam shortcuts. The line is bash's, so
    /// never on Windows, and Android has no Steam.
    fn launch_offered(&self) -> bool {
        cfg!(target_os = "linux") && self.pc()
    }

    /// The launch line on this device now ([`launch::launch`]), and whether Go puts it in its
    /// games: *Start Atlas with my games* as set, else on when the AppImage is there.
    fn atlas_launch_now(&self) -> (launch::Launch, bool) {
        let l = launch::launch(&self.home());
        let on = l.line.is_some() && self.settings().atlas_with_games.unwrap_or(l.exists);
        (l, on)
    }

    /// Go's launch line in its games' Steam shortcuts as it should be now (D242): the line
    /// for the AppImage Atlas's settings name (so Go's own lines follow a moved AppImage),
    /// or none. Written at once while Steam's closed, else it waits as every change does. As
    /// Go starts, after Settings change, after each read of the library and when Settings or
    /// a game's page shows it.
    fn follow_atlas_line(&self) {
        if !self.launch_offered() {
            return;
        }
        let (l, on) = self.atlas_launch_now();
        let want = if on { l.line } else { None };
        if steam::state(&self.data).atlas_line != want {
            if let Err(e) = steam::set_atlas_line(&self.data, want) {
                eprintln!("Game Repo Go: Atlas's launch line couldn't be put in Steam: {e:#}");
            }
            self.changed("settings");
        }
    }

    /// *Start Atlas with my games* for Settings (D242): the line (or why there's none), where
    /// its path comes from, whether the AppImage is there, the setting, and each game's.
    fn atlas_launch(&self) -> Value {
        if !self.launch_offered() {
            return json!({ "offered": false });
        }
        self.follow_atlas_line();
        let (l, on) = self.atlas_launch_now();
        let home = self.home();
        json!({ "offered": true, "path": l.path, "from": l.from, "exists": l.exists, "line": l.line, "refused": l.refused,
            "usual": home.join(launch::USUAL), "settings_file": packs::atlas_settings_file(&home),
            "setting": self.settings().atlas_with_games, "on": on, "games": steam::atlas_games(&self.data, None),
            // Install Atlas (D250) is offered beside "It isn't there now"
            "installable": self.atlas_install_offered() && atlas::installed(&self.settings().atlas_program, &home).is_none() })
    }

    /// Whether *Install Atlas* is offered here (D250): where maps and guides go to Atlas
    /// (Windows and Linux) and Atlas's releases carry a build for the system.
    fn atlas_install_offered(&self) -> bool {
        self.packs_offered() && atlas_install::platform().is_some()
    }

    /// *Install Atlas* for Settings (D250–D251): whether it's offered, whether Atlas is
    /// installed and where (then there's nothing to install, and nothing to update: Atlas
    /// updates itself), and what an install is doing.
    fn atlas_install_state(&self) -> Value {
        if !self.atlas_install_offered() {
            return json!({ "offered": false });
        }
        let home = self.home();
        let found = atlas::installed(&self.settings().atlas_program, &home);
        let progress = self.atlas_progress.lock().unwrap_or_else(|e| e.into_inner()).clone();
        // where the AppImage goes, on Linux
        let place = (!cfg!(windows)).then(|| atlas_install::appimage_place(&home));
        json!({ "offered": true, "installed": found, "progress": progress, "place": place })
    }

    /// *Install Atlas* pressed (D252–D254): never on its own, and never over an Atlas that's
    /// installed. Atlas's latest release for this system is fetched, checked and installed on a
    /// thread of its own, the page told as it goes ("atlas"); then Atlas is looked for again,
    /// and Go's launch line follows it (D241).
    fn atlas_install(&self) -> Result<Value> {
        if !self.atlas_install_offered() {
            bail!("Game Repo Go can't install Atlas on this device.");
        }
        let home = self.home();
        if let Some(f) = atlas::installed(&self.settings().atlas_program, &home) {
            bail!("Atlas is installed already, at {}. It updates itself.", f.program.display());
        }
        {
            let mut p = self.atlas_progress.lock().unwrap_or_else(|e| e.into_inner());
            if ["reading", "downloading", "installing"].contains(&p.state) {
                bail!("Atlas is being installed already.");
            }
            *p = atlas_install::Progress { state: "reading", ..Default::default() };
        }
        let source = self.atlas_source.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let data = self.data.clone();
        let me = self.me.clone();
        std::thread::spawn(move || {
            let mut told = std::time::Instant::now();
            let mut last = "";
            let mut tell = |p: atlas_install::Progress| {
                let Some(a) = me.upgrade() else { return };
                let state = p.state;
                *a.atlas_progress.lock().unwrap_or_else(|e| e.into_inner()) = p;
                // each step at once, the bytes four times a second
                if state != last || told.elapsed() >= Duration::from_millis(250) {
                    last = state;
                    told = std::time::Instant::now();
                    (a.events)("atlas");
                }
            };
            let r = atlas_install::install(&source, &data, &home, &mut tell);
            let Some(a) = me.upgrade() else { return };
            let version = a.atlas_progress.lock().unwrap_or_else(|e| e.into_inner()).version.clone();
            let found = atlas::installed(&a.settings().atlas_program, &home);
            let p = match (r, found) {
                (Ok(said), Some(_)) => atlas_install::Progress { state: "done", version, message: Some(said), ..Default::default() },
                (Ok(_), None) => atlas_install::Progress { state: "failed", version, message: Some("Atlas's installer finished, but Atlas isn't found on this device. Try again, or install it from its releases page.".into()), ..Default::default() },
                (Err(e), _) => atlas_install::Progress { state: "failed", version, message: Some(e), ..Default::default() },
            };
            *a.atlas_progress.lock().unwrap_or_else(|e| e.into_inner()) = p;
            // Start Atlas with my games is on by itself once the AppImage is there (D242)
            a.follow_atlas_line();
            (a.events)("atlas");
            a.changed("settings");
        });
        Ok(self.atlas_install_state())
    }

    /// A PC game's own switch for starting Atlas with it, for its page (D242): None when it
    /// has no Steam shortcut of Go's here.
    fn atlas_start(&self, key: &str) -> Option<Value> {
        if !self.launch_offered() || !steam::state(&self.data).wanted.iter().any(|w| w.key == key) {
            return None;
        }
        self.follow_atlas_line();
        let (l, on) = self.atlas_launch_now();
        let mut g = steam::atlas_games(&self.data, Some(key)).into_iter().next()?;
        g["on"] = json!(on);
        g["line"] = json!(l.line);
        g["refused"] = json!(l.refused);
        Some(g)
    }

    /// The user's folder, for where Atlas's packs folder usually is: the device's, else the
    /// first place ES-DE is looked for.
    fn home(&self) -> PathBuf {
        match self.device() {
            Ok(d) => d.home,
            Err(_) => self.homes.lock().unwrap_or_else(|e| e.into_inner()).first().cloned().unwrap_or_default(),
        }
    }

    /// A game's packs for its page (D222): each as the library lists it, ticked or not on
    /// this device, whether Go put it in Atlas's packs folder, and whether the file here was
    /// newer than the library's and kept; with whether packs go to Atlas here at all, and
    /// where.
    fn packs_view(&self, key: &str, details: Option<&Value>) -> Value {
        if !self.packs_offered() {
            return json!({ "offered": false });
        }
        let s = self.settings();
        let rec = packs::load(&self.data);
        let left = rec.left_out.get(key).cloned().unwrap_or_default();
        let folder = self.packs_folder(&self.home());
        let items: Vec<Value> = details
            .and_then(|d| d["packs"].as_array())
            .into_iter()
            .flatten()
            .map(|p| {
                let id = p["pack_id"].as_str().unwrap_or("");
                let mut v = p.clone();
                v["ticked"] = json!(!left.iter().any(|x| x == id));
                // a game's pack of guidebooks: each guidebook ticked or not (D238)
                if let Some(list) = v.get_mut("guidebooks").and_then(Value::as_array_mut) {
                    let off = rec.guidebooks_left.get(key).cloned().unwrap_or_default();
                    for g in list.iter_mut() {
                        let gid = g["id"].as_str().unwrap_or("").to_string();
                        g["ticked"] = json!(!off.contains(&gid));
                    }
                }
                let here = rec.delivered.iter().find(|e| e.pack_id == id && e.here());
                v["here"] = json!(here.is_some());
                // newer on this device than the library's, so kept (D222 revised)
                v["newer_here"] = json!(here.is_some_and(|e| e.newer_here));
                // put there on its own too, from Maps and guides (D225): unticking leaves it
                v["alone"] = json!(rec.is_alone(id));
                // a copy Go didn't deliver, as new or newer, so Go's wasn't fetched
                if let Some(t) = packs::theirs_here(&rec, &folder, id) {
                    let file = t.path.strip_prefix(&folder).unwrap_or(&t.path).display().to_string();
                    v["theirs"] = json!({ "file": file, "newer": t.newer });
                }
                v
            })
            .collect();
        // Show in Atlas (D224): the pack Atlas is asked for, when one is in its packs folder
        let ids: Vec<&str> = items.iter().filter_map(|p| p["pack_id"].as_str()).collect();
        let show = packs::to_show(&rec, &folder, &ids);
        // the space free on the packs folder's drive, for Download its ticked packs
        let free = crate::free_at(&folder);
        json!({ "offered": true, "on": s.atlas_packs, "folder": folder, "free": free, "items": items, "show": show })
    }

    /// *Show in Atlas* on a game's page (D224): Atlas started with `--show-pack` and the
    /// game's pack in its packs folder ([`packs::to_show`]), in front; not waited for.
    fn atlas_show(&self, key: &str, pack: &str) -> Result<Value> {
        if !self.packs_offered() {
            bail!("Atlas can't be started from Game Repo Go on this device yet.");
        }
        // a pack by its packId, from Maps and guides (D225): when a file of it is in Atlas's
        // packs folder here
        if !pack.is_empty() {
            let folder = self.packs_folder(&self.home());
            if packs::file_here(&packs::load(&self.data), &folder, pack).is_none() {
                bail!("This pack isn't in Atlas's packs folder on this device.");
            }
            let program = atlas::find(&self.settings().atlas_program, &self.home())?;
            atlas::show(&program, pack)?;
            let title = self.kept_packs().and_then(|l| l.items.into_iter().find(|p| p.pack.pack_id == pack)).map(|p| p.pack.title).unwrap_or_else(|| pack.to_string());
            return Ok(json!({ "pack": pack, "title": title, "program": program }));
        }
        let details = self.catalogue.details(self.server().as_ref(), key).unwrap_or(None);
        let view = self.packs_view(key, details.as_ref());
        let Some(pack) = view["show"].as_str() else { bail!("None of this game's packs is in Atlas's packs folder on this device.") };
        let program = atlas::find(&self.settings().atlas_program, &self.home())?;
        atlas::show(&program, pack)?;
        let title = view["items"].as_array().into_iter().flatten().find(|p| p["pack_id"] == pack).and_then(|p| p["title"].as_str()).unwrap_or(pack);
        Ok(json!({ "pack": pack, "title": title, "program": program }))
    }

    /// The library's packs as Game Repo Go last read them (D225), kept in its data folder so
    /// Maps and guides shows them with the library away; with when they were read.
    fn kept_packs(&self) -> Option<api::PackList> {
        let v: Value = serde_json::from_slice(&std::fs::read(self.data.join(PACKS_LIST)).ok()?).ok()?;
        serde_json::from_value(v["list"].clone()).ok()
    }

    /// The library's packs read now (`GET /v1/packs`, D225), and kept.
    fn read_packs(&self, s: &Server) -> Result<api::PackList> {
        let list: api::PackList = match s.get("/v1/packs") {
            Ok(l) => l,
            Err(e) if e.downcast_ref::<client::Refused>().is_some_and(|r| r.status == 404) => bail!("The library's Game Repo is too old to list its maps and guides: update Game Repo on the library's computer."),
            Err(e) => return Err(e),
        };
        crate::write_whole(&self.data.join(PACKS_LIST), &serde_json::to_vec(&json!({ "at": now(), "list": list }))?)?;
        Ok(list)
    }

    /// Maps and guides (D225): every pack the library holds, each with whether it's in Atlas's
    /// packs folder here, put there on its own, with a game this device has, newer here, or a
    /// copy Go didn't put there, and whether it's coming. Read from the library when it can be
    /// reached, else the list kept from the last time (`offline`). Windows and Linux only.
    fn packs_library(&self) -> Result<Value> {
        if !self.packs_offered() {
            return Ok(json!({ "offered": false }));
        }
        let (list, error, at) = match self.server() {
            Some(s) => match self.read_packs(&s) {
                Ok(l) => (Some(l), String::new(), Some(now())),
                Err(e) => {
                    let why = if queue::is_offline(&e) { "The library can't be reached.".to_string() } else { format!("{e:#}") };
                    let at = std::fs::read(self.data.join(PACKS_LIST)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v["at"].as_i64());
                    (self.kept_packs(), why, at)
                }
            },
            None => (None, "This device isn't paired with a library.".to_string(), None),
        };
        let list = list.unwrap_or_default();
        let rec = packs::load(&self.data);
        let folder = self.packs_folder(&self.home());
        let held = self.keys_on_device();
        let coming: HashSet<String> =
            self.queue.shown().items.into_iter().filter(|i| !i.pack.is_empty() && !matches!(i.state, queue::State::Done | queue::State::Failed)).map(|i| i.pack).collect();
        let items: Vec<Value> = list
            .items
            .iter()
            .map(|p| {
                let id = p.pack.pack_id.as_str();
                let mut v = serde_json::to_value(p).unwrap_or_default();
                let delivered = rec.delivered.iter().find(|e| e.pack_id == id && e.folder == folder && e.here());
                let theirs = packs::theirs_here(&rec, &folder, id);
                v["here"] = json!(delivered.is_some() || theirs.is_some());
                v["alone"] = json!(rec.is_alone(id));
                v["newer_here"] = json!(delivered.is_some_and(|e| e.newer_here));
                if let Some(t) = theirs.filter(|_| delivered.is_none()) {
                    v["theirs"] = json!({ "file": t.path.strip_prefix(&folder).unwrap_or(&t.path).display().to_string(), "newer": t.newer });
                }
                // the games this device has that brought it, with it ticked
                let left = |g: &str| rec.left_out.get(g).is_some_and(|l| l.iter().any(|x| x == id));
                let with: Vec<String> = delivered
                    .into_iter()
                    .flat_map(|e| e.games.iter())
                    .filter(|g| held.contains(*g) && !left(g))
                    .map(|g| p.games.iter().find(|x| &x.key == g).map(|x| x.title.clone()).or_else(|| self.catalogue.game(g).map(|x| x.title)).unwrap_or_else(|| g.clone()))
                    .collect();
                v["with"] = json!(with);
                v["coming"] = json!(coming.contains(id));
                v["newer_in_library"] = json!(packs::library_newer(&rec, &folder, id, &p.pack.updated, &p.exported_at));
                // its picture through the app's own (a pack's "key" for it), its mark the kind
                // so a new picture isn't taken for the one kept
                if let Some((_, mark)) = p.cover.split_once("?v=") {
                    v["picture"] = json!(format!("cover-{mark}"));
                }
                v
            })
            .collect();
        // the space free on the packs folder's drive, so a pack that can't fit says so before Install
        let free = crate::free_at(&folder);
        Ok(json!({ "offered": true, "on": self.settings().atlas_packs, "folder": folder, "free": free, "items": items, "unreadable": list.unreadable, "offline": !error.is_empty(), "error": error, "at": at }))
    }

    /// Install on Maps and guides (D225): a pack fetched by its packId through the queue (in
    /// Downloads) and put in Atlas's packs folder on its own, as a game's pack is put there; a
    /// pack there already (Go's, or a copy as new as the library's) is only noted as on its own.
    fn pack_install(&self, pack: &str) -> Result<Value> {
        if !self.packs_offered() {
            bail!("Maps and guides for Atlas aren't offered on this device yet.");
        }
        if self.server().is_none() {
            bail!("This device isn't paired with a library: pair it in Settings.");
        }
        let listed = self.kept_packs().and_then(|l| l.items.into_iter().find(|p| p.pack.pack_id == pack));
        // room for it in Atlas's packs folder first (a pack with 3D models or videos can be
        // gigabytes), unless a file of it is there already and it's only kept on its own
        if let Some(p) = &listed {
            let (folder, free) = self.packs_room();
            if packs::file_here(&packs::load(&self.data), &folder, pack).is_none() {
                if let Some(free) = free.filter(|&free| p.pack.size > free) {
                    let (need, free) = (crate::size_words(p.pack.size), crate::size_words(free));
                    bail!("There isn't room for {} in Atlas's packs folder, {}: it needs {need}, and its drive has {free} free. Make room there, then try again.", p.pack.title, folder.display());
                }
            }
        }
        let title = listed.map(|p| p.pack.title).unwrap_or_else(|| pack.to_string());
        let item = queue::Item { key: queue::pack_key(pack), title, pack: pack.to_string(), packs_only: true, ..Default::default() };
        let ids = self.queue.add(vec![item]);
        self.changed("device");
        Ok(json!({ "queued": ids }))
    }

    /// Remove on Maps and guides (D225): the pack no longer kept on its own, and its file taken
    /// out of Atlas's packs folder unless a game this device has still has it ticked, Atlas
    /// wrote it again since, or it isn't Go's ([`packs::remove_alone`]). What's coming of it
    /// is cancelled.
    fn pack_remove(&self, pack: &str) -> Result<Value> {
        if !self.packs_offered() {
            bail!("Maps and guides for Atlas aren't offered on this device yet.");
        }
        let coming: Vec<u64> = self.queue.shown().items.into_iter().filter(|i| i.pack == pack && !matches!(i.state, queue::State::Done | queue::State::Failed)).map(|i| i.id).collect();
        if !coming.is_empty() {
            self.queue.cancel(&coming);
        }
        let held = self.keys_on_device();
        let left = packs::load(&self.data).left_out;
        let off = packs::remove_alone(&self.data, pack, |g| held.contains(g) && !left.get(g).is_some_and(|l| l.iter().any(|x| x == pack)))?;
        self.changed("device");
        let title_of = |g: &String| self.catalogue.game(g).map(|x| x.title).unwrap_or_else(|| g.clone());
        Ok(match off {
            packs::Off::Removed => json!({ "result": "removed" }),
            packs::Off::KeptFor(games) => json!({ "result": "kept_for", "games": games.iter().map(title_of).collect::<Vec<_>>() }),
            packs::Off::Changed => json!({ "result": "changed" }),
            packs::Off::NotGos => json!({ "result": "not_gos" }),
            packs::Off::Gone => json!({ "result": "gone" }),
        })
    }

    /// After each read of the library (D225): a pack kept on its own whose library copy is
    /// newer than the file here (by `pack.updated`, then `exportedAt`) comes again, in
    /// Downloads, and is put in place under the usual rules (never an older one over a newer).
    fn update_alone_packs(&self, s: &Server) -> Result<()> {
        if !self.packs_offered() {
            return Ok(());
        }
        let rec = packs::load(&self.data);
        if rec.alone.is_empty() {
            return Ok(());
        }
        let list = self.read_packs(s)?;
        let folder = self.packs_folder(&self.home());
        let items: Vec<queue::Item> = list
            .items
            .into_iter()
            .filter(|p| rec.is_alone(&p.pack.pack_id) && packs::library_newer(&rec, &folder, &p.pack.pack_id, &p.pack.updated, &p.exported_at))
            .map(|p| queue::Item { key: queue::pack_key(&p.pack.pack_id), title: p.pack.title, pack: p.pack.pack_id, packs_only: true, ..Default::default() })
            .collect();
        if !items.is_empty() {
            self.queue.add(items);
        }
        Ok(())
    }

    /// A pack ticked or unticked on a game's page (D222): kept for the game; on a game the
    /// device has, with Maps and guides for Atlas on, a pack ticked comes now (in Downloads)
    /// and one unticked is taken out of Atlas's packs folder, if Go put it there.
    fn pack_tick(&self, key: &str, pack: &str, on: bool) -> Result<Value> {
        if !self.packs_offered() {
            bail!("Maps and guides for Atlas aren't offered on this device yet.");
        }
        packs::set_ticked(&self.data, key, pack, on)?;
        let mut v = json!({});
        if self.settings().atlas_packs && self.keys_on_device().contains(key) {
            if on {
                v["queued"] = json!(self.get_packs(key)?);
            } else {
                v["removed"] = json!(packs::take_off(&self.data, key, pack)?);
            }
        }
        self.changed("device");
        Ok(v)
    }

    /// A guidebook ticked or unticked in a game's pack of guidebooks (D238): kept for the game;
    /// on a game the device has, with Maps and guides for Atlas on and the pack ticked, the
    /// pack comes again with the guidebooks ticked (in Downloads), newer, in place of the one
    /// here. With none ticked, the pack is as good as unticked: taken out, as Go put it.
    fn guidebook_tick(&self, key: &str, pack: &str, guidebook: &str, on: bool) -> Result<Value> {
        if !self.packs_offered() {
            bail!("Maps and guides for Atlas aren't offered on this device yet.");
        }
        packs::set_guidebook_ticked(&self.data, key, guidebook, on)?;
        let details = self.catalogue.details(self.server().as_ref(), key).unwrap_or(None);
        let all: Vec<String> = details
            .as_ref()
            .and_then(|d| d["packs"].as_array())
            .into_iter()
            .flatten()
            .filter(|p| p["pack_id"] == pack)
            .flat_map(|p| p["guidebooks"].as_array().cloned().unwrap_or_default())
            .filter(|g| g["cannot_go"].as_str().unwrap_or("").is_empty())
            .filter_map(|g| g["id"].as_str().map(String::from))
            .collect();
        let rec = packs::load(&self.data);
        let off = rec.guidebooks_left.get(key).cloned().unwrap_or_default();
        let none = !all.is_empty() && all.iter().all(|g| off.contains(g));
        let pack_on = !rec.left_out.get(key).is_some_and(|l| l.iter().any(|x| x == pack));
        let mut v = json!({});
        if self.settings().atlas_packs && self.keys_on_device().contains(key) && pack_on {
            if none {
                v["removed"] = json!(packs::take_off(&self.data, key, pack)?);
            } else {
                v["queued"] = json!(self.get_packs(key)?);
            }
        }
        self.changed("device");
        Ok(v)
    }

    /// *Download its ticked packs* on a game's page (D222): its ticked packs not in Atlas's
    /// packs folder yet, once there's room for them there, brought in Downloads.
    fn download_packs(&self, key: &str) -> Result<Vec<u64>> {
        if self.settings().atlas_packs && self.packs_offered() {
            let details = self.catalogue.details(self.server().as_ref(), key).unwrap_or(None);
            let view = self.packs_view(key, details.as_ref());
            let missing = view["items"].as_array().into_iter().flatten().filter(|p| p["ticked"] == true && p["here"] != true && p.get("theirs").is_none());
            let size: u64 = missing.map(|p| p["size"].as_u64().unwrap_or(0)).sum();
            if let Some(free) = view["free"].as_u64().filter(|&free| size > free) {
                let (need, free) = (crate::size_words(size), crate::size_words(free));
                bail!("There isn't room for its ticked packs in Atlas's packs folder, {}: they need {need}, and its drive has {free} free. Make room there, then try again.", view["folder"].as_str().unwrap_or(""));
            }
        }
        self.get_packs(key)
    }

    /// A game's ticked packs brought to this device, for a game it has (D222): in Downloads.
    fn get_packs(&self, key: &str) -> Result<Vec<u64>> {
        if !self.settings().atlas_packs || !self.packs_offered() {
            bail!("Turn on Maps and guides for Atlas in Settings first.");
        }
        let g = self.catalogue.game(key);
        let item = queue::Item {
            key: key.to_string(),
            title: g.as_ref().map(|g| g.title.clone()).unwrap_or_else(|| key.to_string()),
            system: g.as_ref().map(|g| g.system.clone()).unwrap_or_else(|| key.split('/').next().unwrap_or("").to_string()),
            packs_only: true,
            ..Default::default()
        };
        Ok(self.queue.add(vec![item]))
    }

    fn options(&self) -> AddOptions {
        let s = self.settings();
        AddOptions {
            media: s.media.clone(),
            manuals: s.manuals,
            size: s.screen,
            bios: true,
            at_once: s.at_once.clamp(1, api::DOWNLOADS),
            steam_art: cfg!(target_os = "linux") && self.pc(),
            ..Default::default()
        }
    }

    fn ctx(&self) -> Result<Ctx> {
        let server = self.server().ok_or_else(|| anyhow!("This device isn't paired with a library: pair it in Settings."))?;
        let device = self.device()?;
        let mut options = self.options();
        options.cheats = device.places.contains_key("cheats");
        options.textures = device.places.keys().filter_map(|k| k.strip_prefix("textures-")).map(String::from).collect();
        options.mods = self.settings().mods;
        // the games' ticked packs for Atlas (D222)
        options.packs = device.places.contains_key(packs::PLACE);
        options.packs_left = packs::left_out(&self.data);
        options.guidebooks_left = packs::guidebooks_left(&self.data);
        // packs on their own go to Atlas's packs folder whatever the setting says (D225)
        let packs_folder = self.packs_offered().then(|| self.packs_folder(&device.home));
        // packs Go put in the folder used before go into this one first (D230)
        self.follow_packs_folder();
        Ok(Ctx { server, device, options, packs_folder })
    }

    fn changed(&self, what: &str) {
        if what == "device" {
            *self.held.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
        (self.events)(what);
    }

    /// A command from the page, with its arguments, and its answer.
    pub fn call(&self, cmd: &str, args: &Value) -> Result<Value> {
        Ok(match cmd {
            "status" => self.status(),
            "find" => {
                let wait = args.get("wait").and_then(Value::as_u64).unwrap_or(3000).clamp(200, 30_000);
                let found = crate::find(Duration::from_millis(wait))?;
                json!(found.into_iter().map(|(i, address)| json!({ "server": i.server, "library": i.library, "version": i.version, "api": i.api, "address": address })).collect::<Vec<_>>())
            }
            "pair" => self.pair(&arg::<String>(args, "address")?, &arg::<String>(args, "code")?)?,
            "unpair" => {
                if let Some(s) = self.server() {
                    let _ = s.call::<Value>("DELETE", "/v1/device", None::<&()>);
                }
                self.secrets.delete("server")?;
                self.catalogue.forget()?;
                self.update_settings(|s| s.library.clear())?;
                self.background_again();
                self.changed("sync");
                json!({})
            }
            "sync" => {
                self.start_sync();
                serde_json::to_value(self.sync_state())?
            }
            "systems" => json!(self.systems()?),
            "collections" => json!(self.catalogue.collections()?),
            "games" => {
                let mut a: catalogue::Ask = serde_json::from_value(args.clone()).unwrap_or_default();
                let s = self.settings();
                if a.system.is_empty() && a.collection.is_empty() && !s.show_every_system {
                    let shown: Vec<String> = self.systems()?.into_iter().map(|x| x["id"].as_str().unwrap_or("").to_string()).collect();
                    // no filter when ES-DE has a folder for every system with games
                    if self.catalogue.systems()?.iter().any(|x| x.games > 0 && !shown.contains(&x.id)) {
                        a.systems = Some(shown);
                    }
                }
                let held = self.keys_on_device();
                if !s.show_on_device {
                    a.hide = held.iter().cloned().collect();
                }
                let mut v = serde_json::to_value(self.catalogue.games(&a)?)?;
                for g in v["items"].as_array_mut().into_iter().flatten() {
                    let on = g["key"].as_str().is_some_and(|k| held.contains(k));
                    g["on_device"] = json!(on);
                }
                v
            }
            "game" => {
                let key: String = arg(args, "key")?;
                let game = self.catalogue.game(&key);
                let details = self.catalogue.details(self.server().as_ref(), &key).unwrap_or(None);
                let packs = self.packs_view(&key, details.as_ref());
                json!({ "game": game, "details": details, "on_device": self.keys_on_device().contains(&key), "packs": packs, "atlas_start": self.atlas_start(&key) })
            }
            // a game's packs of maps and guides for Atlas (D222)
            "guidebook_tick" => self.guidebook_tick(&arg::<String>(args, "key")?, &arg::<String>(args, "pack")?, &arg::<String>(args, "guidebook")?, arg::<bool>(args, "on")?)?,
            "pack_tick" => self.pack_tick(&arg::<String>(args, "key")?, &arg::<String>(args, "pack")?, arg::<bool>(args, "on")?)?,
            "packs_get" => json!({ "queued": self.download_packs(&arg::<String>(args, "key")?)? }),
            // Show in Atlas (D224)
            "atlas_show" => self.atlas_show(&arg_or::<String>(args, "key"), &arg_or::<String>(args, "pack"))?,
            // Maps and guides: the library's packs, each put in Atlas's packs folder on its own (D225)
            "packs_library" => self.packs_library()?,
            "pack_install" => self.pack_install(&arg::<String>(args, "pack")?)?,
            "pack_remove" => self.pack_remove(&arg::<String>(args, "pack")?)?,
            "picture" => {
                let (key, kind): (String, String) = (arg(args, "key")?, arg::<Option<String>>(args, "kind")?.unwrap_or_else(|| "cover".into()));
                let size = args.get("size").and_then(Value::as_u64).unwrap_or(256) as u32;
                match self.catalogue.picture(self.server().as_ref(), &key, &kind, size)? {
                    Some(b) => json!(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(b))),
                    None => Value::Null,
                }
            }
            "prepare" => self.prepare(&arg::<Vec<String>>(args, "keys")?, args)?,
            "add" => self.add(&arg::<Vec<String>>(args, "keys")?, args)?,
            "queue" => serde_json::to_value(self.queue.shown())?,
            "start_summary" => self.start_summary()?,
            "start_queue" => json!({ "started": self.queue.start_queued(&arg_or::<Vec<u64>>(args, "ids")) }),
            "pause" => {
                self.queue.pause(&arg_or::<Vec<u64>>(args, "ids"));
                json!({})
            }
            "resume" => {
                self.queue.resume(&arg_or::<Vec<u64>>(args, "ids"));
                json!({})
            }
            "cancel" => {
                self.queue.cancel(&arg::<Vec<u64>>(args, "ids")?);
                json!({})
            }
            "clear_done" => {
                self.queue.clear_done();
                json!({})
            }
            "on_device" => self.on_device()?,
            "make_room" => {
                let need: u64 = arg(args, "need")?;
                let rows = self.rows()?.0;
                let v: Vec<(String, u64, String, i64)> = rows.into_iter().filter(|r| !r.missing).map(|r| (r.id, r.size, r.last_played, r.added)).collect();
                json!(scan::make_room(&v, need))
            }
            "removal" => {
                let asks: Vec<RemoveAsk> = arg(args, "asks")?;
                let d = self.device()?;
                json!(removing::work_out(&d, &self.found(&d), &asks)?)
            }
            "remove" | "remove_media" => {
                let asks: Vec<RemoveAsk> = arg(args, "asks")?;
                if cmd == "remove_media" && asks.iter().any(|a| a.kinds.is_empty()) {
                    bail!("Say which pictures or manuals to remove.");
                }
                let d = self.device()?;
                let r = removing::remove(&d, &self.found(&d), &asks)?;
                let kept = self.after_removal(&d, &r);
                self.tell_holding(&d);
                self.changed("device");
                let mut v = json!(r);
                v["kept_made"] = json!(kept);
                v
            }
            "pending_removal" => json!(removing::pending(&self.device()?)),
            "finish_removal" => {
                let d = self.device()?;
                let r = removing::finish(&d)?;
                self.after_removal(&d, &r);
                self.tell_holding(&d);
                self.changed("device");
                json!(r)
            }
            "put_back" => {
                let r = removing::put_back(&self.device()?)?;
                self.changed("device");
                json!(r)
            }
            // an installed PC game checked and put back (D207–D208)
            "pc_check" => json!(crate::pcfiles::check(&self.device()?, &arg::<String>(args, "key")?)?),
            "pc_put_back" => {
                let key: String = arg(args, "key")?;
                let ask: crate::pcfiles::PutBack = serde_json::from_value(args.clone()).unwrap_or_default();
                let c = self.ctx()?;
                let r = crate::pcfiles::put_back(&c.server, &c.device, &key, &c.options, &ask, &mut |_| {})?;
                self.tell_holding(&c.device);
                self.changed("device");
                json!(r)
            }
            "pc_mods_in" => json!(crate::pcfiles::mods_in(&self.device()?, &arg::<String>(args, "key")?)?),
            "pc_apply_mods" => {
                let key: String = arg(args, "key")?;
                let ask: crate::pcfiles::Apply = serde_json::from_value(args.clone()).unwrap_or_default();
                let c = self.ctx()?;
                let r = crate::pcfiles::apply_mods(&c.server, &c.device, &key, &c.options, &ask, &mut |_| {})?;
                if r.ask.is_empty() {
                    self.tell_holding(&c.device);
                    self.changed("device");
                }
                json!(r)
            }
            "pc_record_hand" => json!(crate::pcfiles::record_hand(&self.device()?, &arg::<String>(args, "key")?, &arg::<String>(args, "name")?)?),
            "pc_keep_hand" => {
                let c = self.ctx()?;
                json!({ "name": crate::pcfiles::keep_hand(&c.server, &c.device, &arg::<String>(args, "key")?, &arg::<String>(args, "name")?)? })
            }
            "pc_empty_aside" => json!({ "files": crate::pcfiles::empty_aside(&self.device()?, &arg::<String>(args, "key")?, &arg_or::<String>(args, "when"))? }),
            "add_media" => self.add_media(&arg_or::<String>(args, "id"), &arg_or::<String>(args, "key"), &arg::<Vec<String>>(args, "kinds")?)?,
            "steam" => steam::status(&self.data),
            // Atlas started with Go's games through Steam's launch options (D242)
            "atlas_launch" => self.atlas_launch(),
            // Install Atlas (D250–D254): only on a press, never an update
            "atlas_install_state" => self.atlas_install_state(),
            "atlas_install" => self.atlas_install()?,
            "atlas_launch_game" => {
                if !self.launch_offered() {
                    bail!("Atlas is started with games through Steam on Linux only.");
                }
                let key: String = arg(args, "key")?;
                steam::set_atlas_game(&self.data, &key, arg::<bool>(args, "on")?)?;
                self.changed("settings");
                self.atlas_start(&key).unwrap_or(Value::Null)
            }
            "steam_add_self" => {
                let w = if arg_or::<bool>(args, "on") {
                    Some(self.own_wanted().ok_or_else(|| anyhow!("Game Repo Go can't add itself to Steam from here."))?)
                } else {
                    None
                };
                steam::want(&self.data, steam::OWN, w)?;
                self.changed("settings");
                steam::status(&self.data)
            }
            "steam_apply" => {
                let r = steam::apply(&self.data)?;
                self.changed("settings");
                r
            }
            "steam_restart" => {
                let mut helper = self.own().helper;
                if steam::game_mode() {
                    helper.push("--game-mode".into());
                }
                steam::restart(&helper)?;
                json!({})
            }
            "tailscale" => tailscale::status(&self.data, &self.root()),
            "tailscale_set_up" => {
                tailscale::set_up(&self.data)?;
                let me = self.me.clone();
                tailscale::watch(self.data.clone(), self.root(), Box::new(move || {
                    if let Some(app) = me.upgrade() {
                        app.changed("tailscale");
                    }
                }));
                tailscale::status(&self.data, &self.root())
            }
            "tailscale_sign_in" => {
                let v = tailscale::status(&self.data, &self.root());
                match v["auth_url"].as_str().filter(|u| !u.is_empty()) {
                    Some(url) => tailscale::open(url)?,
                    None => bail!("Tailscale isn't waiting for you to sign in."),
                }
                v
            }
            "saves" => self.saves_status(),
            "saves_sync" => {
                if self.server().is_none() {
                    bail!("This device isn't paired with a library.");
                }
                self.sync_saves();
                json!({})
            }
            "settings" => json!(self.settings()),
            "set_settings" => {
                let mut v = serde_json::to_value(self.settings())?;
                for (k, x) in args.as_object().into_iter().flatten() {
                    if v.get(k).is_none() {
                        bail!("There's no setting {k}.");
                    }
                    v[k] = x.clone();
                }
                let new: Settings = serde_json::from_value(v).context("A setting isn't as it should be")?;
                if !new.esde.is_empty() && !Path::new(&new.esde).join("settings").join("es_settings.xml").is_file() && !Path::new(&new.esde).join("es_settings.xml").is_file() {
                    bail!("{} isn't ES-DE's folder (it has no settings/es_settings.xml).", new.esde);
                }
                if !new.roms.is_empty() && !Path::new(&new.roms).is_dir() {
                    bail!("{} isn't a folder.", new.roms);
                }
                if !new.pc_games.is_empty() && !Path::new(&new.pc_games).is_absolute() {
                    bail!("{} isn't a whole folder path (such as {}).", new.pc_games, pcgames::default_folder(Path::new("/home/deck")).display());
                }
                // Atlas's packs folder: Go may make it, so only its path is checked (D222)
                if !new.atlas_folder.is_empty() && !Path::new(&new.atlas_folder).is_absolute() {
                    bail!("{} isn't a whole folder path (such as {}).", new.atlas_folder, packs::default_folder(&self.home()).display());
                }
                // Atlas's program (D224): a file that's there
                if !new.atlas_program.trim().is_empty() && !Path::new(new.atlas_program.trim()).is_file() {
                    bail!("{} isn't a program here (Atlas's, such as {}).", new.atlas_program, if cfg!(windows) { r"C:\Program Files\Atlas\Atlas.exe" } else { "/opt/Atlas/atlas.AppImage" });
                }
                if new.atlas_with_games == Some(true) && !self.launch_offered() {
                    bail!("Atlas is started with games through Steam on Linux only.");
                }
                if new.atlas_packs && !self.packs_offered() {
                    bail!("Maps and guides for Atlas aren't offered on this device yet.");
                }
                if !["usual", "always", "never"].contains(&new.full_screen.as_str()) {
                    bail!("Full screen is usual, always or never, not {}.", new.full_screen);
                }
                if !new.retroarch.is_empty() && !Path::new(&new.retroarch).is_file() {
                    bail!("{} isn't RetroArch's settings file (retroarch.cfg).", new.retroarch);
                }
                let mut new = new;
                new.atlas_program = new.atlas_program.trim().to_string();
                new.save_folders.retain(|_, v| !v.trim().is_empty());
                for (id, f) in &new.save_folders {
                    let Some(p) = gamerepo_wire::saves::built_in().into_iter().find(|p| p.id == *id && p.kind == "folders") else { bail!("There's no emulator {id} whose saves are synced.") };
                    if !Path::new(f).is_dir() {
                        bail!("{f} isn't a folder (for {}).", p.name);
                    }
                }
                if !new.steam.is_empty() && !Path::new(&new.steam).join("userdata").is_dir() {
                    bail!("{} isn't Steam's folder (it has no userdata folder).", new.steam);
                }
                let old = self.settings();
                self.update_settings(|s| *s = new.clone())?;
                self.catalogue.set_picture_limit(new.pictures_mb << 20);
                self.changed("settings");
                // ES-DE's folders changed: what's on the device is looked for again
                if (&old.esde, &old.roms, &old.pc_games) != (&new.esde, &new.roms, &new.pc_games) {
                    self.changed("device");
                }
                if (old.saves, old.background_saves) != (new.saves, new.background_saves) {
                    self.background_again();
                    self.changed("saves");
                }
                // Start Atlas with my games changed: Go's games' launch options follow (D242)
                if old.atlas_with_games != new.atlas_with_games {
                    self.follow_atlas_line();
                }
                // Atlas's packs folder changed here: Go's packs follow it (D230)
                if old.atlas_folder != new.atlas_folder {
                    let me = self.me.clone();
                    std::thread::spawn(move || {
                        if let Some(a) = me.upgrade() {
                            a.follow_packs_folder();
                        }
                    });
                }
                json!(new)
            }
            _ => bail!("There's no command {cmd}."),
        })
    }

    fn update_settings(&self, f: impl FnOnce(&mut Settings)) -> Result<()> {
        let mut s = self.settings.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut s);
        crate::write_whole(&self.data.join("settings.json"), &serde_json::to_vec_pretty(&*s)?)
    }

    fn sync_state(&self) -> Work {
        self.sync.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn status(&self) -> Value {
        let s = self.settings();
        let server = self.server();
        let homes = self.homes.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let found: Vec<installs::Install> = installs::find(&homes).into_iter().map(|(i, _)| i).collect();
        let mut esde = match self.device() {
            Ok(d) => {
                let roms = &d.places["roms"];
                let mut v = json!({ "esde": d.places["esde"], "roms": roms, "media": d.places["media"], "free": fs4::available_space(crate::existing(roms)).unwrap_or(0) });
                // a ROMs folder chosen by hand that isn't ES-DE's own: ES-DE won't find the games there
                if !s.roms.is_empty() {
                    let own = Device::open_esde(&d.places["esde"], &d.home).ok().map(|x| x.places["roms"].clone());
                    if own.as_ref().is_some_and(|o| o != roms && std::fs::canonicalize(o).ok() != std::fs::canonicalize(roms).ok()) {
                        v["esde_roms"] = json!(own);
                    }
                }
                if let Some(i) = found.iter().find(|i| i.esde == d.places["esde"]) {
                    v["by"] = json!(i.by);
                }
                v
            }
            Err(e) => json!({ "error": format!("{e:#}") }),
        };
        esde["installs"] = json!(found);
        let (games, _) = self.catalogue.counts();
        let q = self.queue.shown();
        let (pictures, picture_bytes) = self.catalogue.pictures_kept();
        json!({
            "version": env!("CARGO_PKG_VERSION"),
            "kind": self.kind,
            "paired": server.is_some(),
            "library": server.as_ref().map(|x| json!({ "name": s.library, "address": x.address, "server": x.server })),
            "device": esde,
            "removal": self.device().ok().and_then(|d| removing::pending(&d)),
            "queue": { "left": q.left, "queued": q.queued, "offline": q.offline, "added": q.added, "size": q.size, "done": q.done, "speed": q.speed },
            "sync": self.sync_state(),
            "checking": self.checking.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            "catalogue": { "games": games, "synced": self.catalogue.meta("synced").and_then(|v| v.parse::<i64>().ok()) },
            "pictures": { "kept": pictures, "size": picture_bytes },
            "pc": self.device().ok().and_then(|d| d.places.get("pc").cloned()).map(|f| json!({ "folder": f, "default": s.pc_games.is_empty() })),
            // Maps and guides for Atlas (D222): where the packs go, on Windows and Linux
            "atlas": self.packs_offered().then(|| {
                let home = self.home();
                // Atlas's program for Show in Atlas (D224): where it's found, else why not
                let found = atlas::find(&s.atlas_program, &home);
                // where the folder comes from (D230): set here, set in Atlas, or Atlas's usual
                // one; and what Atlas's own settings say, for the page
                let (folder, from) = self.packs_folder_from(&home);
                let atlas_says = packs::atlas_packs_folder(&home);
                json!({ "folder": folder, "usual": packs::default_folder(&home), "default": from != packs::FolderFrom::Go, "from": from.word(),
                    "in_atlas": match &atlas_says { packs::AtlasSays::Folder(f) => f.clone(), _ => packs::default_folder(&home) },
                    "atlas_unusable": match atlas_says { packs::AtlasSays::Unusable(why) => Some(why), _ => None },
                    "missing": !folder.is_dir(), "settings_file": packs::atlas_settings_file(&home),
                    "delivered": packs::load(&self.data).delivered.iter().filter(|e| e.here()).count(),
                    // packs in a folder used before that couldn't be moved here (no room)
                    "not_moved": Some(self.packs_not_moved.lock().unwrap_or_else(|e| e.into_inner()).clone()).filter(|w| !w.is_empty()),
                    "program": found.as_ref().ok(), "program_set": !s.atlas_program.trim().is_empty(), "program_missing": found.as_ref().err().map(|e| e.to_string()) })
            }),
        })
    }

    fn pair(&self, address: &str, code: &str) -> Result<Value> {
        let (info, _): (Info, String) = client::info(address)?;
        if info.api > api::API {
            bail!("This library is newer than Game Repo Go: update Game Repo Go first.");
        }
        let name = Some(self.settings().name).filter(|n| !n.trim().is_empty()).unwrap_or_else(device_name);
        let s = client::pair(address, code, &name, &self.kind)?;
        if let Some(old) = self.server().filter(|o| o.server != s.server) {
            let _ = old.call::<Value>("DELETE", "/v1/device", None::<&()>);
        }
        self.secrets.set("server", &serde_json::to_string(&s)?)?;
        self.background_again();
        self.update_settings(|x| {
            x.library = info.library.clone();
            if x.name.trim().is_empty() {
                x.name = name.clone();
            }
        })?;
        self.start_sync();
        Ok(json!({ "library": info.library, "server": s.server }))
    }

    /// The library looked for on the home network by its id when it can't be reached where
    /// it was (its computer given another address, its port changed): found, its address is
    /// kept and the pairing stays as it was, since only the certificate pinned at pairing is
    /// trusted wherever the library is. At most once a minute; true when it had moved.
    pub fn find_again(&self) -> bool {
        let Some(mut s) = self.server() else { return false };
        {
            let mut last = self.looked.lock().unwrap_or_else(|e| e.into_inner());
            if last.is_some_and(|t| t.elapsed() < FIND_AGAIN) {
                return false;
            }
            *last = Some(std::time::Instant::now());
        }
        // an address it announces, answering there with the certificate pinned (not only
        // an announcement, which anyone could make)
        let answers = |a: &str| a != s.address && client::info(a).is_ok_and(|(i, seen)| i.server == s.server && seen == s.fingerprint);
        let Ok(Some(address)) = crate::find_server(&s.server, FIND_WAIT, answers) else { return false };
        s.address = address;
        if serde_json::to_string(&s).map_err(anyhow::Error::from).and_then(|t| self.secrets.set("server", &t)).is_err() {
            return false;
        }
        self.changed("settings");
        true
    }

    /// The catalogue brought up to date in the background (D98).
    fn start_sync(&self) {
        {
            let mut w = self.sync.lock().unwrap_or_else(|e| e.into_inner());
            if w.running {
                return;
            }
            *w = Work { running: true, ..w.clone() };
        }
        let Some(app) = self.me.upgrade() else { return };
        std::thread::spawn(move || {
            let read = || match app.server() {
                Some(s) => {
                    let a = app.clone();
                    let r = app.catalogue.sync(&s, &move |done, of| {
                        {
                            let mut w = a.sync.lock().unwrap_or_else(|e| e.into_inner());
                            w.done = done;
                            w.of = of;
                        }
                        a.changed("sync");
                    });
                    if r.is_ok() {
                        if let Ok(d) = app.device() {
                            app.tell_holding(&d);
                        }
                        // the Devices page's changes, then what's here for it (D188); best done
                        let _ = app.take_changes(&s);
                        let _ = app.tell_contents(&s);
                        // packs in the folder used before, if it changed in Atlas (D230)
                        app.follow_packs_folder();
                        // Go's launch line after a move of Atlas's AppImage (D242)
                        app.follow_atlas_line();
                        // packs kept on their own that the library has newer (D225)
                        let _ = app.update_alone_packs(&s);
                        app.sync_saves();
                    }
                    r
                }
                None => Err(anyhow!("This device isn't paired with a library.")),
            };
            let mut result = read();
            if matches!(&result, Err(e) if queue::is_offline(e)) && app.find_again() {
                result = read();
            }
            {
                let mut w = app.sync.lock().unwrap_or_else(|e| e.into_inner());
                w.running = false;
                w.at = now();
                match result {
                    Ok(x) => {
                        w.error.clear();
                        w.synced = Some(x);
                    }
                    Err(e) => w.error = if queue::is_offline(&e) { "The library can't be reached.".into() } else { format!("{e:#}") },
                }
            }
            app.changed("sync");
        });
    }

    /// What's on the device, for Game Repo's Devices page (D188).
    fn tell_contents(&self, s: &Server) -> Result<()> {
        let d = self.device()?;
        let (rows, _) = self.rows()?;
        let free = fs4::available_space(crate::existing(&d.places["roms"])).unwrap_or(0);
        let games = rows
            .into_iter()
            .filter(|r| !r.missing)
            .map(|r| gamerepo_wire::devices::Held { id: r.id, key: r.key, from: r.from, name: r.name, system: r.system, size: r.size, last_played: r.last_played, added: r.added })
            .collect();
        s.call::<Value>("PUT", "/v1/device/contents", Some(&gamerepo_wire::devices::Contents { at: now(), free, games }))?;
        Ok(())
    }

    /// The changes Game Repo's Devices page queued for this device (D188): games to add go
    /// into the downloads, games to remove are removed as *On this device* removes them
    /// (the user chose them there, so they aren't asked about again), and what became of each
    /// is told back.
    fn take_changes(&self, s: &Server) -> Result<()> {
        use gamerepo_wire::devices::{Change, Outcome};
        let waiting: Vec<Change> = s.get("/v1/device/queue")?;
        if waiting.is_empty() {
            return Ok(());
        }
        let d = self.device()?;
        let (rows, _) = self.rows()?;
        let mut outcomes = vec![];
        let outcome = |c: &Change, state: &str, note: String| Outcome { id: c.id.clone(), at: now(), state: state.into(), note };
        let mut adds = vec![];
        for c in waiting.iter().filter(|c| c.action == "add") {
            if rows.iter().any(|r| r.key == c.key && !r.missing) {
                outcomes.push(outcome(c, "done", "It was on the device already.".into()));
            } else if self.queue.shown().items.iter().any(|i| i.key == c.key) {
                outcomes.push(outcome(c, "taken", "It's in Game Repo Go's downloads.".into()));
            } else {
                adds.push(c);
            }
        }
        if !adds.is_empty() {
            let keys: Vec<String> = adds.iter().map(|c| c.key.clone()).collect();
            match self.add(&keys, &json!({})) {
                Ok(_) => outcomes.extend(adds.iter().map(|c| outcome(c, "taken", "It's in Game Repo Go's downloads.".into()))),
                Err(e) => outcomes.extend(adds.iter().map(|c| outcome(c, "failed", format!("{e:#}")))),
            }
        }
        let mut removed = false;
        for c in waiting.iter().filter(|c| c.action == "remove") {
            let Some(r) = rows.iter().find(|r| (!c.game.is_empty() && r.id == c.game) || (!c.key.is_empty() && r.key == c.key)) else {
                outcomes.push(outcome(c, "done", "It wasn't on the device.".into()));
                continue;
            };
            let ask = RemoveAsk { id: r.id.clone(), key: r.key.clone(), kinds: vec![] };
            match removing::remove(&d, &self.found(&d), &[ask]) {
                Ok(rm) => {
                    self.after_removal(&d, &rm);
                    removed = true;
                    outcomes.push(outcome(c, "done", String::new()));
                }
                Err(e) => outcomes.push(outcome(c, "failed", format!("{e:#}"))),
            }
        }
        if removed {
            self.tell_holding(&d);
            self.changed("device");
        }
        s.call::<Value>("POST", "/v1/device/done", Some(&outcomes))?;
        Ok(())
    }

    /// Each emulator's save profile, and where it keeps saves here if it's found (D182,
    /// D192): RetroArch's from its settings file, the others' from their own folder, either
    /// as set in Settings (D193).
    fn emulators(&self) -> Vec<(gamerepo_wire::saves::Profile, Option<saves::At>)> {
        let st = self.settings();
        let homes = self.homes.lock().unwrap_or_else(|e| e.into_inner()).clone();
        gamerepo_wire::saves::built_in()
            .into_iter()
            .map(|p| {
                let at = if p.kind == "retroarch" {
                    saves::retroarch(&p, &homes, (!st.retroarch.is_empty()).then(|| Path::new(&st.retroarch))).map(saves::At::RetroArch)
                } else {
                    saves::folder_of(&p, &homes, st.save_folders.get(&p.id).map(Path::new)).map(saves::At::Folder)
                };
                (p, at)
            })
            .collect()
    }

    /// The library's games here, by their files, for their saves (D183): those Go added and
    /// those from elsewhere the library knows.
    fn held_for_saves(&self) -> Vec<saves::Held> {
        let Ok((rows, _)) = self.rows() else { return vec![] };
        rows.into_iter().filter(|r| !r.key.is_empty() && !r.missing && !r.id.starts_with("pc:") && (r.from == "library" || r.from == "known")).map(|r| saves::Held { key: r.key, rom: r.id }).collect()
    }

    /// A sync of saves (D184–D186) in the background, unless one's going on or it's off.
    pub fn sync_saves(&self) {
        if !self.settings().saves || self.server().is_none() {
            return;
        }
        {
            let mut busy = self.saving.lock().unwrap_or_else(|e| e.into_inner());
            if *busy {
                return;
            }
            *busy = true;
        }
        let Some(app) = self.me.upgrade() else { return };
        std::thread::spawn(move || {
            app.changed("saves");
            app.sync_once();
            *app.saving.lock().unwrap_or_else(|e| e.into_inner()) = false;
            app.changed("saves");
        });
    }

    fn sync_once(&self) -> Option<saves::Summary> {
        let found: Vec<(gamerepo_wire::saves::Profile, saves::At)> = self.emulators().into_iter().filter_map(|(p, at)| Some((p, at?))).collect();
        let (Some(s), Ok(d), false) = (self.server(), self.device(), found.is_empty()) else { return None };
        let held = self.held_for_saves();
        // (on Android, the job in the background can't tell whether an emulator's running: it only sends)
        let busy = (self.alone && cfg!(target_os = "android")).then_some(true);
        let heres: Vec<saves::Here> = found.iter().map(|(p, at)| saves::Here { profile: p, at: at.clone(), roms: d.places["roms"].clone(), emulator: p.name.clone(), busy, only: None }).collect();
        Some(saves::sync(&s, &self.data, &heres, &held))
    }

    /// One sync of saves, waited for: the background's (D186). None: nothing to sync (saves
    /// off, not paired, no emulator found).
    pub fn sync_saves_now(&self) -> Option<saves::Summary> {
        if !self.settings().saves || !self.settings().background_saves {
            return None;
        }
        self.sync_once()
    }

    /// The sync in the background set up as Settings say (D186), for this program: on while
    /// it's paired and saves are synced, else taken away; again each time they change.
    /// `real` false only writes systemd's units, in the first home (the stand-in).
    pub fn set_background(&self, program: &Path, real: bool) {
        self.set_background_by(background::By::Program(program.to_path_buf(), real));
    }

    /// The same, set up by `by` (Android's WorkManager: [`background::By::Scheduler`]).
    pub fn set_background_by(&self, by: background::By) {
        *self.background.lock().unwrap_or_else(|e| e.into_inner()) = Some(Background { by, error: String::new(), on: false });
        self.background_again();
    }

    fn background_again(&self) {
        let mut b = self.background.lock().unwrap_or_else(|e| e.into_inner());
        let Some(b) = b.as_mut() else { return };
        let s = self.settings();
        let on = s.saves && s.background_saves && self.server().is_some();
        let done = match &b.by {
            background::By::Program(program, real) => background::set(on, &background::command(program, &self.data), &self.units_dir(*real), *real),
            background::By::Scheduler(by) => by.set(on, &self.data),
        };
        (b.on, b.error) = match done {
            Ok(()) => (on, String::new()),
            Err(e) => (false, format!("{e:#}")),
        };
    }

    fn units_dir(&self, real: bool) -> PathBuf {
        let home = self.homes.lock().unwrap_or_else(|e| e.into_inner()).first().cloned().unwrap_or_default();
        if real {
            background::units_dir(&home)
        } else {
            home.join(".config").join("systemd").join("user")
        }
    }

    /// Settings › Saves and a game's page (D191): the last sync, what each save was synced
    /// as, and where RetroArch's saves were found.
    fn saves_status(&self) -> Value {
        let kept = saves::load(&self.data);
        let emulators = self.emulators();
        let ra = emulators.iter().find_map(|(_, at)| match at {
            Some(saves::At::RetroArch(r)) => Some(r.clone()),
            _ => None,
        });
        let set = self.settings().save_folders;
        let list: Vec<Value> = emulators
            .iter()
            .filter(|(p, _)| p.kind == "folders" && p.roots.contains_key(saves::os()) || set.contains_key(&p.id))
            .map(|(p, at)| {
                let folder = match at {
                    Some(saves::At::Folder(f)) => json!(f),
                    _ => Value::Null,
                };
                json!({ "id": p.id, "name": p.name, "about": p.about, "folder": folder, "set": set.get(&p.id).cloned().unwrap_or_default() })
            })
            .collect();
        let mut games: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for (id, h) in &kept.had {
            if let Some(u) = saves::unit_of(id) {
                let unit = u.id();
                games.entry(u.key.clone()).or_default().push(json!({ "label": u.label(), "state": u.is_state(), "at": h.at, "conflict": kept.last.conflicts.contains(&unit) }));
            }
        }
        json!({
            "on": self.settings().saves,
            "running": *self.saving.lock().unwrap_or_else(|e| e.into_inner()),
            "last": kept.last,
            "retroarch": ra,
            "emulators": list,
            "background": self.background_status(),
            "games": games,
        })
    }

    /// The sync in the background (D186): whether this program can set one up (Windows,
    /// Linux, Android), how, whether it's set up, and what went wrong.
    fn background_status(&self) -> Value {
        let b = self.background.lock().unwrap_or_else(|e| e.into_inner());
        match b.as_ref() {
            Some(Background { by: background::By::Program(_, real), error, .. }) => json!({
                "can": true,
                "how": if cfg!(windows) && *real { "schtasks" } else { "systemd" },
                "set": background::is_set(&self.units_dir(*real), *real),
                "error": error,
                "every": background::EVERY_MINUTES,
            }),
            Some(Background { by: background::By::Scheduler(by), error, on }) => json!({ "can": true, "how": "android", "set": on, "error": error, "every": by.every() }),
            None => json!({ "can": false }),
        }
    }

    /// After PC games are removed (D112): their Steam shortcuts taken out, and the files
    /// each game made itself in its folder (saves, settings), which stay, counted.
    fn after_removal(&self, d: &Device, r: &removing::Removal) -> Vec<(String, usize)> {
        let mut folders = vec![];
        for h in r.held.iter().filter(|h| pcgames::is_pc(&h.key) && r.keys.contains(&h.key)) {
            let _ = pcgames::unshortcut(&self.data, &h.key);
            if let Some(f) = h.files.iter().find(|f| f.place == "pc").and_then(|f| f.path.split('/').next()) {
                folders.push(f.to_string());
            }
        }
        pcgames::left_in(d, &folders).into_iter().filter(|(_, n)| *n > 0).collect()
    }

    /// What the library's told the device holds (best done; it's only shown there).
    fn tell_holding(&self, d: &Device) {
        if let Some(s) = self.server() {
            let _ = s.call::<Value>("PUT", "/v1/device", Some(&d.holding()));
        }
    }

    /// The library's systems to show (those with games; with ES-DE's folder for them on
    /// the device unless *Show every system* is on, C6), each saying if the folder's there.
    fn systems(&self) -> Result<Vec<Value>> {
        let every = self.settings().show_every_system;
        let roms = self.device().ok().map(|d| d.places["roms"].clone());
        let mut out = vec![];
        for x in self.catalogue.systems()?.into_iter().filter(|x| x.games > 0) {
            // PC games go in a folder of their own, made when the first comes
            let there = x.id == pcgames::SYSTEM || roms.as_ref().is_some_and(|r| r.join(&x.folder).is_dir());
            if every || there || roms.is_none() {
                out.push(json!({ "id": x.id, "name": x.name, "folder": x.folder, "games": x.games, "size": x.size, "on_device": there }));
            }
        }
        Ok(out)
    }

    fn found(&self, d: &Device) -> Vec<Found> {
        scan::scan(d, &self.catalogue.systems().unwrap_or_default())
    }

    /// The library's games on the device: those the client added, and those from elsewhere
    /// the library has (identified).
    fn keys_on_device(&self) -> HashSet<String> {
        let Ok(d) = self.device() else { return HashSet::new() };
        // the scan's kept for half a minute, or until the record changes
        let record = std::fs::metadata(d.places["esde"].join("gamerepo").join("device.json")).and_then(|m| m.modified()).ok();
        if let Some((at, r, keys)) = &*self.held.lock().unwrap_or_else(|e| e.into_inner()) {
            if at.elapsed() < Duration::from_secs(30) && *r == record {
                return keys.clone();
            }
        }
        // a game with files gone isn't held: the Library offers it again, to put them back
        let mut keys: HashSet<String> = d.record().games.into_iter().filter(|h| !removing::missing(&d, h) && !removing::partial(&d, h)).map(|h| h.key).collect();
        if let Ok((rows, _)) = self.rows() {
            keys.extend(rows.into_iter().filter(|r| r.from == "known").map(|r| r.key));
        }
        *self.held.lock().unwrap_or_else(|e| e.into_inner()) = Some((std::time::Instant::now(), record, keys.clone()));
        keys
    }

    /// Every game on the device (D100), and those still to be checked against the library.
    fn rows(&self) -> Result<(Vec<OnDevice>, Vec<Found>)> {
        let d = self.device()?;
        let found = self.found(&d);
        let rec = d.record();
        let mut rows = vec![];
        let mut unchecked = vec![];
        let mut seen_keys: HashSet<String> = HashSet::new();
        let held_starts: Vec<(HashSet<String>, &api::Held)> = rec.games.iter().map(|h| (removing::starts(h), h)).collect();
        // a BIOS or device set games share is theirs, not a game of its own
        let shared: HashSet<&str> = rec.games.iter().flat_map(|h| &h.files).filter(|f| f.place == "roms" && !f.needed_by.is_empty()).map(|f| f.path.as_str()).collect();
        for g in found.iter().filter(|g| !shared.contains(g.id.as_str())) {
            let mut media: BTreeMap<String, u64> = BTreeMap::new();
            for m in &g.media {
                *media.entry(m.kind.clone()).or_default() += m.size;
            }
            let mut row = OnDevice { id: g.id.clone(), name: g.name.clone(), system: g.system.clone(), size: g.size, last_played: g.last_played.clone(), play_count: g.play_count, added: g.modified, files: g.files.len(), ..Default::default() };
            if let Some((_, h)) = held_starts.iter().find(|(s, _)| s.contains(&g.id)) {
                seen_keys.insert(h.key.clone());
                row.key = h.key.clone();
                row.from = "library".into();
                row.added = h.added as i64;
                if !h.title.is_empty() {
                    row.name = h.title.clone();
                }
                // the record's media too, by the library's names (those still there)
                let have: HashSet<&str> = g.media.iter().map(|m| m.path.as_str()).chain(g.files.iter().map(|(p, _)| p.as_str())).collect();
                for f in h.files.iter().filter(|f| !have.contains(f.path.as_str()) && removing::there(&d, &f.place, &f.path)) {
                    if f.place == "media" {
                        *media.entry(f.role.clone()).or_default() += f.size;
                    }
                    row.size += f.size;
                }
                row.partial = removing::partial(&d, h);
            } else {
                let size = g.files.first().map(|f| f.1).unwrap_or(0);
                match self.catalogue.identified(&g.id, size, g.modified) {
                    Some(Some(k)) => {
                        row.key = k;
                        row.from = "known".into();
                    }
                    Some(None) => row.from = "elsewhere".into(),
                    None => {
                        row.from = "unchecked".into();
                        unchecked.push(g.clone());
                    }
                }
            }
            row.media = media.into_iter().collect();
            rows.push(row);
        }
        // the record's games ES-DE doesn't list (a system the catalogue doesn't have yet)
        for h in rec.games.iter().filter(|h| !seen_keys.contains(&h.key)) {
            let first = h.files.iter().find(|f| f.place == "roms" && !f.role.is_empty() && f.needed_by.is_empty()).or_else(|| h.files.iter().find(|f| f.place == "roms"));
            let mut media: BTreeMap<String, u64> = BTreeMap::new();
            for f in h.files.iter().filter(|f| f.place == "media") {
                *media.entry(f.role.clone()).or_default() += f.size;
            }
            // a PC game by its folder in the PC games folder
            let pc = h.files.iter().find(|f| f.place == "pc").and_then(|f| f.path.split('/').next()).map(|f| format!("pc:{f}"));
            let missing = removing::missing(&d, h);
            let partial = removing::partial(&d, h);
            rows.push(OnDevice {
                id: pc.or_else(|| first.map(|f| f.path.clone())).unwrap_or_default(),
                key: h.key.clone(),
                from: "library".into(),
                name: h.title.clone(),
                system: h.system.clone(),
                size: if missing { 0 } else { h.files.iter().filter(|f| f.needed_by.is_empty() && removing::there(&d, &f.place, &f.path)).map(|f| f.size).sum() },
                added: h.added as i64,
                media: media.into_iter().collect(),
                files: h.files.len(),
                missing,
                partial,
                ..Default::default()
            });
        }
        Ok((rows, unchecked))
    }

    /// *On this device* (D100): every game, the free space, and the check of games from
    /// elsewhere against the library started for those not checked yet.
    fn on_device(&self) -> Result<Value> {
        let d = self.device()?;
        let (rows, unchecked) = self.rows()?;
        if !unchecked.is_empty() {
            self.start_checking(unchecked);
        }
        let free = fs4::available_space(crate::existing(&d.places["roms"])).unwrap_or(0);
        let size: u64 = rows.iter().map(|r| r.size).sum();
        Ok(json!({ "games": rows, "free": free, "size": size, "checking": self.checking.lock().unwrap_or_else(|e| e.into_inner()).clone(), "removal": removing::pending(&d) }))
    }

    /// Games from elsewhere checked against the library (`POST /v1/identify`), in the
    /// background, each remembered by its path, size and modified time.
    fn start_checking(&self, todo: Vec<Found>) {
        let Some(s) = self.server() else { return };
        {
            let mut w = self.checking.lock().unwrap_or_else(|e| e.into_inner());
            if w.running {
                return;
            }
            *w = Work { running: true, of: todo.len() as u64, ..Default::default() };
        }
        let Some(app) = self.me.upgrade() else { return };
        std::thread::spawn(move || {
            let result = (|| -> Result<()> {
                let d = app.device()?;
                for chunk in todo.chunks(100) {
                    let mut ask = vec![];
                    let mut rows = vec![];
                    for g in chunk {
                        let size = g.files.first().map(|f| f.1).unwrap_or(0);
                        match scan::found(&d, g) {
                            Some(f) => ask.push((g, size, f)),
                            // nothing to tell it by: from elsewhere
                            None => rows.push((g.id.clone(), size, g.modified, None)),
                        }
                    }
                    if !ask.is_empty() {
                        let body: Vec<&api::Found> = ask.iter().map(|(_, _, f)| f).collect();
                        let answer: Vec<Identified> = s.call("POST", "/v1/identify", Some(&body))?;
                        let by_name: HashMap<String, Option<String>> = answer.into_iter().map(|i| (i.name, i.game)).collect();
                        for (g, size, _) in &ask {
                            rows.push((g.id.clone(), *size, g.modified, by_name.get(&g.id).cloned().flatten()));
                        }
                    }
                    app.catalogue.set_identified(&rows)?;
                    app.checking.lock().unwrap_or_else(|e| e.into_inner()).done += chunk.len() as u64;
                    app.changed("device");
                }
                Ok(())
            })();
            {
                let mut w = app.checking.lock().unwrap_or_else(|e| e.into_inner());
                w.running = false;
                w.at = now();
                w.error = match result {
                    Ok(()) => String::new(),
                    Err(e) if queue::is_offline(&e) => "The library can't be reached.".into(),
                    Err(e) => format!("{e:#}"),
                };
            }
            app.changed("device");
        });
    }

    /// Before *Add to queue…* (D99, C9, C22): the games' size, each media kind the library
    /// has for them with its size (those ticked as last time), and the free space.
    fn prepare(&self, keys: &[String], args: &Value) -> Result<Value> {
        let s = self.server().ok_or_else(|| anyhow!("This device isn't paired with a library: pair it in Settings."))?;
        let mut o = self.options();
        if let Some(m) = args.get("media").and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok()) {
            o.media = m;
        }
        if let Some(m) = args.get("manuals").and_then(Value::as_bool) {
            o.manuals = m;
        }
        let d = self.device()?;
        // the games' ticked packs for Atlas too (D222)
        o.packs = d.places.contains_key(packs::PLACE);
        o.packs_left = packs::left_out(&self.data);
        o.guidebooks_left = packs::guidebooks_left(&self.data);
        let plan: Plan = s.call("POST", "/v1/plans", Some(&o.ask(keys)))?;
        let media_kind = |role: &str| role == gamerepo_wire::MANUAL.0 || gamerepo_wire::MEDIA.iter().any(|(k, _, _)| *k == role);
        let games: u64 = plan.files.iter().filter(|f| !media_kind(&f.role) && !packs::is_pack(f)).map(|f| f.size).sum();
        let pack_files: Vec<&gamerepo_wire::File> = plan.files.iter().filter(|f| packs::is_pack(f)).collect();
        let (todo, _) = crate::to_fetch(&d, &plan)?;
        let to_fetch: u64 = todo.iter().map(|&i| plan.files[i].size).sum();
        let names: HashMap<&str, &str> = gamerepo_wire::MEDIA.iter().chain([&gamerepo_wire::MANUAL]).map(|(k, n, _)| (*k, *n)).collect();
        let kinds: Vec<Value> = plan
            .kinds
            .iter()
            .map(|k| json!({ "kind": k.kind, "name": names.get(k.kind.as_str()).copied().unwrap_or(&k.kind), "games": k.games, "size": k.size, "estimated": k.estimated, "ticked": if k.kind == "manual" { o.manuals } else { o.media.contains(&k.kind) } }))
            .collect();
        // the free space where they go: the PC games folder's for PC games only
        let place = if !keys.is_empty() && keys.iter().all(|k| pcgames::is_pc(k)) && d.places.contains_key("pc") { "pc" } else { "roms" };
        let free = fs4::available_space(crate::existing(&d.places[place])).unwrap_or(0);
        // a PC game being unpacked on the library: its size as the list has it
        let waiting: u64 = plan.waiting.iter().filter_map(|k| self.catalogue.game(k)).map(|g| g.size).sum();
        let (games, to_fetch) = (games + waiting, to_fetch + waiting);
        // Atlas's packs folder can be on another drive (in the user's own folder, say): then
        // the packs are counted against its free space, not the games' (`apart`)
        let atlas = d.places.get(packs::PLACE);
        let apart = atlas.is_some_and(|f| !crate::same_drive(f, &d.places[place]));
        let packs_free = atlas.filter(|_| apart).map(|f| crate::free_at(f).unwrap_or(0)).unwrap_or(free);
        let packs = json!({ "count": pack_files.len(), "size": pack_files.iter().map(|f| f.size).sum::<u64>(), "folder": atlas, "apart": apart, "free": packs_free });
        Ok(json!({ "games": keys.len(), "size": games, "kinds": kinds, "to_fetch": to_fetch, "free": free, "left": plan.left, "notes": plan.notes, "unpacking": plan.waiting.len(), "packs": packs }))
    }

    /// Games put in the queue with the media kinds chosen, which are remembered (C22): to
    /// come now (*Download…*), or with `start: false` queued, not started (*Add to queue*,
    /// D114), with the kinds last chosen unless others are given.
    fn add(&self, keys: &[String], args: &Value) -> Result<Value> {
        let start = args.get("start").and_then(Value::as_bool).unwrap_or(true);
        let s = self.settings();
        let media: Vec<String> = args.get("media").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or(s.media.clone());
        let manuals = args.get("manuals").and_then(Value::as_bool).unwrap_or(s.manuals);
        // the ES-DE custom collection they go in too (C16)
        let collection = match s.collection.as_str() {
            "one" => s.collection_name.clone(),
            "came-from" => {
                let id = arg_or::<String>(args, "collection");
                self.catalogue.collections()?.into_iter().find(|c| c.id == id).map(|c| c.name).unwrap_or_default()
            }
            _ => String::new(),
        };
        if start {
            self.update_settings(|x| {
                x.media = media.clone();
                x.manuals = manuals;
            })?;
        }
        let items: Vec<queue::Item> = keys
            .iter()
            .map(|k| {
                let g = self.catalogue.game(k);
                queue::Item {
                    key: k.clone(),
                    title: g.as_ref().map(|g| g.title.clone()).unwrap_or_else(|| k.clone()),
                    system: g.as_ref().map(|g| g.system.clone()).unwrap_or_else(|| k.split('/').next().unwrap_or("").to_string()),
                    media: media.clone(),
                    manuals,
                    collection: collection.clone(),
                    ..Default::default()
                }
            })
            .collect();
        Ok(json!(if start { self.queue.add(items) } else { self.queue.enqueue(items) }))
    }

    /// What starting the queued games takes (D114): each one's size on disc (what's still to
    /// fetch, its media and manual too, and its ticked packs for Atlas), the whole, and the
    /// space free where they go (the ROMs folder's drive, and the PC games folder's and Atlas's
    /// packs folder's when either is on another).
    fn start_summary(&self) -> Result<Value> {
        let items = self.queue.queued();
        let s = self.server().ok_or_else(|| anyhow!("This device isn't paired with a library: pair it in Settings."))?;
        let d = self.device()?;
        let mut base = self.options();
        // the games' ticked packs for Atlas, as the queue asks for them (D222)
        base.packs = d.places.contains_key(packs::PLACE);
        base.packs_left = packs::left_out(&self.data);
        base.guidebooks_left = packs::guidebooks_left(&self.data);
        // one plan for the games asked for with the same choices
        let mut groups: BTreeMap<(Vec<String>, bool, bool), Vec<&queue::Item>> = BTreeMap::new();
        for it in &items {
            groups.entry((it.media.clone(), it.manuals, it.media_only)).or_default().push(it);
        }
        let mut games = vec![];
        let (mut roms, mut pc, mut atlas) = (0u64, 0u64, 0u64);
        let mut counted: HashSet<(String, String)> = HashSet::new();
        let pc_place = |p: &str| matches!(p, "pc" | "pcmedia" | "startmenu");
        for ((media, manuals, media_only), its) in groups {
            let mut o = base.clone();
            (o.media, o.manuals, o.media_only) = (media, manuals, media_only);
            let keys: Vec<String> = its.iter().map(|i| i.key.clone()).collect();
            let plan: Plan = s.call("POST", "/v1/plans", Some(&o.ask(&keys)))?;
            let (todo, _) = crate::to_fetch(&d, &plan)?;
            for it in its {
                // a PC game being unpacked on the library: its size as the list has it
                let size = if plan.waiting.contains(&it.key) {
                    let n = self.catalogue.game(&it.key).map(|g| g.size).unwrap_or(0);
                    pc += n;
                    n
                } else {
                    todo.iter().map(|&i| &plan.files[i]).filter(|f| f.key == it.key).map(|f| f.size).sum()
                };
                games.push(json!({ "id": it.id, "key": it.key, "title": it.title, "system": it.system, "size": size }));
            }
            for f in todo.iter().map(|&i| &plan.files[i]) {
                if counted.insert((f.place.clone(), f.path.clone())) {
                    *if packs::is_pack(f) {
                        &mut atlas
                    } else if pc_place(&f.place) {
                        &mut pc
                    } else {
                        &mut roms
                    } += f.size;
                }
            }
        }
        let mut needs: Vec<(&str, &Path, u64)> = vec![("roms", &d.places["roms"], roms)];
        if pc > 0 && d.places.contains_key("pc") {
            needs.push(("pc", &d.places["pc"], pc));
        }
        if atlas > 0 && d.places.contains_key(packs::PLACE) {
            needs.push((packs::PLACE, &d.places[packs::PLACE], atlas));
        }
        Ok(summary_of(games, atlas, &crate::rooms(&needs, crate::same_drive, |p| crate::free_at(p).unwrap_or(0))))
    }

    /// The room for packs coming to Atlas's packs folder (Maps and guides' Install, a game's
    /// *Download its ticked packs*): the folder, and the space free on its drive (None: it
    /// can't be read).
    fn packs_room(&self) -> (PathBuf, Option<u64>) {
        let folder = self.packs_folder(&self.home());
        let free = crate::free_at(&folder);
        (folder, free)
    }

    /// Media added on its own to a game on the device (D102): one the client added, or one
    /// from elsewhere the library has (whose files the record then takes in).
    fn add_media(&self, id: &str, key: &str, kinds: &[String]) -> Result<Value> {
        let (rows, _) = self.rows()?;
        let row = rows.iter().find(|r| (!id.is_empty() && r.id == id) || (!key.is_empty() && r.key == key)).ok_or_else(|| anyhow!("That game isn't on this device."))?;
        if row.key.is_empty() {
            bail!("The library doesn't have {}, so it has no pictures or manuals for it.", row.name);
        }
        // the game's files as the device has them, so its media's named for them (and a
        // game from elsewhere is taken into the record with them)
        let d = self.device()?;
        let found = self.found(&d);
        let adopt: Vec<HeldFile> = match found.iter().find(|g| g.id == row.id) {
            Some(g) => g.files.iter().map(|(p, size)| HeldFile { place: "roms".into(), path: p.clone(), size: *size, role: "rom".into(), ..Default::default() }).collect(),
            None if row.from == "known" => bail!("{} isn't on this device any more.", row.name),
            None => vec![],
        };
        let item = queue::Item {
            key: row.key.clone(),
            title: row.name.clone(),
            system: self.catalogue.game(&row.key).map(|g| g.system).unwrap_or_else(|| row.system.clone()),
            media: kinds.iter().filter(|k| *k != gamerepo_wire::MANUAL.0).cloned().collect(),
            manuals: kinds.iter().any(|k| k == gamerepo_wire::MANUAL.0),
            media_only: true,
            adopt,
            ..Default::default()
        };
        Ok(json!(self.queue.add(vec![item])))
    }
}

/// Start downloads…' summary (D114): the games, the whole, the bytes of their packs for Atlas
/// in it, each drive's room (what's coming to it, its free space and how much more it needs),
/// and how much more is needed in all (0: there's room).
fn summary_of(games: Vec<Value>, packs: u64, rooms: &[crate::Room]) -> Value {
    let places: Vec<Value> = rooms.iter().map(|r| json!({ "what": r.what, "folder": r.folder, "size": r.size, "free": r.free, "short": r.short() })).collect();
    let short: u64 = rooms.iter().map(crate::Room::short).sum();
    json!({ "games": games, "size": rooms.iter().map(|r| r.size).sum::<u64>(), "packs": packs, "places": places, "short": short })
}

/// The device's name, as the library shows it until it's named in Settings.
pub fn device_name() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).ok().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "Game Repo Go".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Start downloads…' summary: the packs on a drive of their own are a place of their own,
    /// and what they're short of counts in the whole.
    #[test]
    fn the_start_summary_counts_the_packs_against_their_own_drive() {
        let rooms = [
            crate::Room { what: "roms".into(), folder: PathBuf::from("/a/ROMs"), size: 900, free: 1000 },
            crate::Room { what: packs::PLACE.into(), folder: PathBuf::from("/b/Atlas/Packs"), size: 400, free: 300 },
        ];
        let v = summary_of(vec![json!({ "id": 1 })], 400, &rooms);
        assert_eq!((v["size"].as_u64(), v["packs"].as_u64(), v["short"].as_u64()), (Some(1300), Some(400), Some(100)));
        let places: Vec<(&str, u64, u64)> = v["places"].as_array().unwrap().iter().map(|p| (p["what"].as_str().unwrap(), p["size"].as_u64().unwrap(), p["short"].as_u64().unwrap())).collect();
        assert_eq!(places, [("roms", 900, 0), ("atlas", 400, 100)]);
    }
}
