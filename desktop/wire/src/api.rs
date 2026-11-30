//! Game Repo Server's API (docs/PLAN.md, "Phase 9a design", D91–D95): what each request
//! sends and gets back, as JSON over HTTPS under `/v1/`, and the record a device keeps of
//! what it holds. The server and the clients both use these types, so they can't drift.

use serde::{Deserialize, Serialize};

/// The API's version: a client refuses a server with a newer one ("update the client").
pub const API: u32 = 1;

/// The DNS-SD service a server announces on the home network (D91).
pub const SERVICE: &str = "_gamerepo._tcp.local.";

/// The port a server listens on unless it's set otherwise.
pub const PORT: u16 = 47210;

/// Files sent to one device at once, at most (D95); a client fetches three at a time.
pub const DOWNLOADS: usize = 4;

/// `GET /v1/info`, the one request needing no token.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Info {
    /// The server's own id, kept from its first start
    pub server: String,
    /// The library's name
    pub library: String,
    /// Game Repo Server's version
    pub version: String,
    pub api: u32,
}

impl Info {
    /// The TXT record a server announces with DNS-SD (D91), as key and value.
    pub fn txt(&self) -> Vec<(String, String)> {
        vec![
            ("id".into(), self.server.clone()),
            ("library".into(), self.library.clone()),
            ("version".into(), self.version.clone()),
            ("api".into(), self.api.to_string()),
        ]
    }

    /// An announcement's TXT record read back. None: not a Game Repo Server's.
    pub fn from_txt(txt: &[(String, String)]) -> Option<Self> {
        let get = |k: &str| txt.iter().find(|(key, _)| key.eq_ignore_ascii_case(k)).map(|(_, v)| v.clone());
        Some(Self { server: get("id")?, library: get("library").unwrap_or_default(), version: get("version").unwrap_or_default(), api: get("api")?.parse().ok()? })
    }
}

/// `POST /v1/pair`: the six-digit code the server shows, with the device's name and kind.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PairAsk {
    pub code: String,
    pub name: String,
    /// android | windows | linux | steamdeck | test
    pub kind: String,
}

/// The answer to a pairing: the token every later request carries.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Paired {
    pub token: String,
    /// The device's id on the server
    pub device: String,
    pub server: String,
}

/// An error, as every request that fails answers.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Problem {
    pub error: String,
}

/// `GET /v1/systems`: a system with games.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct System {
    pub id: String,
    pub name: String,
    /// Its folder in ES-DE's ROMs folder
    pub folder: String,
    pub games: u64,
    pub size: u64,
    /// The extensions of the files ES-DE lists as its games (`GET /v1/systems?all=1`), so
    /// a device tells its games from what's beside them (D100)
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extensions: Vec<String>,
}

/// `GET /v1/collections`: a collection, with its groups (D75).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub games: u64,
    pub size: u64,
    pub groups: Vec<Group>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Group {
    /// "" for the first, the collection's own
    pub id: String,
    pub name: String,
    pub games: u64,
    pub size: u64,
}

/// A game as the list gives it.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Game {
    /// The Library's key (`<system>/<DAT name>`; a game on several discs, its first disc's)
    pub key: String,
    pub system: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i64>,
    /// Its files' size (every disc's, for a game on several)
    pub size: u64,
    /// The media kinds it has (cover, screenshot, manual…)
    pub media: Vec<String>,
    /// Its picture as `GET /v1/pictures/<key>/<kind>`'s kind; none: no picture
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// Its discs, for a game on several (D94)
    #[serde(skip_serializing_if = "is_zero")]
    pub discs: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// `GET /v1/games`: a page of games.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Page {
    pub items: Vec<Game>,
    pub total: u64,
    pub offset: u64,
    /// The catalogue's change marker now (for `GET /v1/changes?since=`)
    pub rev: i64,
}

/// `GET /v1/changes?since=`: the games changed since a marker and the keys gone, a page at
/// a time (`more`: ask again with `offset` moved on).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Changes {
    pub items: Vec<Game>,
    pub gone: Vec<String>,
    pub rev: i64,
    pub more: bool,
}

/// `POST /v1/plans`: what a device asks for (D93).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PlanAsk {
    /// The games' keys
    pub games: Vec<String>,
    /// The media kinds wanted (cover, screenshot…)
    pub media: Vec<String>,
    pub manuals: bool,
    /// The details put in the gamelist (description, developer…; empty: the layout's)
    pub fields: Vec<String>,
    /// The device's longest screen side: pictures larger are made smaller (0: as they are)
    pub size: u32,
    /// The layout (empty: the built-in `esde`)
    pub layout: String,
    /// An ES-DE custom collection they're put in too (empty: none)
    pub collection: String,
    /// The BIOS files their systems need, those the library has (D40)
    pub bios: bool,
    /// Only the games' media and manuals, for games the device has already (D102)
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub media_only: bool,
    /// Games the device has under names of its own (a game from elsewhere the library knows,
    /// D102): each game's key and its path in the device's ROMs folder, so its media and
    /// entry are named for the device's file
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub named: Vec<(String, String)>,
    /// PC games' pictures for Steam's grid too (a device that puts them in Steam, D112)
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub steam_art: bool,
    /// Each game's RetroArch cheats, for a device that knows RetroArch's cheats folder (its
    /// place `cheats`, D200)
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cheats: bool,
    /// The emulators whose folders the device knows (its places `textures-<emulator>`), for
    /// the games' texture packs (D204); empty: none
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub textures: Vec<String>,
    /// PC games installed with their ticked mods over them (D205)
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mods: bool,
    /// The mods a device picked for a PC game (its key, and the mods' names), in place of
    /// the library's ticks (D209); with `mods` or not
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mod_picks: Vec<(String, Vec<String>)>,
    /// Each game's packs of maps and guides for Atlas (D222), for a device that puts them in
    /// Atlas's packs folder (its place `atlas`)
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub packs: bool,
    /// Only the games' packs, for games the device has already (a pack ticked on its page)
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub packs_only: bool,
    /// The packs a device left out of a game (its key, and their `packId`s), unticked on the
    /// game's page
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub packs_left: Vec<(String, Vec<String>)>,
    /// Packs of maps and guides asked for on their own, by their `packId`s, with no game
    /// (Game Repo Go's Maps and guides, D225): each into Atlas's packs folder (place
    /// `atlas`), its plan's file with no game's key. Only with `games` empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pack_ids: Vec<String>,
    /// The guidebooks a device left out of a game's pack of guidebooks (D237): the game's key,
    /// and their ids (`Guidebook::id`), unticked on the game's page. The pack sent has the
    /// others.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub guidebooks_left: Vec<(String, Vec<String>)>,
}

/// A pack of a game's maps and guides for Atlas (D222), as `GET /v1/games/<key>` lists it
/// (`packs`), from its description (`atlaspack.json`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Pack {
    /// Its `packId`: the same every time it's written again
    pub pack_id: String,
    /// The game's title it's for, else the pack's own title, else its file's name
    pub title: String,
    /// The site it was read from (`source.name`, else `source.importer.title`), for a pack
    /// read from a site (or one that doesn't say its sort)
    pub source: String,
    /// For a map made in an Atlas app or by Atlas Map Maker, the app it was made in: "Atlas"
    /// (Atlas Importer's maps too) or "Atlas Map Maker"
    #[serde(skip_serializing_if = "String::is_empty")]
    pub made_in: String,
    /// The sort of pack, in one word: the pack's own `source.origin` when it says it (Atlas
    /// 0.25.0, D231), else by the contract's rule: site | made-in-atlas | map-maker | app (one
    /// that came with an app) | guidebooks (a pack of guidebooks) | magazines (a magazine's
    /// issues, Atlas 0.29.0, D245); empty when it doesn't say
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sort: String,
    /// It carries the maker's own things (`mine`), in plain words: "With your own locations
    /// and notes"
    #[serde(skip_serializing_if = "String::is_empty")]
    pub own_things: String,
    /// Its file's name and size
    pub file: String,
    pub size: u64,
    /// Its maps, locations, and guides' and wiki pages (0: none, or not said)
    pub maps: u64,
    pub locations: u64,
    pub guide_pages: u64,
    pub wiki_pages: u64,
    /// Its video guides' pages, each one video (pack format 12): said as "N videos", not in
    /// `guide_pages`
    #[serde(default)]
    pub video_pages: u64,
    /// It holds 3D maps (pack format 11, Atlas 0.31.0): such a pack can be hundreds of
    /// megabytes. Shown as a "3D" mark on Game Repo Go's pages
    #[serde(default)]
    pub has_3d: bool,
    /// It holds video guides (pack format 12, Atlas 0.38.0), whose files can be many gigabytes
    /// each. Shown as a "Video" mark; Game Repo Go never fetches a video, its poster or its
    /// page because a pack names it: it's in the pack, sent whole
    #[serde(default)]
    pub has_video: bool,
    /// overview | standard | full
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
    /// When its content last changed (`pack.updated`)
    #[serde(skip_serializing_if = "String::is_empty")]
    pub updated: String,
    /// Made for your own use only (`personalUse`)
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub personal_use: bool,
    /// Why Game Repo can't read it (a newer format): it's sent as it is all the same, since
    /// the Atlas on the device may be newer
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
    /// For a game's pack of guidebooks (sort `guidebooks`, D237), each guidebook the library
    /// holds for it, with its size, for a tick of its own on the game's page
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub guidebooks: Vec<Guidebook>,
    /// For a magazine's pack (sort `magazines`, D247): how many issues it holds (its pages are
    /// `guide_pages` once it's made)
    #[serde(skip_serializing_if = "is_none_u64")]
    pub issues: u64,
}

fn is_none_u64(n: &u64) -> bool {
    *n == 0
}

/// A guidebook in a game's pack of guidebooks (D237): a published guide in one file.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Guidebook {
    /// Its id in the game's set: its file's name in the library
    pub id: String,
    pub title: String,
    /// pdf | cbz | cbr (a CBR goes to Atlas made a CBZ)
    pub kind: String,
    pub pages: u64,
    /// Its file's size
    pub size: u64,
    /// Its text is read, so Atlas can search it
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub text: bool,
    /// Why it can't go to Atlas (the contract's bounds); it's left out of the pack
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cannot_go: String,
}

/// `GET /v1/packs` (D225): every pack of maps and guides the library holds that Game Repo can
/// read, linked to a game or not (`No game yet` too), for Game Repo Go's Maps and guides,
/// where each can be put in Atlas's packs folder on its own.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PackList {
    pub items: Vec<LibraryPack>,
    /// Pack files Game Repo can't read (damaged, or a newer format), left out of the list:
    /// one linked to a game still goes with the game as it is (D222)
    pub unreadable: u64,
}

/// A pack the library holds, as `GET /v1/packs` lists it: what a game's page shows of it
/// (`Pack`), and what it's grouped and found by.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LibraryPack {
    #[serde(flatten)]
    pub pack: Pack,
    /// When its file was written (`exportedAt`), beside `pack.updated` (`pack.updated`):
    /// which of two files of a pack is newer goes by both (`packs::newer`)
    #[serde(skip_serializing_if = "String::is_empty")]
    pub exported_at: String,
    /// The title it's grouped under: the library's title of the game it's linked to, else
    /// the game its description names (`game.title`), else its folder's name (`No game yet`)
    pub group: String,
    /// The system it's for, in words, when known: its game's, else its description's
    /// (`game.system`)
    #[serde(skip_serializing_if = "String::is_empty")]
    pub system: String,
    /// The library's games it's linked to
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub games: Vec<PackGame>,
    /// Where its picture is fetched (`/v1/packs/<packId>/cover?v=<mark>`, the mark changing
    /// with its file); empty: it has none
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cover: String,
}

/// A game a pack is linked to in the library.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PackGame {
    /// The catalogue's key (empty: the game isn't one the server gives devices, such as one
    /// the library has only some files of)
    pub key: String,
    /// Its title in the library
    pub title: String,
    /// Its system, in words
    pub system: String,
}

/// A media kind's size for the games asked for, asked for or not (C13, D88), so a device
/// can show them before the user picks.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct KindSize {
    pub kind: String,
    /// The games with one
    pub games: u64,
    pub size: u64,
    /// Pictures not asked for are reckoned at the device's size, not made
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub estimated: bool,
}

/// `PUT /v1/device`: what a device holds, said when it connects (S3).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Holding {
    pub games: u64,
    pub size: u64,
    /// Free space where its games go
    pub free: u64,
}

/// `POST /v1/identify`: files on a device (C18), each by name and size with its CRC32s (a
/// ZIP's members' from its directory) or a CHD's SHA-1 from its header.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Found {
    pub name: String,
    pub size: u64,
    /// Each ROM's CRC32 and size (a loose file's own, a ZIP's members')
    pub crcs: Vec<(String, u64)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chd_sha1: Option<String>,
}

/// The library's game for a file found, if one.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Identified {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game: Option<String>,
}

/// What a device holds from the server, kept at `ES-DE/gamerepo/device.json` (D93): each
/// game with its files, so it can be removed with them, and the sets games share kept
/// while one needs them.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Record {
    pub format: u32,
    pub server: String,
    pub games: Vec<Held>,
}

/// A game a device holds.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Held {
    pub key: String,
    pub title: String,
    pub system: String,
    /// When it was added (seconds since 1970)
    pub added: u64,
    pub files: Vec<HeldFile>,
    /// Its entries in the gamelists (the list's place and path, and the entry's path)
    pub entries: Vec<(String, String, String)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct HeldFile {
    pub place: String,
    pub path: String,
    pub size: u64,
    pub sha1: String,
    pub role: String,
    /// For a BIOS set or device another game may need too: the games that need it
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub needed_by: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_servers_announcement_reads_back() {
        let info = Info { server: "srv-1".into(), library: "Retro & More".into(), version: "0.6.0".into(), api: API };
        assert_eq!(Info::from_txt(&info.txt()), Some(info));
        assert_eq!(Info::from_txt(&[("id".into(), "x".into())]), None, "no API: not ours");
    }
}
