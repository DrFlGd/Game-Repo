# Game Repo — Project Plan

> Draft 2, 2026-10-16. Draft 1 proposed the features and asked ten questions; this draft
> records Jerred's answers (section 10) and the stack they led to (section 5). Open items
> are in section 11. As in Model Library, this file is the plan of record: each phase gets
> a design section before code and a notes section after.

## 1. What we are building

A Windows desktop application for organising a personal video game library:

1. **Audit** large ROM sets against reference `.dat` files (No-Intro, Redump, TOSEC, MAME,
   FBNeo…) and report what is present, missing, misnamed, duplicated or unknown.
2. **Build collections** from those sets using rules (region, language, 1G1R, categories,
   hand-picked lists) and **export** them into the layout ES-DE expects.
3. **Import PC games** (zipped games, GOG/other installers, ISOs, loose folders) into a
   single, predictable file structure with a manifest per game, and hand them to Steam.
4. **Scrape and store metadata and media** (box art, screenshots, descriptions, release
   data…) from configurable online sources such as ScreenScraper (the service behind
   Skraper), LaunchBox GamesDB and IGDB, and write it out where ES-DE and Steam read it.
5. **Attach documents** to a game: instruction books, game guides, posters, maps, box and
   cartridge scans, soundtracks, and anything else the user keeps with it; view them in
   the app and export manuals where ES-DE shows them. (Added by Jerred, 2026-10-16.)
6. **Compress, decompress and convert** game files between the common formats: zip, 7z
   and rar archives; CHD for disc images; RVZ for GameCube/Wii; CSO/ZSO for PSP; with
   every conversion verified against the DAT before an original is touched. (Added by
   Jerred, 2026-10-16.)

Everything is driven from one local index of the user's files by hash, so each feature
builds on the same core: *know every file you have, what it is, and what it should be
called.*

### Non-goals (for now)

- Not an emulator or a game launcher. We organise; ES-DE and Steam launch.
- Never downloads game content. DAT files and metadata only.
- No multi-user/cloud sync. Single library, single owner. (Serving games to the
  owner's own devices on the home network is in scope: 3.10.)
- Linux and server builds: keep the code portable, but nothing is built or tested there
  until Windows is done (decision D3).

---

## 2. Core concepts

| Concept | Meaning |
|---|---|
| **Library root** | A folder the app indexes (e.g. `D:\ROMs`, `\\nas\games`). Many roots allowed. |
| **File** | Any file under a root. Stored with path, size, mtime and hashes (CRC32, MD5, SHA1; SHA256 optional). Archive members (`game.zip/rom.bin`) are files too, with a parent reference. |
| **Platform** | A system such as `snes`, `psx`, `pc`. One canonical id per platform (ES-DE's system names), plus aliases used by DAT groups and scrapers (`Nintendo - Super Nintendo Entertainment System`, ScreenScraper id 4…). |
| **DAT** | A reference list for one platform from one source (e.g. *No-Intro SNES 2026-10-01*). Parsed into **DAT games** and **DAT ROMs** (expected name, size, hashes, parent/clone, region/language flags). |
| **Match** | A File ↔ DAT ROM link established by hash. The basis of audit, rename and export. |
| **Game** | The user-facing entity: a title on a platform, possibly with several ROM/disc files, plus metadata and media. A DAT game becomes a Game when matched; PC imports are Games without a DAT. |
| **Document** | A file the user keeps with a Game that isn't the game itself: a manual, guide, poster, map, scan, soundtrack, readme. Has a kind, a title, and lives in the Game's own folder (3.8). |
| **Storage format** | How a game's files are stored on disk for a platform: raw (`.bin/.cue`, `.iso`), an archive (`.zip`, `.7z`), or a compressed image (`.chd`, `.rvz`, `.cso`). Each platform has a preferred one, and conversion moves between them (3.9). |
| **Collection** | A saved rule set (or manual list) that selects Games; can be exported to a target layout. |
| **Provider** | A metadata/media source with its own matching and rate-limit rules. |
| **Job** | Any long-running operation (scan, audit, export, scrape). Runs in the background, reports progress, can be stopped and resumed. |

---

## 3. Feature modules

### 3.1 Library scanner & hasher

- Walk every library root; detect new/changed/deleted files by `(path, size, mtime)` so
  rescans are incremental. A folder watcher (`notify`, as in Model Library) picks up
  changes made outside the app.
- Hash files in parallel with a bounded worker pool (disk-bound, so pool size ≈ 2–4 per
  physical drive, configurable). **One read computes every hash** (CRC32, MD5, SHA1, and
  SHA256 when asked) so a 2 TB set is read once, not three times.
- **Archives**: look inside `.zip`, `.7z`, `.rar`. Zip central directories already store
  CRC32 + uncompressed size, so a *quick* audit can match zips against DATs without
  decompressing; *deep* mode decompresses to compute MD5/SHA1 and verify. 7z and RAR are
  read through the same crates Model Library uses (solid archives are unpacked once into
  the data folder's cache).
- **Headered ROMs**: No-Intro hashes are usually of the *headerless* data. Detect common
  headers (iNES/NES 16 B, FDS 16 B, Atari 7800 A78 128 B, Lynx LNX 64 B, SNES copier
  512 B…) using No-Intro's header definition XMLs and record both headered and headerless
  hashes.
- **Disc images**: `.cue/.bin`, `.iso`, `.gdi`, `.chd`, `.rvz`, `.cso`. Redump DATs hash
  the raw tracks, so a compressed image is matched by the hash of what it *decompresses
  to*: a CHD by the data SHA1 in its header (confirmed with `chdman verify` on demand),
  an RVZ by `dolphin-tool verify`, a CSO by decompressing it in a stream. The index
  records both the container's own hash and the decompressed hash, so audits treat a
  verified CHD as the Redump game it holds.
- Store results in the index (section 4). The hash cache is keyed on content, so moving or
  renaming a file does not force a rehash.

### 3.2 DAT management

- Import **Logiqx XML** (No-Intro, Redump, TOSEC, FBNeo), **ClrMamePro text** DATs and
  **MAME `-listxml`** output. Keep every imported version; audits reference a specific DAT
  version so results are reproducible.
- Parse parent/clone (`cloneof`), region, language, and the usual name tags (`(USA)`,
  `(Rev 1)`, `(Beta)`, `(Proto)`, `(Demo)`, `[BIOS]`, `(Unl)`…) into structured fields so
  collection rules don't need regexes.
- Map each DAT to a platform via a maintained alias table; prompt the user when a DAT's
  header name is unknown.
- Updates are manual file drops at first (No-Intro requires a login to download; Redump
  and FBNeo publish direct URLs that can be automated later).

### 3.3 Audit

- For each platform: match Files to DAT ROMs by hash (SHA1 → MD5 → CRC32+size, in that
  order of confidence). Produce the classic report:
  **Have / Missing / Unknown / Misnamed / Bad dump (wrong hash) / Duplicate**, plus a
  completeness percentage overall and per parent-only ("1G1R complete").
- **Fixdat export**: a DAT containing only the missing entries, usable with other tools.
- **Rename / rebuild** (decision D5). Three modes, chosen explicitly each time, each
  with a dry-run preview first:
  1. **Leave the originals** (the default): build the sorted set as copies or hardlinks
     in an output folder; nothing under the library roots changes.
  2. **Rename in place**: originals are renamed to the convention where they are.
  3. **Move into the library**: originals are moved into the common library folder,
     nested by platform (`<Library>/<Platform>/<Game Name>.<ext>`, or a folder per game
     for multi-file games), and renamed on the way.
  Modes 2 and 3 are journalled so every move can be undone (Model Library's journal
  pattern), and nothing is removed until the moved or renamed file has been read back
  and hashed.
- **The naming convention is a Settings option**, per platform: DAT names as they are
  (the default), or a template built from the DAT fields (`{name}`, `{region}`,
  `{languages}`, `{revision}`, `{ext}`…) with a choice of flat files or a folder per
  game, so a user who keeps `SNES/Chrono Trigger (USA)/` layouts can say so once.
- Optional canonical zipping of sorted output (TorrentZip-style deterministic archives) so
  files hash identically to other collectors' sets.
- Arcade sets (MAME/FBNeo) need merged/split/non-merged logic, BIOS/device dependencies
  and CHD disks. This is scoped as a later phase (see §7 and D4).

### 3.4 Collections & export

- A collection is a saved query over Games:
  - filters: platform(s), DAT source, region priority list, languages, exclude
    beta/proto/demo/unlicensed, include BIOS, categories (where the DAT provides them),
    name/regex, metadata fields (genre, year, rating, players) once scraped;
  - **1G1R**: pick one ROM per parent/clone group using region, language and revision
    priority;
  - manual additions/removals, and imported lists (a text file of names, another DAT, a
    RetroAchievements-supported list, etc.).
- Collections are live (re-evaluated against the current library) but can be frozen into
  a snapshot for a given export.
- **Export targets** (decision D7: ES-DE and Steam first):
  - **ES-DE**: `ROMs/<system>/<Game Name>.<ext>` with ES-DE's system folder names,
    `ES-DE/gamelists/<system>/gamelist.xml`, and media under
    `ES-DE/downloaded_media/<system>/<type>/` (covers, backcovers, 3dboxes, screenshots,
    titlescreens, marquees, fanart, videos, manuals, miximages…). A game's manual
    document goes to `manuals/`, a poster or map can be sent as `fanart`. Also ES-DE
    custom collections (`.cfg` lists) so a Game Repo collection shows up as one in ES-DE.
    The export can convert on the way out (3.9): a collection exported for an emulator
    that wants CHD gets CHD, whatever the library stores.
  - **Steam**: PC games (and, optionally, emulated games via a configurable launcher
    command, the way Steam ROM Manager does it) added as non-Steam shortcuts in
    `userdata/<id>/config/shortcuts.vdf`, with grid/hero/logo/icon artwork written to
    `userdata/<id>/config/grid/`. Written only while Steam is closed, with a backup of
    the previous `shortcuts.vdf`.
  - a plain folder tree with DAT names, for anything else.
  - Later (M8): RetroArch playlists, Pegasus, Playnite, LaunchBox.
- Export modes: copy, hardlink (same volume, zero extra space), symlink, or zip/unzip on
  the fly. Every export is verified by re-hashing the written files and recorded so it can
  be diffed and re-synced later.

### 3.5 PC game import

- An **inbox** folder (or drag-and-drop in the window). Each item is classified:
  archive (`.zip/.7z/.rar`), installer (`setup.exe`, InnoSetup, GOG `setup_*.exe` +
  `.bin` parts, MSI), disc image (`.iso`), or loose folder.
- Identification, best effort in this order:
  1. GOG installers → `innoextract --gog-game-id` gives the GOG product id → GOG product
     API gives title/year/slug;
  2. Steam-style `steam_appid.txt` / depot manifests if present;
  3. filename parsing (`Title (Year) [Source] v1.2.3`) with a user confirmation step;
  4. the **Identify** dialog (below), searching online sources;
  5. manual entry.
- **Add a game… and Identify (D24, Jerred 2026-10-17).** One game can be added on its own,
  from the window or `gamerepo-cli add <path>`: a ROM, a disc (any of its files, or its
  CHD/RVZ/CSO), or a PC archive, installer or folder. A ROM or disc is hashed and matched
  against the DATs; a match goes into the library the way Organise places games (copies
  or hardlinks by default, D5). A PC game goes through the import above. A game nothing
  recognises opens **Identify**: a search box filled in from the file name, the system
  (an existing one or a new one, as in the DAT question), and results from the sources
  in their order, each with title, year, system, cover and where it came from. Picking
  one stores the provider's id in `game.json` and pulls its details (and, from Phase 5,
  its media); "None of these" falls back to manual entry. The same dialog is how any
  game, including one already in the library, is re-identified, and in Phase 5 it is the
  review queue for weak matches. Sources come in by how easy they are to integrate:

  | Order | Source | Covers | Needs | Phase |
  |---|---|---|---|---|
  | 1 | Steam store search | PC | nothing | 4 |
  | 2 | GOG catalogue | PC | nothing | 4 |
  | 3 | LaunchBox GamesDB (offline `Metadata.zip`) | every system | nothing; one download, searched locally | 4 |
  | 4 | ScreenScraper (Skraper's source) | every system, by ROM hash first | the user's account; the app's developer id, which ScreenScraper grants on request | 5 |
  | 5 | IGDB | every system | the user's own Twitch developer app (free) | 5 (from 8) |
  | 6 | TheGamesDB | every system | an API key (free, on request) | 5 (from 8) |
  | 7 | MobyGames | every system | an API key; no longer free | dropped (Jerred, 2026-10-18) |

  The order a user sees is a Settings choice (D8); a source without its key is offered
  greyed out with a link to Settings. Since D138 ScreenScraper comes first in the default
  order, before Steam and GOG.
- Organised into a common structure (decision D6):

  ```
  PC/
    <Title> (<Year>)/
      install/     installer(s) or the game archive, untouched
      extracted/   optional unpacked copy (off by default)
      patches/     updates, DLC, fixes
      extras/      the user's own documents: manuals, soundtracks, wallpapers
      game.json    manifest: title, year, source (GOG/Steam/retail), version,
                   files with sizes + SHA1, provider ids, installed-at path,
                   import date
  ```

  Scraped media and manuals for a PC game live with every other game's in
  `_library/games/pc/<Title> (<Year>)/media/`, not in the game's folder (Jerred,
  2026-10-16), so the game folder holds only what the user put there.

- A game that has been installed (by the user, or later by the app running the installer)
  records its launch executable in `game.json`, which is what the Steam export needs.
- Duplicate detection by hash across the whole library; version bumps (a newer GOG
  installer for an existing game) go into the existing folder and the manifest records
  both.

### 3.6 Metadata & media scraping

- **Providers** behind one interface (`identify(game) → candidates`, `fetch(candidate) →
  metadata + media URLs`), each with its own credentials, rate limiter and cache. Decision
  D8: every provider is **configurable in Settings** (on/off, credentials, priority order,
  which media types to take from it); none is assumed, and the app works with none.
  - **LaunchBox GamesDB** — offline `Metadata.zip` (XML). No account, no rate limit; a
    good first provider and fallback.
  - **ScreenScraper.fr** — the service Skraper uses. Supports lookup by ROM hash
    (CRC/MD5/SHA1), which makes it the most accurate for ROM sets. Needs a user account
    and per-application developer credentials; thread limits depend on account level.
  - **IGDB** (Twitch developer app), **TheGamesDB** (API key), **MobyGames** (API key),
    **GOG / Steam store** for PC titles (no key needed for basic data).
  - Every provider also answers the **Identify** dialog's searches (3.5, D24), in the
    order of the table there.
- Matching strategy: hash lookup when a provider supports it → exact name match within
  the platform → fuzzy name match with a confidence score. Low-confidence matches queue
  for review instead of being written silently.
- Stored locally: structured metadata (title, alt titles, description, developer,
  publisher, release date, genres, players, rating, provider ids) and media files
  (box front/back/3D, screenshot, title screen, marquee, wheel/logo, video, manual) under
  `_library/games/<platform>/<game>/media/` (D13). Everything is cached so re-exports
  never re-download.
- Written out through the exporters above (`gamelist.xml` + ES-DE media folders, Steam
  grid artwork).
- Providers that offer manuals (ScreenScraper does) save them as documents of kind
  *manual* (3.8), marked as scraped so a user's own copy is never overwritten.
- **The library holds everything; an export takes a subset** (Jerred, 2026-10-17). The
  library is meant to be the complete set of metadata and media, and an export picks
  what it carries:
  - **What is scraped** is chosen per scrape and saved as the default: which fields,
    which media types (and from which provider each, in priority order), which regions
    and languages to prefer, and whether to replace, fill gaps only, or skip games that
    already have something.
  - **What is scraped for**: the games in the library, a platform, a collection, or a
    **whole DAT**, including the games it lists that aren't in the library yet.
    ScreenScraper looks games up by the hashes a DAT records, so a DAT's media can be
    gathered before the ROMs are, and it's there when they arrive.
  - **What an export writes** is chosen in the export: which media types, which fields
    in the gamelist, whether to include manuals and other documents, and image sizes
    (a handheld's SD card wants small images). The choice is remembered per export, and
    device profiles (3.10) start from defaults that suit the device.

### 3.7 User interface

Pages (Preact + htm islands, the Model Library shell; see §5):

- **Home** — per-platform completeness bars, recent jobs, inbox count.
- **Library** — searchable/filterable grid or list of Games with media thumbnails; the
  Model Library browser views.
- **Audit** — per-platform report with Have/Missing/Unknown tabs, fixdat and rename
  actions.
- **Collections** — rule builder with live counts, export wizard.
- **Import** — PC game identification review (the Model Library sorting workspace, with
  installers and archives instead of STLs).
- **Scraper** — provider setup, queue, review of low-confidence matches.
- **Jobs** in the status bar — progress, log, Stop; the Model Library job pattern.
- **Game page** — a game's details, media, its documents (viewed in the side viewer) and
  its files with their storage format and Convert actions.
- **Settings** — roots, platforms/aliases, preferred storage format per platform,
  external tools (`chdman`, `dolphin-tool`, `maxcso`, `innoextract`, `7z`), providers and
  their credentials, ES-DE and Steam folders.

Everything the UI can do, the CLI can do (`gamerepo-cli scan|dat|audit|export|import|
scrape|convert|docs|serve`), which also keeps the core testable without the window.

### 3.8 Documents attached to a game

A game can carry any number of documents: instruction books, strategy guides, posters,
maps, box and cartridge scans, soundtracks, patch notes, readmes.

- **Where they live** (D13). Every Game that has anything beyond its ROM gets a folder of
  its own, `_library/games/<platform>/<Game Name>/`, holding `game.json`, `media/`
  (scraped) and `docs/` (the user's). A PC game's own documents are its `extras/` folder
  (3.5); its scraped media and manuals are in `_library/games/pc/…` like everyone else's.
  The folder is plain files that make sense without the app; documents keep their names
  and are never renamed silently. The index records each document's kind, title, size,
  hash and source.
- **Kinds**: manual, guide, poster, map, box scan, cartridge/disc scan, soundtrack,
  readme, other. The kind is guessed from the name and format and can be changed.
- **Attaching**: drop files on a game or its page; *Attach documents…* from a game's
  menu; or **bulk import** a folder (Jerred, 2026-10-17), which is how collectors'
  packs of manuals, guides and scans arrive:
  1. choose the folder, and the platform if the pack is for one;
  2. a review list shows every file with the game Game Repo thinks it belongs to (by
     DAT name, the way scrapers match: exact, then fuzzy, with how sure it is), and the
     kind it guessed;
  3. change any pairing (search for another game, or leave the file out) or any kind,
     then preview and import. It runs as an Organise change (copy by default, or move),
     journalled with Undo, like the PC games import (3.5).
- **Viewing**: PDFs, images, text and markdown in the side viewer (Model Library's
  `docs.rs` and `document-viewer.js` carry over); audio plays in the page; anything else
  opens externally. Documents inside archives are listed and viewed in place, as Model
  Library does for its archives.
- **Export**: manuals go to ES-DE's `manuals/`; posters and maps can be exported as
  ES-DE fanart; the rest stays in the library. A collection export can include a game's
  documents beside its files when the target is a plain folder tree.
- **Scraped manuals** (3.6) are documents of kind manual with `source: screenscraper`;
  a user's own file of the same kind is preferred on export.
- **Documents on their own** (Jerred, 2026-10-17): guides, FAQs, manuals and the rest are
  searchable apart from games. A **Documents** page lists every document in the library,
  with search across titles, file names and the text inside PDFs, text and markdown
  files, and filters by kind, platform and source. Opening one shows it in the side
  viewer, with a link to its game. Documents stay stored with their game (D13); the page
  is a view over the index, and a document can also belong to no game (a general FAQ or
  a platform's guide), kept in `_library/docs/`.
- **Magazines** (Jerred, 2026-10-17; a later phase, D31): a magazine collection treated
  like games: magazines listed by title and issue, with their own folder and metadata
  (publisher, date, issue number, cover), imported, audited against a list and exported
  the way games are, and searchable with the documents.

### 3.9 Compression, decompression and conversion

The library stores each platform in a **preferred storage format**, and the app converts
to and from it:

| Format | Platforms | Tool | Notes |
|---|---|---|---|
| `.zip` (TorrentZip-style, deterministic) | cartridge systems, arcade | built in (`zip` crate) | the format DAT groups and other managers expect |
| `.7z`, `.rar` | anything, PC game archives | built in (`sevenz-rust2`, `unrar`; 7z is also written) | rar is read only |
| `.chd` | PS1, PS2, Saturn, Dreamcast, Sega CD, PC Engine CD, Neo Geo CD, arcade disks… | `chdman` (external, from MAME) | `createcd` / `createdvd` / `extractcd` / `verify`; CD and DVD modes chosen per platform |
| `.rvz` | GameCube, Wii | `dolphin-tool` (external, ships with Dolphin) | `convert -f rvz` with zstd; `verify` gives the decompressed hashes |
| `.cso` / `.zso` | PSP (and PS2 for some emulators) | `maxcso` (external) | lossless; decompressed by streaming in the core |
| raw (`.bin/.cue`, `.iso`, `.gdi`) | any disc system | built in | what Redump DATs describe |

Rules:

- **Verified before anything is removed.** A conversion is a job: convert to a temporary
  file, hash the result's *decompressed* data (or ask the tool to verify), compare with
  the DAT match of the source, and only then place the result and journal the original
  for Undo (Model Library's checking and journal pattern). A conversion that can't be
  verified against a DAT is still checked by round-tripping (convert back and compare
  hashes) before the original goes.
- **Lossless only by default.** CHD, RVZ, CSO/ZSO, zip and 7z all round-trip exactly.
  Lossy conversions (dropping audio tracks, ISO from a multi-track CD) are refused unless
  explicitly asked for, and are marked in the index.
- **Where it's used**: a *Convert* action on one game or a selection; a *Compress this
  platform* job that brings a whole platform to its preferred format; on import (a PC
  game archive re-packed as 7z if wanted); on export (3.4) when the target wants a
  format the library doesn't store; and *Extract* for anything the user wants raw.
- **Audit understands all of them** (3.1): a CHD, RVZ or CSO is audited as the Redump game
  it holds, so compressing a verified set does not break its audit.
- Tools are found in the app's `tools/` folder (drop the binaries in), on the PATH, or at
  a path set in Settings, with install hints; the conversions a missing tool provides are
  greyed out, nothing else changes.

### 3.10 Serving games to other devices

(Added by Jerred, 2026-10-16.) The app can run as a server on the home network, so an
Android phone or handheld, a Linux PC or a dedicated Linux handheld (Anbernic-style
devices running muOS, Knulli, ROCKNIX, ArkOS or Batocera) can browse the library and
take games from it, without copying an SD card by hand.

- **One server, built on the core.** `App::call` is already one command table (section
  4), so the server is a thin HTTP layer over it, started from the desktop app (a
  *Serve to devices* switch) or headless from `gamerepo-cli serve-devices`. It serves
  read-only by default; nothing a device does changes the library.
- **What a device sees**: the games by platform, or a collection (3.4), with names from
  the DAT, scraped media and manuals (3.6, 3.8). Files go out in the format the device
  wants, converting on the way where needed (3.9), the same as an export.
- **How a device gets them**, in the order they'd be built:
  1. a small web page and JSON API, so any browser on the device can browse and download;
  2. a read-only WebDAV view of the export layout, which Android file managers, Linux
     (`davfs2`, `rclone`) and the handheld firmwares that can mount a network share use
     directly, so the device's own frontend plays from it or copies from it;
  3. **Sync to a device**: a device profile (its firmware's folder names and formats,
     the collection it carries, how much space it has) and a sync job that brings the
     device to match, sending only what changed and verifying what was written. This is
     the export of 3.4 aimed at a device instead of a folder.
- **Device profiles** know each firmware's ROM and media folder names, as the ES-DE
  export knows ES-DE's. The ones Jerred uses come first (D18): **ES-DE on Android or
  Linux** (the Phase 3 ES-DE export's layout, with the device's ROM folder as the
  target), **Knulli** and **ROCKNIX** (a folder per system with its own `gamelist.xml`
  and media beside it), and **muOS** (its ROM folders plus its own catalogue of box art,
  previews and descriptions). ArkOS and Batocera follow if asked for. Each profile's
  folder names and media layout are checked against that firmware's documentation when
  it is built.
- **Layouts the user can change (D36)**: each profile's folders, game lists and media
  names are a JSON layout the user can copy and edit, by hand or in a visual editor that
  shows the export folder by folder ("Phase 5b design"), so a new firmware or frontend,
  or a change to one, needs no new version of the app.
- **SD cards first, then the network.** A device profile is first an export target: a
  collection exported to an SD card in that firmware's layout, within the card's size
  limit (Phase 3's *Size limit*). Serving and syncing over the network reuse the same
  profiles.
- **Safety on the network**: off until switched on, listening on the home network only,
  paired with a code shown in the app, and never exposed to the internet by the app.
  Away from home, devices reach it over Tailscale, which the user runs (Jerred's choice,
  9d); Game Repo Go sets it up on the Steam Deck (D179).
- **A device client (D84)** for Windows and Android, then the Steam Deck: a small app
  that browses the library, adds a handful of games where ES-DE finds them (with the
  media the user picks) and removes them to make room. It talks to **Game Repo
  Server** (D85), a small app of its own that Game Repo starts and stops. muOS, Knulli
  and ROCKNIX handhelds come later with a design of their own; until then D18 holds
  for them. Requirements: "Device client requirements" below.

---

## 4. Architecture

```
web/ (Preact + htm, no build step) --platform.js--> platform-desktop.js --Tauri IPC--> desktop/src-tauri
                                                                                       └─> desktop/core (Rust, no GUI)
                                                                                           api.rs: the command table;
                                                                                           scanner, hashes, archives,
                                                                                           DATs, audit, collections,
                                                                                           exporters, PC import,
                                                                                           providers, jobs, index
```

Principles (Model Library's, applied here):

- **Core is a library.** `desktop/core` has no GUI; `src-tauri` and `gamerepo-cli` are
  thin. `App::call` is one command table, so a server build later costs nothing.
- **Hash-first.** All identity flows through content hashes; names are derived, never
  trusted.
- **The library folder is the source of truth** and must make sense without the app:
  games sit in ordinary folders, PC games carry `game.json`, and the index can be
  rebuilt from disk at any time. Nothing the user needs lives only in the index.
- **Non-destructive by default.** The app writes into its own output folders; renaming
  originals or moving them into the library is an explicit mode with a dry run (3.3),
  and every move is journalled for Undo.
- **Resumable jobs.** Every long operation checkpoints so a crash or a closed laptop lid
  doesn't restart a 2 TB hash run.
- **Providers and exporters are small traits**, so adding TheGamesDB or a new frontend
  layout is one file.

### On-disk layout

The **library folder** is one folder the app owns, portable like Model Library's
(`_library/library.json` carries a format number and the library id). ROMs can be
anywhere (library roots, 2.) or moved into it (3.3, mode 3); PC games imported through
the inbox land in it.

```text
<Library>/
  _library/                          the app's files, kept small and plain
    library.json                     format, library id, name, platform settings
    games/<platform>/<Game Name>/    one folder per game that has more than its ROM
      game.json                      id, platform, DAT match, ROM hashes, metadata
      media/                         scraped: covers, screenshots, videos, manuals…
      docs/                          the user's documents (3.8)
    dats/                            imported DAT files, by platform and version
    journal/                         moves and renames, newest first, for Undo
    fixdats/, exports/               reports the app writes
  Nintendo - SNES/                   platform folders (ES-DE system names), when ROMs
    Chrono Trigger (USA).zip         are moved in; named by the convention in Settings
  Sony - PlayStation/
    Final Fantasy VII (USA)/         a folder per multi-file game
      Final Fantasy VII (USA) (Disc 1).chd
  PC/
    <Title> (<Year>)/                3.5
```

The index (SQLite, below) lives in the app's data folder on this computer, not here,
and is rebuilt from these files and DATs when missing.

### Game identity: hashes, not file names

Scraped metadata, media and documents are tied to a **game id**, never to a file name
(decision of 2026-10-16):

- A **ROM game** is identified by content. A file's hash matches a DAT ROM, the DAT ROM
  belongs to a DAT game, and the Game is that DAT game (its parent/clone group), given a
  stable id (ULID) the first time it is seen. `game.json` in the game's folder records
  the id, the platform, the DAT it was matched against and the hashes of the ROMs that
  make it up. Rename the file, move it, re-zip it or convert it to CHD and it still
  resolves to the same Game, because the match is by hash; a DAT update that renames the
  game only renames its folder (journalled), the id and everything under it stay.
- A ROM with **no DAT match** is a Game keyed by its own content hash until a DAT claims
  it, and keeps its id when that happens.
- A **PC game** has no DAT, so its Game is its id in `game.json`, plus the provider ids
  the scraper found (GOG product id, Steam app id, IGDB id…) and the hashes of its
  installer or archive files for duplicate detection. Replacing the installer with a newer
  version does not change the game.
- Providers are asked by hash where they support it (ScreenScraper) and by name and
  platform otherwise; the answer is stored against the game id either way.

### Index: where this app departs from Model Library

Model Library keeps its index in memory and caches it as JSON per computer (10,000
models, about a second). A ROM library is two orders of magnitude bigger: a full
No-Intro + Redump set is hundreds of thousands of files, MAME alone is ~45,000 machines
with ~300,000 ROM entries, and the core operations are hash lookups and joins (file ↔
DAT ROM ↔ game). So the index here is **SQLite** (`rusqlite`, bundled, WAL mode), kept
in the app's data folder per computer, never inside the library, and rebuildable from
the files and DATs at any time. The "no database in the library" rule holds.

### Repository layout (mirrors Model Library)

```
Game-Repo/
  README.md
  CHANGELOG.md         newest first; "For agents" section with the code map and conventions
  CLAUDE.md            points agents at CHANGELOG.md and docs/PLAN.md
  docs/PLAN.md         this document
  web/                 the front end (no build step): app.js, ui/, lib/, platform*.js
  desktop/
    Cargo.toml         workspace: core, src-tauri
    core/              gamerepo-core (Rust library) + src/bin/gamerepo-cli.rs
    src-tauri/         the Tauri 2 app: window, dialogs, library:// protocol
  tools/               build_desktop.py, set_version.py, vendor_preact.py
  tests/               desktop_page.py (page + real backend), desktop_ui.py, tauri_shim.js,
                       fixtures/ (synthetic ROMs, DATs, archives; no real game data)
  .github/workflows/   desktop.yml (Windows build, tests, release), vendor.yml (crates for offline builds)
```

### Data model (first cut, SQLite)

`library_roots`, `files` (path, size, mtime, crc32, md5, sha1, sha256?, headerless_sha1,
parent_file_id for archive members), `platforms`, `platform_aliases`, `dats`, `dat_games`,
`dat_roms`, `matches`, `games`, `game_files`, `collections`, `collection_rules`,
`collection_items`, `exports`, `export_files`, `metadata` (per game per provider),
`media`, `documents` (game, kind, title, path, hash, source), `conversions` (source file,
result file, format, verified-by, journal entry), `provider_cache`, `jobs`, `job_log`.
`files` carries, for a compressed image, the decompressed data's hashes beside its own.

---

## 5. Tech stack (decision D1, taken 2026-10-16)

**Rust core + Tauri 2 + a no-build Preact/htm front end, seeded from
[Model Library](https://github.com/DrFlGd/Model-Library)**, the same way Model Library
was seeded from Grid Workshop.

Why this and not the TypeScript stack draft 1 proposed:

- **Performance on large sets.** Hashing, archive reading and DAT matching in Rust run at
  disk speed with one pass per file; no GC pauses, no worker-thread marshalling of
  gigabyte buffers. The Rust crates Model Library already uses (`crc32fast`, `sha2`, `zip`,
  `sevenz-rust2`, `unrar`, `notify`) cover most of 3.1 out of the box.
- **It's the owner's established pattern.** SCAD Workshop and Model Library share this
  shell, the one-command-table backend, the Preact interface, the Python build and test
  tools and the CI recipe (Windows app built and released from `main`). A third app in
  the family costs far less to build and maintain than a new stack.
- **Model Library is the same problem with different file types.** Large collections,
  archives read in place, duplicates by fingerprint then hash, a folder watcher, a
  sorting workspace for imports, journalled moves with Undo. Much of it carries over.

| Layer | Choice |
|---|---|
| Core | Rust (stable), `desktop/core` crate `gamerepo-core`; CLI `gamerepo-cli` with `serve` for tests |
| Hashes | `crc32fast`, `md-5`, `sha1`, `sha2`; one buffered read feeding all of them |
| Archives and images | `zip` (entries read in place, deterministic writing), `sevenz-rust2` (read and write), `unrar` (read; unpacked once into the data folder's cache, Model Library's `archive.rs`); external `chdman` (CHD), `dolphin-tool` (RVZ), `maxcso` (CSO/ZSO), driven as jobs with progress |
| DAT parsing | `quick-xml` streaming (MAME listxml is 300 MB+), a small ClrMamePro parser |
| Index | `rusqlite` (bundled SQLite, WAL), migrations in the crate |
| HTTP | `ureq` (as in SCAD Workshop) with per-provider rate limiting |
| Parallelism | `rayon` for hashing/matching, `tokio` for jobs and `serve` (as Model Library) |
| Shell | Tauri 2, `tauri-plugin-dialog`, `tauri-plugin-opener`, `library://` protocol with range requests |
| UI | Preact + htm from `web/lib`, no build step; Model Library's `ui/` islands, store, skins |
| Build & test | `tools/build_desktop.py`, `tools/set_version.py`; `tests/desktop_page.py` against `gamerepo-cli serve` + `tauri_shim.js` in Chromium; `tests/desktop_ui.py` on the built app |
| CI | `desktop.yml`: Windows build, Rust tests, acceptance test, numbered release from `main`; `vendor.yml` for offline crate builds |

### What carries over from Model Library

| Model Library piece | Use here |
|---|---|
| `desktop/src-tauri` (window, dialogs, opener, `library://`) | Keep. |
| `api.rs` command table, jobs with progress and Stop, `config.rs` | Keep the pattern exactly. |
| `library.rs` (portable library folder, `_library/`, format number, safe paths, trash) | Keep; the layout changes (platform folders, `PC/`). |
| `archive.rs` (ZIP in place; 7z/RAR unpacked once, cache limits, passwords, split sets) | Keep whole. Add the zip CRC fast path. |
| `dupes.rs` (fingerprint then SHA-256, set aside with undo) | Reuse for duplicate ROMs and PC installers; hashes move to the SQLite index. |
| `watch.rs`, `checking.rs` (read and hash before a change, with progress) | Keep. |
| `relayout.rs` / journal, `fileops.rs`, `delete.rs` | Reuse for rename/rebuild, export moves, and Undo. |
| `sort.rs` + `web/ui/sort.js` (the Import workspace) | Becomes the PC game inbox and the bulk document attach. |
| `docs.rs`, `document-viewer.js`, the media views in `parts.js`, `archive_ops.rs` (Compress to ZIP, Extract archive, read back and hashed first) | Keep: a game's documents (3.8) and the archive side of conversion (3.9). |
| `import.rs` (destinations from a schema, moving/copying with hash checks) | Reuse for the PC folder convention and export writing. |
| `index.rs` in-memory JSON cache | Replaced by SQLite (above); the search folding and query language stay. |
| `web/ui/` browser, details, inspector, dialogs, settings, skins, status bar | Keep. |
| `mesh.rs`, `thumb.rs`, `extract.rs` 3D parts, `schema.rs` categories | Drop or trim; games don't need them. Previews come from scraped media instead. |
| Tests, tools, CI, CHANGELOG conventions | Keep. |

Start as **a new repository seeded with those pieces** (this one), not a fork: the
products differ and Model Library has its own release phases.

---

## 6. External tools, services and legal notes

- Optional binaries, with install hints in Settings: `chdman` (from MAME, for CHD),
  `dolphin-tool` (from Dolphin, for RVZ), `maxcso` (CSO/ZSO), `innoextract` (GOG/InnoSetup
  installers), `7z` (fallback for odd archives). The app looks in its own `tools/` folder
  (`<data dir>/tools/`, opened from Settings so binaries can be dropped in), then on the
  PATH, then at a path set per tool in Settings (D14). Each is called as a child process
  with its output streamed into the job's progress; none is bundled, for licence and size
  reasons. Settings › Tools' *Get it…* downloads a pinned build of dolphin-tool or
  innoextract and checks it (D178); Tesseract, for magazines' text (D145), has an
  installer, so its button opens the download page.
- Credentials (ScreenScraper, IGDB, TheGamesDB, MobyGames) are stored on this computer in
  the app's data folder, never in the library and never in the repository.
- The repository will contain **no ROMs, no installers and no copyrighted media**. Test
  fixtures are synthetic (random bytes with known hashes and hand-written DATs).
- DAT files are redistributable under their groups' terms; we ship none by default and
  let the user drop them in, or download them on request from libretro's copies and
  Redump's own site (D17, D167, D172).

---

## 7. Phases

Each phase ends with something usable from the CLI, covered by tests, and (from Phase 1)
a Windows build published by CI. Versions follow Model Library's scheme: `0.<phase>.<n>`.

| # | Phase | Deliverable / acceptance |
|---|---|---|
| **0** | Scaffold | Repository seeded from Model Library with the game-library pieces kept and the 3D pieces dropped; `gamerepo-cli --help`; SQLite index with migrations; CI builds the Windows app and runs the (empty) tests; CHANGELOG "For agents" written. |
| **1** | Scan + DAT + Audit (cartridge systems) | `gamerepo-cli scan <root>` hashes files incl. zip members and headered ROMs; `dat import`; `audit <platform>` prints Have/Missing/Unknown/Misnamed and writes a fixdat. Home and Audit pages in the app. Verified on a No-Intro set. |
| **2** | Rename/rebuild + disc systems + conversion (two releases, D19: 2a sort and rebuild, 2b discs and conversion) | Sorted output by DAT name (copy/hardlink/move with dry run and Undo); Redump cue/bin; 7z/rar reading; CHD, RVZ and CSO audited as the games they hold; Convert and Extract with verification and Undo, deterministic zip and 7z writing, preferred format per platform. |
| **3** | Collections + ES-DE export | Rule-based collections with 1G1R; export to ES-DE (ROMs, gamelist.xml, custom collections) and a plain tree; export verification and re-sync. |
| **4** | PC game import + Steam | Inbox classification, GOG id detection, common structure + `game.json`, duplicate detection; Steam non-Steam shortcuts with artwork; Add a game… for one ROM, disc or PC game, and Identify with Steam, GOG and LaunchBox (D24). |
| **5** | Metadata, media & documents | Provider settings; LaunchBox offline provider, then ScreenScraper (hash lookup, manuals), IGDB and TheGamesDB, all in Identify (D24); media storage; the game folder with `docs/`, attach and bulk attach, the side viewer for PDFs/images/text/audio; ES-DE media and manuals folders and Steam grid output; review queue for weak matches. Choosing what is scraped and for what (a whole DAT included) and what each export writes (3.6); bulk import of documents with a review of the pairings, and the Documents page with search (3.8). |
| **5b** | Device profiles | Export a collection to an SD card in the layout of muOS, Knulli, ROCKNIX, or ES-DE on Android or Linux (3.10, D18, D29): each firmware's ROM folders, gamelists and media, within the card's size limit. Layouts are JSON files the user can copy and change, in a visual editor (D36). Each system's BIOS files as a set of their own, audited and exported with the games (D40). Built on Phase 3's export and Phase 5's media. |
| **6** | Library polish | Library page with media thumbnails, search, filters by scraped metadata; Scraper and Collections pages complete. |
| **7** | Arcade (MAME/FBNeo) | Merged/split/non-merged audits, BIOS/device deps, CHD disks, sample sets. |
| **8** | More targets, add-ons, magazines | RetroArch playlists, Pegasus, Playnite and LaunchBox exports (8a); updates, DLC and patches with their base game (D56) and a collection's history (D52) (8b); magazines (3.8, D31) (8c). MobyGames dropped (Jerred, 2026-10-18). |
| **9** | Device client | 9a Game Repo Server on Windows, started from Game Repo (D85; "Phase 9a design", D89–D95). 9b the client for Windows and Android, ES-DE first (D84, D86–D88; "Phase 9b design", D96–D104). 9c the Steam Deck: the client built for Linux, usable with the Deck's controls in Game Mode, and PC games on devices, unpacked into a folder that suits Windows or Linux (D105). 9e the big-screen view for controllers, Download and a queue started by hand, *On this device* by system, and RetroDECK and EmuDeck found by themselves (Jerred's tryout, 2026-10-20; "Phase 9e design", D113–D117). 9d later: the server on a NAS (Unraid, Synology), access from outside the home network over Tailscale (Jerred's choice, with the Unraid server as the way in; Game Repo Go's *Set up Tailscale* on the Deck built ahead of the rest, D179, v0.5.54), pairing by QR code, downloads on Wi-Fi only, other frontends, the read-only WebDAV view, muOS/Knulli/ROCKNIX handhelds. Needs Phase 5b's layouts. |
| **10** | Variants | A custom DAT per system for the translations, hacks, prototypes and mods no DAT knows, each a variant of its original in the main DAT, suggested by comparing names, with its parentheticals as tags; several DATs audited per system (Jerred, 2026-10-20; "Phase 10 design", D118–D123). |
| **Built** | Magazine text | OCR of scanned magazines, so their text is searchable, and tagging an issue with the games it covers (Jerred, 2026-10-18). It reads every format Magazines imports: a PDF's pages and a CBZ's or CBR's images alike. Built 2026-10-22 (D145, v0.5.45). |
| **Built** | Videos | Walkthroughs, reviews and retrospectives kept as a section of their own, as magazines are, not as one game's metadata: each video can be linked to the games it covers, and shows on those games' pages (Jerred, 2026-10-20). Built 2026-10-22 (D146, v0.5.45; laid out as the Library, D153, v0.5.46). |
| **Built** | Main DAT in Settings | Each system's main DAT chosen in the DAT files list too, beside its versions, as well as on the Audit page (Jerred, 2026-10-20: for an update or a different base set). Built 2026-10-21 (D131). |
| **Built** | Big-screen size | A size setting for Game Repo Go's big-screen view (D113), whose sizes are fixed for a television or the Steam Deck and too large on a phone (Jerred, 2026-10-20, on his Android devices): smaller, as it is, larger, kept per device. Built 2026-10-21 (D132). |
| **Now** | Save sync and Devices | Saves and save states synced between every device with versions and conflicts kept (RetroArch and the popular emulators of their own), and an iTunes-like Devices page for Game Repo Go devices, SD cards, drives and shares, whose changes wait for the next connect; muOS-style handhelds come in as cards (Jerred, 2026-10-26; "Save sync and the Devices page", D180–D194). |
| **Now** | Maps and Guides | Atlas packs (`.atlaspack`, written by Atlas Importer) kept in a section of their own, each linked to its game, shown as a card with its small map picture, opened in Atlas, and sent to Game Repo Go devices for Atlas there (Jerred, 2026-11-19; "Maps and Guides: Atlas packs", D214–D223). |
| **Later** | Android games | Support for games that are Android apps (APKs, with any OBB or data files they come with): kept and scraped as a system of their own, and installed on an Android device by Game Repo Go (Jerred, 2026-10-20). Not designed yet. |
| **Later** | GOG installers on devices | A PC game that has only a GOG installer, unpacked with innoextract so Game Repo Go can install it; until then the catalogue lists it with why it can't go (D110). Not designed yet. |

Phases 1–3 are the heart of the tool; 4 and 5 are independent of each other and can be
reordered.

### Phase 0 notes (built 2026-10-16)

What was built, and where it differs from the table above:

- **Seeded from Model Library** (0.5.20): the Tauri shell (`main.rs`: dialogs, file
  manager, `library://` with ranges, links opening in the browser), the command table and
  jobs (`api.rs`), `config.rs`, the library folder (`library.rs`, trimmed to `_library/`
  with `library.json` and a README), `gamerepo-cli serve` for the tests, the page's
  islands (menu, command bar, status bar, menu and keys, dialogs, messages with Undo,
  About with the changelog), the build tools and the CI workflow. The 3D pieces (viewer,
  meshes, previews, categories, the sorting workspace, archives) were left behind; the
  sorting workspace, journals and archive reading come back in Phases 2 and 4.
- **Opening a folder adds only `_library/`.** Model Library also made `Unsorted/` and
  `schemas/`; here a folder of ROMs is left exactly as it was (D5).
- **Index:** `index.rs`, one SQLite file per library at
  `<data dir>/index/<library id>.sqlite` (WAL, `foreign_keys`, 5 s busy timeout). Its
  schema is `MIGRATIONS`, applied in order and counted in `user_version`; Phase 0 has one
  step (`index_meta`). An index from a newer app or another library is set aside as
  `<id>.old.sqlite` and made again. A moved library keeps its index, found by id.
  `index_info` and `index_check` (a job running `PRAGMA integrity_check`) are the
  commands; `gamerepo-cli index-info` the CLI.
- **Pages:** Home (the index, what's coming), Settings (name with Undo, folder, the index
  and Check, other libraries, skin, theme), About, and one page for each of Audit,
  Collections, PC games and Metadata saying what its phase brings.
- **Skins:** Drafting Sheet (the first default) and Classic. Model Library's Parts Bin and
  Layer Line were themed on 3D printing and weren't brought across. Since 2026-10-20
  (Jerred, PR #46): Classic is the default, Drafting Sheet is dropped, and five themed
  skins join it (Neon City, Wasteland Terminal, Adventurer's Tome, Pixel Arcade, Cosy
  Pastel), with textures on parts of the interface where they don't get in the way.
- **Icons:** a cartridge mark of its own (menu, favicon, app icons).
- **`Cargo.lock` is committed**: crates.io was reachable from the session and the whole
  workspace, Tauri included, resolved.
- **Tests:** 13 Rust tests (library, index, commands) and 15 page checks in
  `tests/desktop_page.py`; `tests/desktop_ui.py` drives the built app in CI.

### Phase 1 design (written 2026-10-16, for review before code)

Phase 1 makes the app useful on cartridge sets: tell it where your ROMs are, give it the
DATs, and it says what you have, what's missing and what's wrong, without changing a
file. Renaming, rebuilding, discs, 7z/RAR and conversion are Phase 2.

**What the user can do at the end of Phase 1**

1. Add the folders their ROMs are in (*Settings › Folders with games*), each optionally
   marked with its platform.
2. Run **Scan**: every file is read once and hashed; ZIPs are looked inside; headered
   ROMs get both hashes. A second scan reads only what changed.
3. **Import DATs** (No-Intro's `.dat`, or the `.zip` it downloads as; any Logiqx XML or
   ClrMamePro DAT): the app works out the platform from the DAT's name and asks when it
   can't.
4. Open **Audit** for a platform: completeness, then lists of *Have*, *Missing*,
   *Misnamed*, *Unknown*, *Bad dump* and *Duplicates*, searchable, with each file's
   path, and *Show in folder*. **Export fixdat** writes the missing games as a DAT.
5. **Home** shows a bar per platform (have / total, and 1G1R complete), the last scan
   and anything that needs attention (a folder that isn't there on this computer, a DAT
   whose platform wasn't recognised).
6. The same from the CLI: `roots add|list|remove`, `scan [--full]`, `dat import|list`,
   `audit <platform> [--list missing|…] [--fixdat <file>] [--json]`.

**Folders with games (library roots)**

- Kept in `library.json` (`roots: [{id, path, platform?}]`), because the index is rebuilt
  from the library and its roots. A root inside the library is stored relative to it; one
  outside, absolute. On another computer a root that isn't there shows as *Not found on
  this computer* with *Point it elsewhere…*, which keeps its id (and so everything matched
  under it). **(D15, taken 2026-10-16.)**
- A root's platform is a hint for files no DAT recognises; matched files take their
  platform from their DAT. Otherwise a folder's name is matched against the platform
  aliases (`SNES`, `Super Nintendo`, `Nintendo - Super Nintendo Entertainment System`…)
  and, last, the extension when it belongs to one platform only (`.sfc`, `.gba`…).
- The library's own `_library/` is never scanned; hidden and system files are skipped;
  symlinks and junctions are not followed (so a loop can't hang a scan).

**Scanning and hashing**

- A scan is a job (progress *n of m files, x GB*, Stop). Stopped or crashed, the next scan
  continues where it was: hashes are committed in batches of a few hundred files.
- Step 1, *walk*: list every file with size and modified time (fast: no file is opened).
  A file whose path, size and modified time are unchanged keeps its hashes. A file that
  vanished and one that appeared with the same name, size and time in the same scan is a
  move: its hashes go with it, no reread. (A rename is read again: by size and time alone
  it can't be told apart from another file safely.)
- Step 2, *hash* what's new or changed, in parallel: a pool of readers (default 2, set in
  Settings: more for SSDs and NAS, 1 for a single slow disk), each file read once in 1 MB
  blocks feeding CRC32, MD5 and SHA1 together. SHA256 is not computed in Phase 1 (no DAT
  needs it to match); it is a later option.
- **ZIPs**: each member is a file of its own (with the ZIP as its parent). The *quick*
  scan (the default, **D16**) trusts the CRC32 and size the ZIP already records, so a ZIP
  is matched without being decompressed; those matches are shown as *matched by CRC*. The
  *full* scan, chosen in Settings (*Scan ZIPs: Trust their checksums / Unpack and hash
  every file*) or with `scan --full`, decompresses each member and hashes it, and turns
  those matches into SHA1 matches. A ZIP whose central directory is damaged is hashed in
  full whatever the setting.
- **Headers**: while hashing, the first bytes are checked against built-in rules (iNES and
  NES 2.0 `NES\x1A` 16 bytes; FDS `FDS\x1A` 16 bytes; Atari 7800 `ATARI7800` at offset 1,
  128 bytes; Lynx `LYNX` 64 bytes; SNES copier headers when the size is 512 more than a
  multiple of 1 KB). A headered file gets a second set of hashes of the data after the
  header, computed in the same read. N64 ROMs in byte-swapped (`.v64`) or little-endian
  (`.n64`) order are hashed as big-endian too, which is what No-Intro lists. Other
  header rules are added when a platform needs them; No-Intro's header XMLs are not
  needed.
- Hashes live in the index only (`blobs`); nothing is written next to the files.

**DATs**

- Import reads the file (or the one DAT inside a `.zip`), stores a copy in
  `_library/dats/<platform>/<DAT name> (<version>).dat` (the library is the source of
  truth: a rebuilt index reads its DATs from here) and loads it into the index.
- Formats: Logiqx XML (No-Intro, Redump, TOSEC, FBNeo; streamed with `quick-xml`) and
  ClrMamePro text. MAME `-listxml` comes with arcade in Phase 7. `docs/dat-formats.md`
  describes what is read from each.
- The platform comes from the DAT's header name, matched against `docs/platforms.md`'s
  table after dropping the group's suffixes (`(Headered)`, `(Parent-Clone)`, a date…).
  Unknown: the import asks which platform it is for and remembers the answer for that
  DAT name (in `library.json`, so the library keeps it).
- Versions: importing a newer version of a DAT keeps the older one; each platform has one
  *current* DAT (the newest by default; *Use this version* picks another). A platform can
  have DATs from several groups (No-Intro and a TOSEC set); the audit shows one at a
  time, chosen at the top of the page.
- DAT entries marked `nodump` aren't counted as missing; `baddump` entries are matched
  but flagged.
- Names are parsed into fields at import (title, regions, languages, revision, version,
  flags such as Beta, Proto, Demo, Unl, BIOS, Pirate), for display now and for
  collection rules in Phase 3.

**Matching and the audit**

- A file matches a DAT ROM by SHA1, else MD5, else CRC32 and size (the last only for
  quick-scanned ZIP members, and marked). Headerless hashes are tried for headered files.
  Matches are worked out after each scan and each DAT import, for what changed only.
- A **DAT game** is *Have* when every ROM it lists (other than nodumps) is matched,
  *Partial* when some are, *Missing* when none are.
- A **file** under a platform is:
  - *Matched* and correctly named: the file name is the DAT ROM name; for a ZIP, the ZIP
    is named for the game and each member for its ROM;
  - *Misnamed*: matched, but named otherwise (the rename that would fix it is shown; doing
    it is Phase 2);
  - *Bad dump*: no hash match, but named as one of the DAT's ROMs (a likely corrupt,
    trimmed or patched copy);
  - *Unknown*: no match at all (a hack, a translation, a file for another platform);
  - *Duplicate*: one of several files matching the same ROM (each is listed with its
    path, to choose which to keep in Phase 2).
- Completeness: *have / total* games, and **1G1R complete**: parent/clone groups with
  at least one member present, out of all groups (so owning *Super Mario World (USA)*
  counts the group whatever the other regions).
- **Fixdat**: the Missing (and Partial) games as a Logiqx DAT named
  `<DAT name> (fixdat <date>)`, saved to `_library/fixdats/` and openable from the page.

**Index tables (Phase 1 migration steps)**

```
roots        id TEXT PK, path TEXT, platform TEXT
files        id INTEGER PK, root_id, parent_id (the ZIP for a member), rel_path, name,
             size, mtime, blob_id, platform, seen (scan number), missing_since
             UNIQUE(root_id, rel_path) · INDEX(blob_id) · INDEX(platform)
blobs        id INTEGER PK, size, crc32, md5, sha1, header, hl_crc32, hl_md5, hl_sha1,
             quick (1 when only CRC32+size are known)
             INDEX(sha1) · INDEX(md5) · INDEX(crc32, size) · INDEX(hl_sha1)
dats         id INTEGER PK, platform, name, version, source_path, imported, current
dat_games    id INTEGER PK, dat_id, name, description, parent_id, title, regions,
             languages, revision, flags
dat_roms     id INTEGER PK, game_id, name, size, crc32, md5, sha1, status
             INDEX(sha1) · INDEX(md5) · INDEX(crc32, size)
matches      file_id, rom_id, method (sha1|md5|crc), PRIMARY KEY(file_id, rom_id)
scans        id, started, finished, files_seen, files_hashed, bytes_hashed, stopped
```

Each table is its own `MIGRATIONS` step, appended after Phase 0's. Hashes are stored as
lowercase hex text (the DATs' own form, and easy to read in a database tool); if the
100k-file check below shows that costs too much, they become blobs in a later step.

**Performance targets (checked by tests on generated data)**

- Rescanning 100,000 unchanged files: under 5 s on CI's runner. Scanning them the first
  time: under 30 s (review M45; it was 188 s on Windows).
- Importing a 50,000-ROM DAT: under 5 s. Auditing it: under 1 s.
- Hashing runs at disk speed: one read per file, whatever the number of hashes.
- Audit lists page through SQL (`LIMIT/OFFSET` with the search in the query), so a list
  of 40,000 missing games scrolls without loading them all.

**Pages**

- *Settings › Folders with games*: add (folder picker), remove (asks; nothing on disk is
  touched), platform hint, *Not found on this computer › Point it elsewhere…*; *Files
  read at once*; *Scan ZIPs: Trust their checksums (default) / Unpack and hash every file*.
- *Settings › DAT files*: Import…, the list by platform with version and date, *Use this
  version*, *Remove*.
- *Home*: Scan (with its job in the status bar), the platform bars, what needs attention.
- *Audit*: platform and DAT at the top, the counts as tabs, the list with search, Show in
  folder, Export fixdat, Copy report.
- Audit, Home and Settings replace their Phase 0 placeholders; Collections, PC games and
  Metadata stay as they are.

**Tests**

- Rust: header detection and headerless hashes, N64 byte orders, ZIP members (full and
  quick), incremental rescans and moved files, both DAT formats, platform detection,
  every audit category, fixdat round-trip (export it, import it, same games), and the
  timing checks on generated data.
- `tests/fixtures/`: a script makes synthetic ROMs (random bytes, some with iNES or
  copier headers, some zipped, some misnamed, some corrupt) and a hand-written DAT
  describing them; no real ROMs or DATs are committed.
- `desktop_page.py`: add a folder, scan, import the DAT, read every Audit tab, export a
  fixdat, rescan after a file is renamed and one deleted.
- Real-set check: Jerred runs the Phase 1 release on a No-Intro set he has and compares
  the counts with the tool he uses now; differences become bugs.

**Not in Phase 1** (later phases): renaming, rebuilding and moving files (2), 7z and RAR
(2), discs and CHD/RVZ/CSO (2), a folder watcher (2; Phase 1 rescans on demand), arcade
(7), automatic DAT downloads (8).

**Decisions taken for Phase 1**

- **D15** Folders with games are kept in the library (`library.json`), re-pointed per
  computer when their path differs. *(Jerred, 2026-10-16: "for now".)*
- **D16** ZIPs are trusted by default: matched by the CRC32 and size they record. A
  setting turns on the full scan (members decompressed and hashed). *(Jerred,
  2026-10-16.)*

**Added to Phase 1 at Jerred's request (2026-10-16)**

- *A DAT per system*: the DAT picked for a platform on the Audit page stays its DAT (for
  Home too), kept in `library.json` as `audit_dats: {platform: DAT name}`. Without a pick,
  the platform's current No-Intro DAT, else its first by name.
- *Audit reports*: besides Copy report and the fixdat, *Save report* writes a text report
  (the counts and what's missing) or a CSV (every list, a row per game or file) to
  `_library/reports/`.
- *A DAT from a set*: a scanned folder (or a folder inside one) written as a Logiqx DAT,
  one game per file or ZIP, to `_library/made-dats/`; ZIP members known only by CRC are
  read so every ROM has its SHA1. Optionally imported for a platform to audit against.
- *A starter set of DATs* (**D17**): *Get starter DATs* downloads the No-Intro cartridge
  DATs from libretro's public copy on GitHub
  (`libretro-database/metadat/no-intro/<DAT name>.dat`, each of a platform's DAT names
  tried in turn) and imports them for the platforms that have no DAT yet; anything newer
  is imported by hand. The address is `dat_source` in config.json on each computer, in
  case libretro moves them. CI downloads them for real (a reported step, not a gate).

### Phase 1 notes (built 2026-10-16)

- **Core** (`desktop/core/src`): `platforms.rs`, `hash.rs`, `roots.rs`, `scan.rs`,
  `dat.rs`, `audit.rs`, `makedat.rs`; the index gained six steps (roots, blobs, files,
  dats with games and ROMs, matches, scans), as designed, plus `files.kind`
  (file/zip/member), `files.hashed` (0, 1 by a ZIP's CRCs, 2 read) and `files.matched`
  (0 until matched), and `blobs.hl_size`. Hashes are hex text; the 100k-file check
  passed without needing blobs.
- **Jobs get their own connection** to the index (WAL), so a scan or import doesn't hold
  up the page's reads; hashes are committed 250 files at a time.
- **Matching** is SQL joined on CRC32 and size, then checked by SHA1 and MD5 where both
  sides have them; method `sha1|md5|crc`, with `-hl` when matched without the header.
  Matches are made for files hashed since (`files.matched = 0`) after a scan, and for a
  new DAT's ROMs after an import. Summaries are cached in `index_meta` and dropped
  whenever matches change.
- **The index follows the library's DATs**: `dat::sync_library` loads DAT files in
  `_library/dats/<platform>/` the index doesn't have and drops rows for ones that are
  gone; the chosen version of each DAT is `dat_current` in library.json.
- **Timings** (Linux, release, this session): rescan of 100,000 unchanged files 0.3 s
  (first scan of them 8 s); import of a 50,000-ROM DAT 0.6 s; its audit and a page of a
  list 0.2 s. CI runs the same checks on Windows (`--ignored timing`), where the rescan
  took 4.7 s and 6.7 s on two runs of the same code: a rescan of unchanged files now
  writes nothing to the index (the per-file `seen` stamp is set only when a file is
  added or moved), and the check takes the better of two rescans.
- **Differences from the design**: renames are read again (see Scanning); a damaged ZIP is
  read from its local headers, and a file named `.zip` that isn't one is hashed as a
  file; files are *unknown* to a DAT when no DAT of that platform or of another platform
  matches them (a file matched only by another DAT of the same platform counts as unknown
  to this one).
- **To check on a real set** (Jerred): the counts against the tool used now, the DAT
  names in `docs/platforms.md` against the current No-Intro release.


### Phase 2 design (written 2026-10-16, for review before code)

Phase 1 says what you have; Phase 2 puts it in order. It does that in two releases, so
the safer half reaches you first:

- **2a, Sort and rebuild (0.2.x)**: rename, rebuild and move cartridge sets by their DAT
  names in the three modes of D5, each with a preview and Undo; 7z and RAR read like
  ZIPs; a folder watcher.
- **2b, Discs and conversion (later 0.2.x)**: disc systems from Redump DATs;
  cue/bin, gdi and iso sets; CHD, RVZ and CSO audited as the games they hold; Convert and
  Extract with verification and Undo; deterministic ZIP and 7z writing; a preferred
  format per platform (D12).

Both are designed here; 2a is built first and released when it passes, then 2b. Each
half is a PR of its own.

**What the user can do at the end of Phase 2**

1. On the Audit page, **Organise…** a platform: choose a mode, see a preview of every
   file that would be copied, linked, renamed, moved or zipped (with the space it needs),
   then run it as a job. The Misnamed tab gets *Rename these* (mode 2, only the misnamed
   files).
2. **Undo** the newest change from the status bar's message or *Settings › History*; a
   change interrupted by a crash or Stop is offered to be finished or put back.
3. Scan 7z and RAR archives (each member matched like a ZIP member), and folders change
   without a rescan by hand (the watcher).
4. Import Redump DATs (or *Get starter DATs*, now with libretro's Redump copies) and audit
   PlayStation, Saturn, Dreamcast, GameCube and the other disc systems from cue/bin,
   gdi, iso, CHD, RVZ or CSO files.
5. **Convert** a game, a selection or a whole platform to its preferred format (CHD for
   CD/DVD systems, RVZ for GameCube/Wii, CSO for PSP, ZIP for cartridges), or to another
   format; **Extract** back to raw files. Every result is checked against the DAT before
   an original is set aside.
6. The same from the CLI: `organise <platform> --mode copy|link|rename|move [--out
   <folder>] [--zip] [--dry-run]`, `undo`, `history`, `convert`, `extract`, `tools`.

#### 2a. Sort and rebuild

**The three modes (D5)**, chosen each time in the *Organise* dialog, the first selected:

1. **Copy to a folder** (the default; originals untouched). Builds the sorted set in an
   output folder chosen per run (remembered per platform). A file whose format doesn't
   change is **hardlinked** when the output is on the same drive (no extra space) and
   copied otherwise; *Always copy* is a checkbox. Nothing under the folders with games
   changes.
2. **Rename where they are**. Each matched file (or ZIP) is renamed to its DAT name in
   its own folder. A ZIP's members are renamed by rewriting the ZIP (below).
3. **Move into the library**. Matched files go to `<Library>/<Platform folder>/` (or the
   output folder set for the platform in Settings), renamed on the way; a file on another
   drive is copied, read back and hashed, then its original is set aside (below).

**What is organised**: the games the DAT says you have (and, with *Include partly-there
games*, those you partly have) for the platform's DAT. Not organised, and reported in
the preview: unknown files and bad dumps (left where they are), and duplicates beyond
the one kept (below). Choosing a subset (1G1R, regions) is Phase 3's collections; Phase
2 organises the whole platform or the Misnamed list.

**Which copy is kept** when several files match the same ROM: one that is already
correctly named, else one already in the target format (a ZIP when zipping), else one on
the output drive, else the first by folder and path. The others are listed in the
preview and in the change's report; in modes 2 and 3 they stay where they are, and
*Set aside duplicates* (a separate action on the Duplicates tab) moves them out, with
Undo. (**D20** proposes this.)

**Naming** follows the platform's convention in *Settings › Naming*: DAT names as they
are (the default), or a template of DAT fields (`{name}`, `{title}`, `{region}`,
`{languages}`, `{revision}`, `{ext}`), with *A folder per game* on or off. Multi-file
games always get a folder. Names are made safe for Windows (`<>:"/\|?*` and trailing
dots and spaces replaced, reserved names like `CON` prefixed) and kept under the path
length limit by shortening the folder template first; a clash between two games adds
` (2)`, and the preview shows it.

**Formats on the way out**: *As they are* (the default: loose stays loose, a ZIP stays a
ZIP, renamed inside), or **one ZIP per game** (TorrentZip-style, below), or loose files
(unzipped). Reading a 7z or RAR member for output unpacks it once into the cache.

**Preview and running**

- *Plan* reads only the index and builds every operation (`link`, `copy`, `rename`,
  `move`, `zip`, `rezip`) with its source, target, size and expected SHA1, and checks:
  free space on each target drive, targets that already exist (identical: skipped;
  different: listed as a conflict and not overwritten), names too long, read-only
  folders. The preview is a paged list with the totals; nothing is written.
- *Run* writes the plan to a journal, then performs it as a job (progress, Stop). Each
  written file is read back and its hash compared with the expected one **before** its
  source is renamed or set aside; a mismatch stops that game, keeps its original and is
  reported. A rename on the same drive is one filesystem rename (no reread).
- The index is updated as each operation completes (the files keep their hashes: a rename
  or move is a path change), so no rescan is needed after.

**Journal and Undo** (Model Library's `relayout.rs` pattern)

- Every change in modes 2 and 3, *Set aside duplicates*, and every conversion is written
  to `_library/journal/<id>.json` before anything moves: the operations, their state
  (planned, done), what each set aside, and the change's state (running, done, undone).
- **Undo** reverses the newest change still undoable, newest operation first: renames are
  renamed back, moved files moved back (read back and hashed again when crossing drives),
  set-aside originals restored, files the change created removed. Older changes are
  undone in order. A change whose files have since been changed by hand undoes what it
  safely can and lists the rest.
- On start-up a journal left *running* is offered: *Finish it* or *Put it back*.
- Mode 1 changes are journalled too (so *Undo* removes the output it wrote), but they
  never touch an original.
- *Settings › History* lists changes with their reports; the newest twenty finished ones
  are kept (journals holding set-aside files are kept until those are emptied).

**Setting aside**: an original that a change replaces (a move across drives, a
conversion in place, a duplicate set aside) is not deleted. It is renamed into
`.gamerepo-set-aside/<journal id>/` at the top of its folder with games (same drive, so
instant; hidden, so scans skip it) or `_library/set-aside/` for files in the library.
*Settings › History* shows the space held and **Empty** per change or for all; emptying
is the only step that deletes, asks first, and ends that change's Undo. (**D20**.)

**Rebuilding ZIPs**

- A ZIP to be renamed inside, or a game zipped on the way out, is written to a temporary
  file next to its target, read back (every member's CRC32 and SHA1 checked), then
  renamed into place.
- Written **TorrentZip-style** so the same game always gives the same bytes: members
  sorted by lower-case name, stored with the fixed date TorrentZip uses
  (1996-12-24 23:32), no extra fields, deflate at level 9, and the
  `TORRENTZIPPED-<CRC32 of the central directory>` comment. Whether the bytes equal
  TorrentZip's exactly depends on the deflate implementation matching zlib's; a test
  compares with a ZIP written by Python's zlib in the fixtures, and the zlib-compatible
  backend is used if `miniz` differs.

**7z and RAR** (from Model Library's `archive.rs`)

- Scanned like ZIPs: each member is a file with the archive as its parent. 7z records
  each member's CRC32, so the quick scan trusts it like a ZIP's (D16); RAR records CRC32
  too. *Full* unpacks into the data folder's `archive-cache` (size-limited, emptied
  after the scan) and hashes the members.
- Read with `sevenz-rust2` and `unrar` (as Model Library does). Password-protected
  archives are listed as *locked* and skipped. RAR is read only.

**Folder watcher** (`watch.rs`, `notify`)

- Watches the folders with games on local drives while the app is open; files that
  change are rescanned a few seconds after the changes stop (only those paths). Network
  drives don't report changes reliably, so they rescan on demand as now, which the
  folder's row says. *Settings › Folders with games › Watch for changes* (on by default).

#### Phase 2a notes (built 2026-10-16)

- **Core**: `archive.rs` (ZIP, 7z, RAR; `files.kind` 'zip', '7z', 'rar' and the new
  `files.locked`), `torrentzip.rs`, `organise.rs` (plan, preview, run, journal, Undo,
  finish, set-aside, naming), `watch.rs`; `api.rs` gained `organise_plan`,
  `organise_duplicates`, `organise_preview`, `organise_run`, `change_history`,
  `change_undo`, `change_finish`, `change_empty`, `naming`, `naming_example`,
  `naming_set`, and `watch` in the scan settings. The command line has `organise`,
  `duplicates`, `history`, `undo`, `finish` and `set-aside empty`.
- **A plan** is built from the index alone and kept in the data folder
  (`<data>/plans/<id>.json`, a day) until it's run, so the preview pages through it
  without planning again. Running writes it to `_library/journal/<id>.json`, and each
  step done is a line in `<id>.log` (made durable every 64 steps and whenever a step set
  something aside); a step already done is recognised when a change is finished.
- **One change at a time**, never during a scan (the API refuses; the page says so).
  The index is updated step by step (paths, copies, new ZIPs with their members), so no
  rescan is needed; the watcher's scan after a change finds nothing new.
- **The folder watcher** watches the folders with games that are found and not on a
  network drive (`GetDriveTypeW` on Windows, `/proc/mounts` elsewhere), skips hidden
  folders and `_library/`, and after 3 s of quiet scans only the places that changed
  (`scan::Options.only`; over 2,000 places, everything). Its scans are jobs marked
  `auto`, which the page follows by polling `jobs` every 2 s.
- **Differences from the design**: hardlinks fall back to a copy when the drive refuses
  them; a 7z or RAR whose members need renaming is rebuilt as a ZIP (the app doesn't
  write them), which the preview notes; *Rename these* leaves a misnamed copy of a file
  that's named right elsewhere (it's a duplicate) and the preview says why; set-aside
  files in the library go to `.gamerepo-set-aside/` at the top of its folder like any
  other folder with games, not `_library/set-aside/`; the output folder for copies is
  remembered on this computer for all platforms, not per platform; a `{ext}` field
  isn't offered (the extension always follows the ROM or the format). An interrupted
  change is offered at start-up with *Finish it* and *Put it back*, and in History.
- **Timings** (Linux, release, this session): planning 50,000 matched files 0.5 s;
  renaming 10,000 files in place with the journal 1.0 s. CI runs both on Windows.
- **To check on a real set** (Jerred): organise a copy of a real set in mode 1 into
  ZIPs and compare with a TorrentZip tool's output; mode 2 on a copy, then Undo.

#### 2b. Discs and conversion

**Disc platforms** join the table (`platforms.rs` and `docs/platforms.md`) with their
Redump DAT names, ES-DE ids and preferred formats: PlayStation, PlayStation 2, PSP,
Saturn, Sega CD / Mega-CD, Dreamcast, PC Engine CD / TurboGrafx-CD, Neo Geo CD, 3DO,
PC-FX, Jaguar CD, CD-i, GameCube, Wii, Xbox (audit only). *Get starter DATs* also tries
libretro's Redump copies (`metadat/redump/`), for disc platforms without a DAT (D17).

**Disc sets and the DAT**

- A Redump game lists its files: a `.cue` and one `.bin` per track, a `.gdi` and its
  tracks, or one `.iso`. Each file is matched by its hashes as in Phase 1, and a game is
  *Have* when every track is.
- The **cue sheet**: Redump hashes its own cue, which a renamed set no longer matches. A
  cue that doesn't match but whose `FILE` lines name the game's matched tracks counts as
  *cue differs*, not a bad dump, and the game is still *Have*. Renaming rewrites only the
  `FILE` lines, which turns Redump's cue (renamed) back into an exact match.
- A disc game always gets a folder of its own when organised.

**Compressed images, audited as the game they hold**

- **CHD** (CD and DVD): read in the core with the `chd` crate (pure Rust, no tool
  needed). For a CD, each track's sectors (2,352 bytes, without CHD's subcode and
  padding) are hashed as the `.bin` Redump lists; for a DVD, the whole image as the
  `.iso`. The tracks are stored as members of the CHD (`kind = 'track'`), so matching is
  Phase 1's. A CHD has no cue, so a CHD game is *Have* when every track matches (the cue
  isn't needed). The CHD's own header SHA1 is kept too, so a rescan of an unchanged CHD
  is free.
- **RVZ** (GameCube, Wii): `dolphin-tool verify` reports the CRC32, MD5 and SHA1 of the
  disc the RVZ holds, which is what Redump lists. It reads the whole file, so it runs in
  the hash step like any other file, once. Without `dolphin-tool`, RVZ files are listed
  as *Needs dolphin-tool to check* (not unknown).
- **CSO / ZSO** (PSP): decompressed in a stream in the core (zlib for CSO, LZ4 for ZSO)
  and hashed as the `.iso`.
- **Plain ISO / bin**: hashed as files, as now.

**Tools** (D14): `chdman`, `dolphin-tool`, `maxcso`. Looked for in the app's `tools/`
folder, then on the PATH, then at a path set in *Settings › Tools*, which shows each
one's version and what it enables; a missing tool greys out the conversions it does and
nothing else. (During the build, `libchdman-rs`, MAME's own CHD code as a Rust crate, is
tried as a built-in CHD writer; if it builds on Windows CI and its output verifies,
`chdman` becomes optional.)

**Convert**

| From | To | How |
|---|---|---|
| cue/bin, gdi, iso (CD systems) | CHD | `chdman createcd` |
| iso (PS2, other DVD systems) | CHD | `chdman createdvd` |
| iso, gcm, wbfs | RVZ | `dolphin-tool convert -f rvz -c zstd -l 5 -b 131072` |
| iso (PSP) | CSO | `maxcso` |
| loose cartridge ROMs, 7z, RAR | ZIP | built in (TorrentZip-style) |
| anything (PC games, Phase 4) | 7z | built in (`sevenz-rust2`, deterministic settings) |

- A conversion is a job per game: convert into a temporary file beside the target, then
  **verify** by reading the result as the audit would (CHD tracks, RVZ through
  `dolphin-tool verify`, CSO in a stream, ZIP/7z members) and comparing with the DAT
  match of the source. Only a result whose every track or member matches is placed; the
  original is then set aside (journalled, Undo). A source with no DAT match is verified
  by converting the result back and comparing hashes with the original.
- **Where results go**: in mode 1 (the default) into an output folder; *Convert in place*
  replaces the originals, set aside as above. Lossless only: anything that would drop
  data (an ISO from a multi-track CD) is refused.
- *Compress this platform*: every game not in its preferred format, as one job, Stop and
  continue later. Space needed is shown first (the set-aside originals still use theirs
  until emptied).

**Extract**: CHD → cue/bin or gdi (`chdman extractcd`), CHD → iso (`extractdvd`), RVZ →
iso (`dolphin-tool convert -f iso`), CSO → iso (built in), ZIP/7z/RAR → files. Verified
the same way, into an output folder.

**Index (Phase 2 migration steps)**

```
files.kind     gains '7z', 'rar' (archives), 'chd', 'rvz', 'cso' (images) and
               'track' (a CHD track, member of its CHD, like a ZIP member)
files.locked   1 for a password-protected archive
blobs.inner    for an image: the hashes of what it holds when that's a single file
               (RVZ, CSO, DVD CHD), so a rescan of an unchanged image is free
dat_roms       unchanged; cue sheets are recognised by extension
platforms      disc rows in platforms.rs (not the index)
```

The journal lives in the library, not the index (the library is the source of truth); the
index is updated as operations complete and can be rebuilt by a scan.

**Performance targets (checked by tests on generated data)**

- Planning the organisation of 50,000 matched files: under 2 s; the preview pages
  through it.
- Renaming 10,000 files in place: under 30 s on CI's runner, including the journal.
- Hashing a CHD runs at disk speed or CPU speed, whichever is slower, one read per image.
- An unchanged CHD, RVZ or CSO costs nothing on a rescan.

**Pages**

- *Audit*: **Organise…** (the dialog: mode, output folder, format, *Include partly-there
  games*, *Always copy*; then the preview with totals, conflicts and space; Run).
  *Rename these* on the Misnamed tab; *Set aside duplicates* on the Duplicates tab;
  *Convert…* on a game's row and for the platform.
- *Settings › Naming* (per platform template and folder per game), *Settings › Tools*,
  *Settings › History* (changes, Undo, set-aside space, Empty), *Preferred formats* per
  platform (D12), *Watch for changes*.
- The status bar's message after a change has **Undo**.

**Tests**

- Rust: each mode on the fixture set, with Undo of each returning the folders to the
  exact files and hashes they had; a change stopped half-way, finished and put back;
  conflicts, clashes and Windows-unsafe names; duplicates choice; TorrentZip bytes equal
  to the Python-written reference; 7z quick and full scans (7z written by the test with
  `sevenz-rust2`) and RAR (the unrar crate's MIT-licensed test files, as Model Library
  does); CHD track hashing and CSO/ZSO streaming on small synthetic images committed to
  `tests/fixtures/` (random bytes made into a CHD by `chdman`, generated by the fixture
  script where `chdman` is present and committed, so tests don't need it); verification
  refusing a corrupted conversion; the timing checks.
- CI (Windows): converts the synthetic disc set with `chdman` and `maxcso` taken from
  their official release downloads in the workflow (CI only; the app never downloads
  tools, D14), and verifies the results; `dolphin-tool` the same if its download is
  practical, else RVZ is tested with a recorded `verify` output.
- `desktop_page.py`: Organise in each mode with the preview, Undo, Rename these, the
  History page; Convert with a fake tool script standing in for `chdman` (its output
  checked like the real one).
- Real-set check (Jerred): organise a copy of a real set in mode 1, then mode 2 on a
  copy, and Undo; convert a few real discs to CHD and compare with `chdman verify`.

#### Phase 2b notes (built 2026-10-17)

- **Core**: `cue.rs` (cue sheets and GDIs: tracks, file names, rewriting the names),
  `image.rs` (reading CHD, CSO, ZSO and RVZ as the files they hold; writing CHD and
  CSO/ZSO), `convert.rs` (Convert and Extract plans, run by `organise::run`, so the
  journal, Undo and *Finish* are Phase 2a's), `tools.rs` (D14: `tools/` beside the app,
  then PATH, a path set in Settings first). `api.rs` gained `convert_plan`, `formats`,
  `format_set`, `tools` and `tools_set`; the command line has `convert`, `extract`,
  `formats` and `tools`. `platforms.rs` has the 15 disc rows and each platform's media
  and formats.
- **No chdman or maxcso.** The `chd` crate (chd-rs, BSD-3-Clause) writes CHDs; with
  `chdman createcd`'s layout (2,448-byte frames, tracks padded to 4 frames, audio
  big-endian, CHT2 metadata; for a GDI, CHGD metadata with each track's gap to the next
  LBA as empty frames) and `createdvd`'s, its CHDs have the same data SHA1 and the same
  SHA1 as chdman 0.264's, checked by the tests against CHDs chdman made
  (`tests/fixtures/discs/`, made by `make_discs.py --chd`). CSO (v1, 2,048-byte blocks,
  deflate) and ZSO (LZ4, `lz4_flex`) are written in the core too, so maxcso was dropped.
  `dolphin-tool` (or `DolphinTool`) is the one tool, for RVZ; without it RVZ files are
  scanned with `locked = 2`, counted as *waiting for dolphin-tool* on Home and the
  Audit, and read on the next scan once it's found.
- **Images are containers.** `files.kind` gains 'chd', 'cso', 'zso', 'rvz' (no migration
  step was needed: the column is text). Their members are ordinary members
  (`kind = 'member'`, not 'track' as designed): a CD CHD's are `Track NN.bin`, a DVD
  CHD's, CSO's, ZSO's or RVZ's is `<stem>.iso`. `blobs.inner` wasn't needed: the member
  rows already make an unchanged image free on a rescan.
- **Cue sheets**: a game in a CHD is *Have* without its cue (or GDI), and a member is
  *named right* when the image is named for the game. A sheet that isn't Redump's but
  names the game's tracks is matched with method `cue`. Organise rewrites a cue or GDI
  to the new track names, and a disc game's images are always kept whole (Organise's
  format is *keep* for disc platforms; Convert changes it). A single-file image (a CHD,
  an ISO) isn't put in a folder of its own unless Naming says so; a multi-file set is.
- **Convert and Extract**: each result is written beside its target as
  `<name>.gamerepo-tmp` and checked before it takes its name: a CD CHD's tracks hashed
  per source file (`cd_file_hashes`), anything else read back whole and compared with
  the source's hashes. In place, the originals are set aside (D20). Extract writes
  Redump's files again: tracks named as the DAT names them and the sheet rewritten for
  them (so it's an exact match), a GD-ROM as a GDI with `.raw` audio. Cartridges'
  Convert (ZIP) and Extract (loose files) are Organise's copy or rename plans.
- **Preferred formats** (D12) are in library.json `formats`; CD and DVD systems have
  CHD only, GameCube and Wii RVZ, PSP CSO, ZSO or CHD; Xbox is audited only.
- **Starter DATs** for the disc systems come from libretro's `metadat/redump/` copies,
  which list one file of each disc (its first track or ISO), so a disc's other tracks
  and its sheet are unknown files against them; the app says so after importing them.
  Redump's own DATs (redump.org) give the full check.
- **CI**: the tests don't need chdman (the fixtures hold chdman's CHDs); the
  `chdman verify` test runs where chdman is installed (this session's Linux), not on
  Windows CI, where only MAME's full release has it. The RVZ round trip uses
  `tests/fixtures/fake_dolphin_tool.py`, on Linux only.
- **To check on a real set** (Jerred): convert a few real CD, GD-ROM and DVD games to
  CHD and compare with `chdman verify` and chdman's own CHD of the same disc (the
  `SHA1` line of `chdman info`); a PSP game to CSO in PPSSPP; with dolphin-tool, a
  GameCube game to RVZ and back.

**Not in Phase 2**: 1G1R and region choices (Phase 3 collections), export to ES-DE (3),
arcade merged/split sets (7), automatic DAT updates (8), lossy conversions, writing RAR.

**Decisions proposed for Phase 2** (defaults the build follows unless changed)

- **D19** Phase 2 ships in two halves: 2a *Sort and rebuild* (cartridges, 7z/RAR,
  watcher, Undo), then 2b *Discs and conversion*, each its own PR and release.
- **D20** Originals a change replaces, and duplicates set aside, are moved to a hidden
  `.gamerepo-set-aside/` folder on the same drive (instant, undoable) and deleted only
  when you empty it; not sent to the Recycle Bin (which may delete large files at once)
  and not deleted.

### Phase 3 design (written 2026-10-17; Jerred asked for it to be built straight away)

Phase 3 makes the library's games into **collections** and **exports** them. Jerred
added three things on 2026-10-17: a collection can be **saved as DATs**, a collection can
span **several systems**, and **systems can be added** in Settings. The "which system is
this DAT for?" question offers the known systems (built-in and added ones) or a new one.

**Systems (D22)**

- Systems added by hand are kept in library.json `systems`: `{id, name, dat_names,
  folders, exts, media}`. The id is the folder name exports use (ES-DE's system name for
  ES-DE), lower case; `media` is cartridge, cd, nintendo, umd or audit (which formats it
  converts to, as for the built-in systems). They join the built-in table when the
  library opens (`platforms::configure`), so DATs, folders and extensions find them like
  any other, and every page's system list shows them.
- An id a DAT was given before (Phase 1's "another platform…") is shown as a system
  named by its id until it's described.
- *Settings › Systems* lists the built-in systems (read-only) and the added ones: add,
  edit, remove (a system with DATs can't be removed until they are).
- *Which system is this DAT for?* lists every system, plus *A new system…*, which asks
  for its name (its id follows from the name and can be changed) and adds it with the
  DAT's name as its DAT name, so the next version is found on its own.

**Collections (D21)**

- A collection is a file in the library, `_library/collections/<id>.json`: its name, its
  rules and the games added or left out by hand. Nothing about it is in the index: it is
  worked out from the index when it's shown or used, so it follows the library.
- **Rules**: the systems it covers (none ticked: every system with a DAT, D23 for
  several); which games (*games you have*, the default, or *every game in the DAT*, for a
  list of what to look for); *1G1R* with a region order (USA, World, Europe, Japan by
  default) and *only those regions*; languages; leave out betas, prototypes, demos,
  samples, unlicensed, pirate, BIOS, programs, kiosk and debug builds (each a tick);
  a name search; and **from DATs**: only games in one or more other DATs (by name or
  by any ROM's hashes), so a DAT of your own (a "best of" list, a RetroAchievements
  list) picks the games.
- **1G1R**: in each parent/clone group, among the games that pass the rules (and, with
  *games you have*, that you have), the game whose first region comes earliest in the
  order, then the one with no flags, then the highest revision and version, then the
  parent. With *only those regions* a group with no game in them gives none.
- **By hand**: *Leave out* on any game in the result, *Add games…* from a system's DAT;
  both kept by `system/game name` and shown, with *Put back*.
- The page: the list of collections, and for the one chosen its rules, then the result
  (a count per system, the games a page at a time with a search). New, Rename,
  Duplicate, Delete. Every change is saved at once.

**Save as DATs (D23)**

- One Logiqx DAT per system, `<Collection> - <System>.dat`, with each game and its ROMs
  as its own DAT lists them (clone links kept when both are in), header author Game
  Repo. They go to a folder you choose (by default `_library/collection-dats/<name>/`).
  One DAT per system because RomVault, clrmamepro and igir expect a DAT to be one system.

**Export**

- Two targets: **ES-DE** (`<ROMs folder>/<system id>/`) and **a plain folder**
  (`<folder>/<DAT group name>/`, as Organise's *Move* names it, with Settings › Naming's
  folder per game). Files are hardlinked when the export is on the same drive (no space
  used), else copied, or always copied if you choose; every file written is checked
  (Phase 2a's copy, read back). It's a change like Organise's, with the preview, the
  journal and Undo.
- For ES-DE, a game of several files (a cue/bin, a GDI) goes into a folder named as its
  sheet, `Game (USA).cue/`, which ES-DE shows as one game and launches the file of the
  same name inside (its "directories interpreted as files"); a game of one file is the
  file. Names follow Settings › Naming; the files inside a game's folder keep the DAT's
  names, as the sheet names them.
- With the ES-DE folder given (`%USERPROFILE%/ES-DE` is offered when it exists), the
  export also writes `gamelists/<system>/gamelist.xml` (an entry with the game's short
  title or its full name for each exported game that has none; entries already there are
  kept as they are) and the collection as an ES-DE custom collection,
  `collections/custom-<Collection>.cfg`. A file it replaces is set aside, so Undo puts
  it back.
- **Re-sync**: each export is remembered in `_library/exports/<id>.json` (collection,
  target, folders, files it placed). *Update* plans it again: games already there with the
  same contents are left, new ones are added, and files the export placed that the
  collection no longer has are set aside in `.gamerepo-set-aside/` at the top of the
  export folder (D20). Files it didn't place are never touched.
- **Check**: reads every file of the export back and reports the ones missing, changed
  (their contents no longer match a DAT) or as they should be. A job, with Stop.
- An export folder inside a folder with games is refused: its copies would be counted
  as duplicates.
- **Properties** (Jerred, 2026-10-17): a collection shows its games, systems and size on
  disk, by system, and the games it lacks with their size as the DATs list them. It can
  have a **size limit** (an SD card's: a "64 GB card" is 64,000,000,000 bytes, which
  Windows shows as 59.6 GB), and says whether it fits or by how much it's over; the games
  can be listed biggest first to choose what to leave out, and Export… warns when it's
  over. On disk, a game counts the archive or image each ROM is in, else the file, once.

**Not in Phase 3**: converting on export (the library's format is exported; Convert
changes it first), `.m3u` files for multi-disc games, scraped details and media in the
gamelist (Phase 5), RetroArch, Pegasus and the rest (Phase 8).

**Tests**: Rust: systems added and found by DAT name, folder and extension; each rule and
1G1R on the fixture set; a collection's size on disk and what it lacks, and its size
limit; DATs as sources; collections saved as DATs and imported again
(the same games); ES-DE and plain exports, with a cue/bin game in its folder, the gamelist
merged, the custom collection, re-sync after a rule change and Undo; Check finding a
changed file. Page: Settings › Systems; the DAT question with an existing and a new
system; a collection made, changed by hand, sized against a limit and listed biggest
first, saved as DATs, exported to ES-DE (warned of the limit), updated and checked.

**Decisions taken for Phase 3** (Jerred, 2026-10-17, from Claude's proposal)

- **D21** Collections are saved queries in the library, worked out from the index when
  used; games added or left out by hand are kept by system and name.
- **D22** Systems can be added in Settings and from the DAT question; they're kept in
  library.json beside the built-in table.
- **D23** A collection can span systems; saved as DATs, it's one DAT per system.

### Phase 3 notes (built 2026-10-17)

- **Core**: `systems.rs` (D22: library.json `systems`, checked against the built-in ids
  and DAT names; an id with DATs can't change), `platforms.rs` (`configure` adds the
  library's systems to the table behind a lock, `all()` is the built-in and added rows;
  ids a DAT was given before become systems named by their id; `App::library` reads
  library.json's systems again when it changes), `collection.rs` (D21: rules, 1G1R,
  DATs as sources, by hand; the last result cached by the index's `generation` counter,
  which every index change bumps; Save as DATs), `export.rs` (the export plan, the record
  in `_library/exports/<id>.json`, the gamelist and custom collection, Check). `api.rs`
  gained `systems_set`, `systems_remove`, `collections`, `collection_get`,
  `collection_games`, `collection_save`, `collection_delete`, `collection_candidates`,
  `collection_dats`, `export_defaults`, `export_plan`, `exports`, `export_check` and
  `export_forget`; the command line has `systems`, `collections`, `collection`,
  `export` and `exports`.
- **An export is an Organise change.** `export::plan` makes one `organise::plan` (copy,
  format *keep*) per system into `<out>/<system id>/` (ES-DE) or `<out>/<DAT group
  name>/`, merges them, and adds `aside` steps for files the export placed before that
  the collection no longer has (set aside at `<out>/.gamerepo-set-aside/<change>/`, a
  `dir:` source root, since the export folder isn't a folder with games) and `text`
  steps for ES-DE's `gamelist.xml` and `collections/custom-<name>.cfg` (the file they
  replace is set aside first, so Undo puts it back). Running, the journal, Undo and
  *Finish* are Phase 2a's; `organise::run` and `undo` call `export::record`.
- **Organise's options** gained `esde` (a game of several files goes in a folder named
  as its sheet, ES-DE's "directories interpreted as files"; a game of one file is the
  file, whatever Naming's folder option says) and `known` (files the export placed,
  with their size and modified time: one still the same is *there already* without
  reading it). A plan's `present` lists targets there already with the right contents.
- **Re-sync**: the record keeps each file placed with its size, modified time, game,
  system and DAT. Files there already that the export didn't place are never recorded,
  so never set aside. Undo of an update restores the record from the files on disk;
  Undo of the first export forgets it.
- **Check** reads each recorded file (archives and images by their members) and
  compares it with its game's ROMs in the DAT it was exported from (or the system's
  current DAT of that name): *missing*, *changed* or as it should be. A cue sheet is
  checked by being there (the export may rewrite it).
- **The page**: Collections (rules beside the games, a page at a time with a search,
  Leave out and Put back, Add games…, Save as DATs…, Export…, the collection's exports
  with Update…, Check and Forget), Settings › Systems, and the DAT question (and Make a
  DAT) offering every system, added ones too, or *A new system…* named there. Rule
  changes are saved one after another, each on the collection as the last left it.
- **Not as designed**: the export folder can't hold a folder with games either (its
  copies would be found by scans); gamelist entries are added, never removed (ES-DE
  drops entries whose files are gone).
- **To check on a real set** (Jerred): export a collection to ES-DE's ROMs folder and
  open ES-DE: the systems, a cue/bin game shown once, the gamelist names and the custom
  collection; update it after a rule change.

---

### Phase 4 design (written 2026-10-17; Jerred asked for it to be built straight away)

Phase 4 brings **PC games** into the library (3.5), adds them to **Steam** as non-Steam
shortcuts with their artwork, and adds **Add a game…** and **Identify** for one game at a
time, PC or not (D24).

**The PC games folder (D25)**

- PC games live in one folder, `<library>/PC/` unless Settings › PC games chooses another
  (library.json `pc.folder`, relative to the library when inside it). Each game is
  `<Title> (<Year>)/` with `install/`, `patches/`, `extras/`, `dlc/`, an optional
  `extracted/` and `game.json` (D6). It is not a folder with games (no DAT knows PC
  games, and hashing every installer on each scan would be slow): the PC games page reads
  the `game.json` files, which hold everything the app knows about each game.
- `game.json`: `id` (made once, never changed), `title`, `year`, `source` (gog, steam,
  retail, other), `version`, `ids` (gog, steam, launchbox…), `details` (developer,
  publisher, released, genres, description), `files` (path in the game's folder, kind
  install/patch/extra/dlc, size, CRC32, SHA1, version), `launch` (program, arguments,
  working folder) and `installed` (a folder outside the library where it's installed).
  Unknown keys are kept when the app rewrites it.
- Scraped artwork for a PC game goes in `_library/games/pc/<id>/media/` (D6, D13): cover
  (portrait), banner (horizontal), hero, logo, icon.

**Import (3.5, D26)**

- *Import…* reads an **inbox** (a folder remembered on this computer, Downloads by
  default) or the files and folders chosen, as a job: each top-level file or folder is an
  item, except that a GOG installer's `setup_<slug>…exe` and its `.bin` parts are one
  item and its `patch_<slug>…` files join it as patches.
- Each item is classified (GOG installer, installer, MSI, archive, disc image, folder)
  and identified (its files' contents read only when it may be in the library already,
  D133), best first:
  1. a `goggame-<id>.info` file (in a folder or an archive): GOG id, name and the
     program to start;
  2. `innoextract --gog-game-id` on a GOG installer, when innoextract is found (D14);
  3. `steam_appid.txt` or `appmanifest_<id>.acf`: Steam app id;
  4. the name: `setup_<slug>_<version>_(<build>).exe` gives GOG's slug and the version;
     `Title (Year) [Source] v1.2` gives those;
  5. a search of the sources (below) with that title, taking a result only when its title
     is the same (ignoring case and punctuation) and its year agrees, if there is one.
- Items that need a look say so; *Identify…* settles them. An item whose files are all in
  a PC game already (by SHA1) is *in the library already* and left out; one with the same
  GOG or Steam id as a game there goes into that game's folder (a newer installer, a
  patch) and its `game.json` lists both versions.
- The import is an Organise change (D26): files are copied (hardlinked on the same
  drive) by default, or moved if you choose (D5), each checked, with the preview, the
  journal and Undo; `game.json` is written by the change, and the one it replaces is set
  aside so Undo puts it back.
- **Unpack** puts a copy of the game in `extracted/`: ZIP and 7z by the app, a GOG
  installer by innoextract. The program to start is taken from `goggame-*.info` when
  there is one, else chosen from the `.exe` files found (*Choose the program…*).
  *Installed at…* points at an installed copy elsewhere instead. Removing the unpacked
  copy is a button.

**Identify and the sources (D24, D27)**

- One dialog for any game: a search box (filled from the name), the system, and results
  from each source in turn (title, year, system, cover, source). Picking one stores the
  source's id and details in `game.json` (for a ROM game without a DAT match,
  `_library/games/<system>/<id>/game.json`, keyed by its SHA1) and fetches its artwork.
- Phase 4's sources need no account: **Steam** (store search and app details), **GOG**
  (catalogue search and product details), both PC only, and **LaunchBox Games DB**,
  every system, from its `Metadata.zip`, fetched on request (*Settings › Sources › Get
  LaunchBox's database*) and kept on this computer as `<data dir>/launchbox.sqlite`,
  searched there. Their order and which are on are a Settings choice on this computer
  (config.json `sources`), as their keys will be when Phase 5 adds sources that need one.
- Every source's address can be changed in config.json (as `dat_source` can), which is
  how the tests serve their answers locally.

**Add a game… (D24)**

- For a PC game it's Import with one item. For any other system: choose the file (a
  ROM, an archive, a disc's sheet or image), the system (guessed from its extension;
  an existing system or a new one) and the folder with games it goes into (the system's,
  or one chosen), copied or moved. After the change the app scans the file: a DAT match
  is offered *Name it as the DAT does* (Organise for that game); no match opens Identify.

**Steam (3.4, D28)**

- *Add to Steam…* finds Steam (`HKCU\Software\Valve\Steam\SteamPath`, then the usual
  folder, or the folder set in Settings) and its users (`userdata/<id>/`, named from
  `config/loginusers.vdf`). Every PC game with a program to start becomes a non-Steam
  shortcut: its name, program, working folder, the tag "Game Repo", and its artwork
  copied to `userdata/<id>/config/grid/` as Steam names it (`<appid>p` portrait,
  `<appid>` banner, `<appid>_hero`, `<appid>_logo`, `<appid>_icon`). The shortcut's id is
  Steam's own rule (CRC32 of program and name, with the top bit set), so the same game
  keeps its id.
- `shortcuts.vdf` is binary; the app reads it, keeps every shortcut that isn't its own,
  replaces its own (tagged "Game Repo") with the current list and writes it back. Only
  while Steam is closed (the app checks and says so); the file is backed up first
  (`shortcuts.vdf.gamerepo-<time>`, the last five kept), and *Put back the shortcuts as
  they were* restores the latest backup and removes the artwork it added.
- Artwork: from Steam's CDN for a game with a Steam id, else GOG's images, else
  LaunchBox's; fetched once into the game's media folder.

**Not in Phase 4**: running installers (unpack or *Installed at…* instead), emulated
games in Steam (a launcher command per system, as Steam ROM Manager does), DLC and
version choice beyond keeping the files, sources that need an account (ScreenScraper,
IGDB, TheGamesDB: Phase 5), scraped media for ES-DE (Phase 5).

**Decisions proposed for Phase 4** (defaults the build follows unless changed)

- **D25** PC games are in their own folder (`<library>/PC/` by default), listed from
  their `game.json` files, not scanned as a folder with games.
- **D26** Import is an Organise change (copy or hardlink by default, move if chosen),
  with the preview, journal and Undo; duplicates are found by SHA1.
- **D27** Phase 4's sources are Steam, GOG and LaunchBox (no accounts); their order and
  LaunchBox's database are kept on this computer.
- **D28** Steam's shortcuts are written only while Steam is closed, backed up each time,
  and the app's own are tagged "Game Repo" so the rest are never touched.

### Phase 4 notes (built 2026-10-17)

- **Core**: `pcgames.rs` (D25: the PC games folder, library.json `pc.folder`; `game.json`
  per game as `PcGame`, unknown keys kept in `extra`; the inbox read into `Item`s: GOG
  installers grouped with their `.bin` parts and patches, discs with their tracks,
  folders walked; each hashed, looked inside (a folder's files, a ZIP's names and small
  files, other archives under 256 MB), then named, then searched; `plan_import` makes the
  Organise change, D26; `unpack` and `remove_unpacked`), `identify.rs` (D27: the sources,
  their order in config.json `sources`, every address in `source_urls`; Steam's store
  search and appdetails, GOG's catalogue and api.gog.com products, LaunchBox; `best` for
  the import, which checks the year after fetching details since Steam's search has
  none), `launchbox.rs` (Metadata.zip streamed into `<data dir>/launchbox.sqlite`: games,
  alternate names, images; scored by words), `steam.rs` (D28: binary VDF read and written
  back byte for byte, keys read in any case; the shortcut id; Steam's folder from the
  registry or the usual places; users from `userdata/` and `loginusers.vdf`, the latest
  sign-in first; shortcuts written with their grid art and a record in
  `<data dir>/steam/<user>.json`), `addgame.rs` (Add a game… for other systems).
  `api.rs` routes `pc_*`, `identify_*`, `sources*`, `launchbox_fetch`, `steam_*` and
  `add_*` to `pc_call`; `organise_run` fetches an import's artwork afterwards
  (`game.json` keeps the URLs as `art` until then) and scans an add's files, returning
  what each is (`added`). The command line has `pc`, `identify`, `sources`, `launchbox`,
  `steam` and `add`.
- **Checked against the sources' real shapes** (a research pass reading Steam ROM
  Manager, Heroic, Lutris, Playnite, RomM and innoextract, and the live Steam and GOG
  answers): Steam's store answers `null` when it's had too many requests, keys appdetails
  by another id now and then, and HTML-escapes descriptions; many games keep their library
  art under a hashed folder, which `IStoreBrowseService/GetItems` (no key) names, so that
  is asked first and the fixed names are the fallback. A `goggame-*.info` for a DLC sits
  beside the game's (only `gameId == rootGameId` counts) and paths may use `//`;
  `innoextract --gog-game-id` prints just the id with `--silent`. Steam stopped writing
  `MostRecent`, so the latest `Timestamp` is the user signed in last.
- **The page**: PC games (the list, a game's panel with its title, program, Unpack and
  Identify, Import… and its review list, Add to Steam…), the Identify dialog (which
  takes the review list's or Add's place and comes back to it), Add a game… on the Audit
  page's ⋯ menu, Settings › PC games, Sources and Steam, innoextract in Settings › Tools.
- **Not as designed**: *Installed at…* is `installed` in `game.json` and `pc set`'s
  program can be any path, but the page has no button for it yet; Steam's *Put back*
  removes the app's shortcuts and their art (keeping yours) instead of restoring the
  latest backup, which would lose shortcuts you added since; Add a game… doesn't guess
  the system from the extension (the Audit page's system is chosen) and its DAT match is
  named by Rename these on the Misnamed list rather than a button of its own.
- **To check on a real set** (Jerred): import a few GOG installers and zipped games from
  an inbox; Identify one; Unpack a GOG installer (with innoextract in the tools folder);
  Add to Steam with Steam closed, then open Steam and look at the shortcuts' artwork.

### Phase 5 design (written 2026-10-17; Jerred asked for it to be built straight away)

Phase 5 fills the library with each game's **details, pictures, videos and manuals**
(3.6), lets the user **attach their own documents** one at a time or in bulk and find
them on a **Documents** page (3.8), and has every export **choose what it carries**
(D30). Identify gains the sources that need an account (D24).

**A game's folder (D13, D32)**

- A DAT game's folder is `_library/games/<system>/<DAT game name>/` (the name made safe
  for a folder), holding `game.json`, `media/` and `docs/`. It is made the first time
  anything is kept for the game. A ROM no DAT knows keeps Phase 4's
  `_library/games/<system>/<SHA1>/`.
- `game.json`: `id` (made once), `platform`, `name` (the DAT game's name), `dat` (the
  DAT's name), `roms` (name, size, CRC32, SHA1 of each of the game's ROMs, from its DAT),
  `title`, `year`, `ids` (screenscraper, igdb, thegamesdb, launchbox…), `details`
  (description, developer, publisher, released, genres, players, rating), `scraped`
  (when, and which source gave each field and picture), `review` (the candidates when a
  scrape wasn't sure). Unknown keys are kept.
- The game is found by its ROMs' hashes, not its name (D13): the index keeps every
  `game.json`'s ROMs (`meta_games`, `meta_roms`), so a DAT game is joined to its folder
  by SHA1, or CRC32 and size. A DAT update that renames the game still finds the folder;
  the folder keeps its old name until the next scrape of that game, which renames it
  (Phase 6 makes that a journalled change).
- The index reads the game folders when the library opens and after every scrape,
  attach or import, by each `game.json`'s size and modified time, so a hundred thousand
  of them are read once.

**Scraping (3.6, D30)**

- *Scrape…* on the Metadata page, for: a system's games in the library, **every game in
  the system's DAT** (owned or not), or a collection. The dialog chooses:
  - **sources**, in order, from those set up in Settings › Sources (off ones can be
    turned on for this scrape);
  - **details** to take: description, developer, publisher, release date, genres,
    players, rating;
  - **pictures and more**: box front, box back, 3D box, screenshot, title screen,
    marquee (logo), fan art, cartridge or disc, video, manual; each from the first source
    in the order that has it, or from one source chosen for that kind;
  - **regions** preferred for names and pictures (from the DAT game's region first,
    then the list, `us, eu, wor, jp` by default);
  - **games that have something already**: fill in what's missing (the default),
    replace, or leave them.
  The choices are saved in library.json `scrape` as the next scrape's defaults.
- Each game is asked of the sources in order. **ScreenScraper** is asked by the ROMs'
  hashes (CRC32, MD5 when known, SHA1, size and name), which works for games the user
  doesn't have, since the DAT records the hashes; then **IGDB**, **TheGamesDB** and
  **LaunchBox** by the DAT game's title (its name without the tags) and system. A
  name-only answer is taken when its title is the same (ignoring case, punctuation and
  a leading "The") and its year agrees with the DAT's, where both have one; otherwise the
  best few are kept as the game's `review` and it is listed under **Needs a look**, where
  Identify settles it.
- A scrape is a job (progress, Stop). Each source has its own pace: ScreenScraper one
  request at a time (its free accounts allow one thread) and slowing down when it says
  it's busy, IGDB four a second, TheGamesDB and the rest one a second. Every answer is
  kept on this computer (`<data dir>/scrape-cache/`) for a week, so a stopped scrape
  starts again where it stopped.
- Pictures go in `media/` by kind (`cover`, `back`, `box3d`, `screenshot`,
  `titlescreen`, `marquee`, `fanart`, `physical`, `video`), as Phase 4's PC artwork does.
  A scraped manual is a document of kind *manual* in `docs/`, named
  `Manual (ScreenScraper).pdf`, and never replaces one of the user's.

**Sources that need an account (D8, D24, D33)**

- **ScreenScraper**: a ScreenScraper account (user name and password) and the app's
  developer id and password, which ScreenScraper gives each application on request.
  Game Repo has none yet, so Settings › Sources has a place for all four; the app
  works without them.
- **IGDB**: a Twitch developer application's client id and secret (free); the app
  fetches the access token and renews it.
- **TheGamesDB**: an API key (free, on request from TheGamesDB).
- The keys are kept on this computer in config.json `source_keys`, never in the library
  (D33). Settings › Sources says which sources are ready and which need a key, and
  *Check* tries them.
- Identify (Phase 4's dialog) searches these too, in the same order.

**The Metadata page**

- A system's games (owned, or every game in its DAT) with what each has: details,
  pictures, documents, and whether it needs a look. Search and paging as the Audit
  lists do. *Scrape…* above it.
- A game's panel: its title, year, details, pictures (the video plays), its documents
  (opened in the side viewer), *Attach documents…*, *Identify…* (the dialog, with the
  scrape's candidates first when it needs a look), *Scrape this game* and *Clear* (the
  game's scraped details and pictures go; the user's documents stay).
- **Needs a look**: the games a scrape wasn't sure about, each with its candidates.

**Documents (3.8)**

- A game's documents are the files in its `docs/` folder. `docs/docs.json` keeps each
  one's kind, title and source (missing ones are guessed from the name and format:
  manual, guide, FAQ, map, poster, box scan, cartridge or disc scan, soundtrack, readme,
  magazine, other). Documents of no game live in `_library/docs/` (by system, or
  General) with a `docs.json` of their own.
- **Attach documents…** (a game's panel, or files dropped on it) and **Import
  documents…** (the Documents page, for a folder) are one change: the files picked or
  the folder's (walked), each paired with a game (Import) and given a kind; a review
  list shows each file with its game, how sure the pairing is, and its kind, and lets
  each be changed (search for another game, *No game*, or *Leave out*); then the
  preview, and the change copies (or moves) the files into the games' `docs/` folders
  and writes their `docs.json`, journalled with Undo.
- Pairing: the file's name, without its extension, the kind words ("manual", "guide",
  "FAQ"…) and the tags, compared with the DAT games' titles of the system chosen (or
  every system with a DAT, the system's name in the path deciding when it can):
  the same title is *sure*, a close one (by words in common) *likely*, else none.
- **The Documents page** lists every document: title, kind, game, system, source, size.
  Search covers titles, file names and the **text inside** PDFs, text and Markdown
  files (read once into the index's full-text table on this computer, as a job), with
  filters by kind, system and source. A document opens in the side viewer (PDFs in the
  system's PDF viewer, pictures, text and Markdown as text, audio plays); *Open
  outside* uses the program Windows chooses. Model Library's viewer carries over.

**Exports choose what they carry (D30, D34)**

- The Export dialog gains **What it carries**: which details go in the gamelist, which
  pictures (and the video), manuals and other documents, and the **largest picture
  size** (as they are, or 1920, 1280, 640 or 320 pixels on the longest side, made
  smaller by the app as JPEG or PNG; a handheld's SD card wants small ones). The
  choices are kept with the export and used by *Update*.
- **ES-DE**: each game's gamelist entry gets the details chosen (name, desc, rating,
  releasedate, developer, publisher, genre, players), replacing those the export wrote
  before and keeping the user's other entries and fields; pictures go to
  `<ES-DE>/downloaded_media/<system>/<covers|backcovers|3dboxes|screenshots|
  titlescreens|marquees|fanart|physicalmedia|videos|manuals>/<the game's file name>.<ext>`.
- **A plain folder**: pictures and documents beside each game's file, in a folder named
  after it, when chosen.
- Pictures and documents are copied (hardlinked on the same drive) as the export's
  steps, checked, recorded, set aside by *Update* when they go, and undone with it.
- Steam's grid artwork (Phase 4) is unchanged.

**Not in Phase 5**: renaming a game's folder when its DAT renames it (Phase 6), the
Library page with thumbnails and filters by metadata (Phase 6), arcade metadata
(Phase 7), MobyGames (Phase 8), device profiles (Phase 5b), magazines (D31), reading text
from scanned PDFs (only PDFs with text are searched inside).

**Decisions proposed for Phase 5** (defaults the build follows unless changed)

- **D32** A DAT game's folder is named after it and found by its ROMs' hashes, recorded
  in its `game.json`; the index keeps them for joins.
- **D33** Sources' keys are kept on this computer (config.json `source_keys`), not in the
  library; the scrape's choices are the library's (library.json `scrape`).
- **D34** Documents are kept by kind in `docs.json` beside them; their text is searched
  from the index, read once.
- **D35** An export keeps what it carries with it; the app makes pictures smaller itself
  (no external tool).

### Phase 5 notes (built 2026-10-17)

- **Core**: `meta.rs` (D32: a DAT game's folder and its `game.json`; the index's
  `meta_games` and `meta_roms`, read from each `game.json` by size and modified time;
  the Metadata list, a game's panel, Clear), `scrapers.rs` (ScreenScraper's `jeuInfos`
  by hash and `jeuRecherche`, IGDB's Apicalypse queries with a Twitch token renewed on
  401, TheGamesDB's `ByGameName`, `ByGameID`, `Images` and its genre, developer and
  publisher names; each source paced, its answers kept a week in
  `<data dir>/scrape-cache/`, its errors said in plain words (ScreenScraper's are French
  text and status codes); `KEYS`, `needs`, `check`), `scrape.rs` (the scrape's
  `Options`, `ask` for each game in the sources' order, `apply`, `pick`), `docs.rs`
  (D34: the documents, `docs.json`, the index's `docs` and its FTS5 table `docs_text`,
  text from PDFs read with lopdf (capped at a megabyte a document), `search` with
  snippets, `to_html` with pulldown-cmark, the import's `read_items` and `plan`), and in
  `export.rs` (D35) `Carry`, the gamelist's details merged into the entries already
  there, pictures and manuals into ES-DE's media folder (its `MediaDirectory` setting
  when set) or beside each game, and the `image` step that makes pictures smaller with
  the image crate. `identify.rs` searches ScreenScraper, IGDB and TheGamesDB too, when
  their keys are set. New index migration: "the games' folders and their documents".
- **Checked against the sources' real shapes** by reading ES-DE's, Skyscraper's and
  RomM's clients and TheGamesDB's server code (the live services aren't reachable from
  the build session): ScreenScraper sends numbers as strings, its rating out of 20, and
  only media whose `parent` is `jeu` are the game's; its media region order is
  `wor, us, eu, jp` after the user's. The tests serve stand-ins for all three.
- **The page**: Metadata (system picker, the counts as tabs: in the library, every game,
  needs a look, nothing yet; a game's panel with its candidates, Scrape…, Identify…,
  Attach documents…, Clear), the Scrape… dialog, Documents (search, kind, system and
  source filters, the viewer with Model Library's PDF frame), Import documents… with its
  review list and game picker, the Export dialog's *What it carries*, Settings › Sources'
  keys and Check. Metadata and Documents replace the last of the pages still to come.
- **Not as designed**: a game's folder is found by holding exactly its ROMs (CRC32 and
  size), else by its DAT name on the same system, rather than by any one ROM's hash: a
  ROM two games share (Epsilon's track that is Beta's ROM, in the tests) mustn't decide
  it. The page's Scrape… offers a system's games or its whole DAT; a collection's games
  (and chosen ones) are scraped from the command line or a game's panel. The picture
  sizes offered are 320, 480, 640, 800 and 1080 pixels (handheld screens), not 1920 and
  1280. Files dropped on a game's panel aren't attached yet; Attach documents… picks
  them. The index reads the game folders when the Metadata or Documents page opens and
  after every change, rather than when the library opens.
- **To check on a real set** (Jerred): set a TheGamesDB key or an IGDB application in
  Settings › Sources and press Check; scrape a small system (Game Boy, say) and look at a
  few games' panels; import a folder of guides and look at the pairings before bringing
  them in; search the Documents page for a word inside one; export a collection to ES-DE
  with pictures and details ticked and open ES-DE. ScreenScraper needs a developer id
  and password for Game Repo, which ScreenScraper gives on request (its forum).

### Phase 5b design (written 2026-10-17; Jerred asked for layouts the user can change)

Phase 5b exports a collection to an **SD card in the layout a device's firmware reads**:
muOS, Knulli, ROCKNIX, or ES-DE on Android or Linux (3.10, D18, D29). Each card gets
the firmware's ROM folders, its game lists, and the pictures, descriptions and manuals it
shows, within the card's size limit. Jerred asked (2026-10-17, D36) that these layouts
not be fixed in the code: new firmwares and frontends come along and change, so each
layout is a **JSON file that can be copied and edited**, and the app has a **visual
editor** that shows what an export would write, folder by folder, lets the user change
it, and saves it as a new layout.

**A layout is a JSON file (D36, D37)**

- The **built-in layouts** ship with the app: *ES-DE* (Phase 3's export, on this
  computer), *ES-DE on Android or Linux*, *Knulli*, *ROCKNIX*, *muOS* and *Plain folder*.
  They can't be changed; a change to one is saved as a new layout.
- The user's own layouts are files in the library, `_library/layouts/<id>.json` (with
  its collections and exports, so they move with it). *Import a layout…* reads a `.json`
  file, *Save as file…* writes one to give to someone else, and *Open the folder* shows
  them, so a layout can be shared or edited in any text editor.
- A layout says where everything goes as **paths made of tokens**, starting from a
  **place** the Export dialog asks for:
  ```json
  {
    "format": 1,
    "id": "knulli",
    "name": "Knulli",
    "about": "Knulli's SHARE partition: a folder per system with its gamelist.xml and media beside it.",
    "places": [{ "id": "card", "label": "The SD card's SHARE partition" }],
    "systems": { "megadrive": "megadrive", "pce": "pcengine", "3do": null },
    "games": { "path": "{card}/roms/{folder}/{file}", "names": "dat" },
    "gamelist": {
      "kind": "es-xml", "path": "{card}/roms/{folder}/gamelist.xml",
      "fields": { "description": "desc", "developer": "developer", "publisher": "publisher",
                  "released": "releasedate", "genres": "genre", "players": "players", "rating": "rating" }
    },
    "media": {
      "cover":      { "path": "{card}/roms/{folder}/images/{stem}-thumb.{ext}",  "tag": "thumbnail" },
      "screenshot": { "path": "{card}/roms/{folder}/images/{stem}-image.{ext}",  "tag": "image" },
      "marquee":    { "path": "{card}/roms/{folder}/images/{stem}-marquee.{ext}", "tag": "marquee" },
      "video":      { "path": "{card}/roms/{folder}/videos/{stem}-video.{ext}",  "tag": "video" },
      "manual":     { "path": "{card}/roms/{folder}/manuals/{stem}-manual.pdf",  "tag": "manual" }
    },
    "text": {},
    "pictures": { "max": 640, "as": "keep" },
    "collection": null
  }
  ```
  - **Tokens**: `{<place>}` (where a place is on this computer), `{folder}` (the
    system's folder in this layout), `{system}` (the system's id), `{system_name}` (the
    layout's name for the system, else the app's), `{file}` (the game's file or folder,
    as exported), `{stem}` (that without its extension), `{title}` (the game's title),
    `{ext}` (the picture's or document's own extension).
  - **`systems`**: the layout's folder for each system; a system not listed uses its id
    (ES-DE's name, which most firmwares share). An entry can be an object,
    `{ "folder": "SFC", "name": "Nintendo SNES-SFC" }`, when the firmware also names the
    system (muOS's catalogue). `null`: the firmware doesn't run it, so its games are
    left out and the export says why.
  - **`gamelist`**: `es-xml` (EmulationStation's `gamelist.xml`, which ES-DE, Knulli,
    ROCKNIX and Batocera read), with the tag each detail goes in; a picture with a `tag`
    is written into the entry too, as a path relative to the gamelist (`./images/…`).
    ES-DE's own layout tags none, since ES-DE finds them by name. `null`: no gamelist
    (muOS). Phase 8a adds `pegasus`, `retroarch` and `launchbox` ("Phase 8a notes").
  - **`media`**: where each kind of picture (meta::MEDIA), the video and the manual go;
    a kind left out isn't offered. **`text`**: details written as text files (muOS's
    description, `{ "description": { "path": "…/text/{stem}.txt" } }`).
  - **`pictures`**: the size pictures are made for this device (the Export dialog can
    change it) and `as`: `keep`, or `png` for a firmware that only shows PNG (muOS).
  - **`collection`**: `esde-cfg` writes ES-DE's custom collection (Phase 3); `null`
    writes none.
  - `format` is the file's version: a layout from a newer Game Repo is refused in plain
    words, and keys the app doesn't know are kept. A copy keeps `copied_from` (the
    built-in's id and version), so the editor can say when the built-in has changed
    since.
- **Checked when it's saved or imported**, each problem said beside the line it's on:
  every path starts with a place; no `..`; every token is known; the games' path has
  `{file}`; a game's picture, text or manual path has `{stem}`, `{file}` or `{title}`;
  two kinds don't write the same file; a gamelist's tagged pictures are under the
  gamelist's folder.

**The built-in layouts** (each checked against its firmware's documentation as it's
built; what couldn't be confirmed there is said in the notes)

- **ES-DE** (this computer): places *ROMs folder* and *ES-DE's folder*; exactly what
  Phase 3 and 5 write today, custom collection included.
- **ES-DE on Android or Linux**: one place, the card. `{card}/ROMs/{system}/{file}`, and
  ES-DE's `gamelists/` and `downloaded_media/` in `{card}/ES-DE/`, to be copied to the
  device's ES-DE folder or used by pointing ES-DE's media folder at the card. ES-DE on
  Android keeps its own folder on internal storage, which a card can't reach.
- **Knulli**: `{card}/roms/{folder}/{file}` on the SHARE partition (Knulli's
  documentation: "only scans for games in the subfolders of the roms folder"; folder
  names are case-sensitive), with each system's `gamelist.xml`, `images/`, `videos/`
  and `manuals/` beside its games, as in the example above.
- **ROCKNIX**: `{card}/roms/{folder}/{file}` (ROCKNIX's documentation: the card's `roms`
  folder, `/storage/roms` on the device), with the same gamelist and media as Knulli.
- **muOS**: `{card}/ROMS/{folder}/{file}`, and its catalogue,
  `{card}/MUOS/info/catalogue/{system_name}/box/{stem}.png` (box front),
  `…/preview/{stem}.png` (screenshot) and `…/text/{stem}.txt` (description); no
  gamelist; pictures as PNG. The catalogue's system names are those of muOS's
  `info/assign/<system>.ini` (`catalogue=`), such as "Nintendo SNES-SFC" (muOS's
  documentation, *Artwork*).
- **Plain folder**: Phase 3 and 5's plain folder, pictures and documents beside each
  game.
- Pictures are made 640 pixels at most for the handhelds by default (the screens are
  640×480 or smaller), as they are now for Phase 5's exports (D35).

**The editor (Settings › Layouts)**

- On the left, the layouts: the built-in ones (marked *built in*) and the user's own,
  with *New from…*, *Import a layout…*, *Save as file…* and *Remove*.
- In the middle, **On the card**: a folder tree of what an export with this layout would
  write, worked out from a sample: the first few games of up to three systems of a
  collection chosen above it, with their own pictures and manuals; or, with nothing in
  the library yet, a stand-in game per system. Each file says what it is (the game, box
  front, gamelist, description…). Folders open and close; an empty kind (a game with no
  video) is drawn faintly, so it can still be chosen.
- On the right, whatever is chosen in the tree: a file's path, with its tokens as
  buttons to put in and what it comes to for the sample game shown under it; its
  gamelist tag; *Leave it out*. A system's folder: its folder name and the name the
  firmware gives it, or *Not on this device*. The gamelist: on or off, where it goes,
  and the tag for each detail. The pictures' size and format. Every change redraws the
  tree at once, and problems are listed under it.
- **Save**: a built-in layout is never changed, so the first change makes a draft and
  Save asks for its name and saves it as a new layout (*Knulli (mine)*). The user's own
  layout is saved in place; *Save as new…* copies it.
- **JSON**: the layout as text, editable, checked as it's typed, for copying to and from
  a forum post or another computer.
- *Compare with the built-in* shows what a copy changed, when it was copied from one.

**Exporting to a card**

- The Export dialog's targets are the layouts (ES-DE first, then the devices, then the
  user's own). It asks for the layout's places (a card's drive, `E:\`, say), and the rest
  is as before: what it carries (only kinds the layout has a place for), picture size,
  Update, Check, Undo.
- **One engine (D38)**: Phase 3's ES-DE and plain-folder exports become the built-in
  *ES-DE* and *Plain folder* layouts run through the same code; a test checks they write
  exactly what they wrote before. Exports made before keep working, as those layouts.
- An export remembers its layout's id. *Update* uses the layout as it is now, so after
  the layout is changed, files it no longer wants are set aside and the new ones written,
  as Phase 3 does when a collection changes.
- **Size limit**: the export adds up the games and everything it carries, and says so
  before it starts when that's more than the collection's size limit or the card's free
  space.
- Gamelists are merged as they are for ES-DE (D35): entries for the exported games are
  added or updated, and the device's own entries (play counts, favourites) kept.

**BIOS files (D40)**

Jerred asked (2026-10-17) for each system's BIOS files to be kept as a set of their
own: a separate category, audited for what each system is missing, and exported with a
set of games so another device has what they need.

- **What a system needs** comes from a **BIOS DAT**: libretro's `System.dat` (its public
  database, `dat/System.dat`, which lists every core's BIOS and firmware files with their
  sizes and hashes, grouped by system) is offered by *Get starter DATs* beside the
  game DATs, and any other BIOS DAT (a firmware's own list, one made by hand) can be
  imported as a system's BIOS DAT. A file a system needs is *required* or *optional* as
  the DAT says (libretro's marks some optional), and keeps its folder (`dc/dc_boot.bin`,
  `np2kai/font.bmp`), since cores look for it there.
- **The BIOS page** (in the nav after Audit): each system with a BIOS DAT, its files as
  *Have*, *Missing* or *Wrong* (a file of the right name whose hashes don't match, a bad
  dump or another region's), required ones first, and the systems missing a required
  file at the top. Found anywhere in the folders with games, by hash like any game
  (Phase 1's scan), so nothing has to be moved first. *Report* saves the list of what's
  missing, as Phase 1's reports do.
- **The BIOS set**: *Gather the BIOS files* puts a copy of each one found into the
  library's own `BIOS/<system>/` folder (named and nested as its DAT says; hardlinked on
  the same drive, D5), as an Organise change with a preview and Undo. That folder is a
  folder with games like the others, scanned with them, so the set stays audited.
- **Exported with the games**: the Export dialog's *What it carries* gains **BIOS files
  for these systems** (required ones, or optional ones too), for the systems the
  collection's games are on. Each layout says where they go, as `"bios": { "path": … }`,
  with the token `{bios_file}` (the file's name with its DAT folder): Knulli
  `{card}/bios/{bios_file}`, ROCKNIX `{card}/roms/bios/{bios_file}`, muOS `{card}/MUOS/bios/{bios_file}`, ES-DE on
  Android or Linux `{card}/BIOS/{bios_file}`, to point RetroArch's system folder at,
  and the plain folder `{out}/BIOS/{system_name}/{bios_file}`. The editor shows them in
  the tree like the rest. Each layout's BIOS folder is checked against its firmware's
  documentation when it's built.
- Game Repo never ships, downloads or names a source for BIOS files: it audits and
  copies the user's own (6, legal notes).

**Not in Phase 5b**: converting games on the way to the card (a format the device can't
play is the collection's to choose; 3.9's convert-on-export comes later), `.m3u` lists
for multi-disc games, writing to a device over the network (Phase 9), reading a card's
own layout to make a layout from it, ArkOS and Batocera (if asked for).

**Decisions proposed for Phase 5b** (defaults the build follows unless changed)

- **D37** Layouts are JSON files: built-in ones in the app, the user's own in the
  library (`_library/layouts/`); a built-in one is changed only by saving a copy.
- **D38** One export engine: ES-DE and the plain folder are built-in layouts like the
  devices' ones.
- **D39** The editor's tree is worked out from the user's own games (a collection's
  first few), not a fixed example, so it shows the names the card will really hold.
- **D41** A system's BIOS files are known from a BIOS DAT (libretro's `System.dat` by
  default) and gathered into the library's `BIOS/<system>/`, as copies.

### Phase 5b notes (built 2026-10-17)

- **Core**: `layout.rs` (D36, D37: the layout's JSON, unknown keys kept and a newer
  `format` refused; places, tokens, `expand`, `check`; the built-in layouts compiled in
  from `desktop/core/layouts/*.json`, the user's in `_library/layouts/<id>.json`, saved
  as a copy with `copied_from {id, version}`, imported and written as files), `bios.rs`
  (D40, D41: BIOS DATs kept as the system `bios`; libretro's System.dat, one game with a
  comment before each system's files, read as a game per system by `by_system`;
  `ALIASES` from libretro's system names to Game Repo's; the summary, the report,
  `gather_plan`, `found_for`), and `export.rs` (D38: `plan` works only from the layout;
  Phase 3's `target`, `out` and `esde` are mapped onto the built-in `esde` and `folder`
  layouts, so exports made before keep working, and the Phase 3 and 5 tests pass
  unchanged; text files for muOS; BIOS files; `sample` and `preview` for the editor).
  The commands are `layouts`, `layout_*`, `bios`, `bios_report`, `bios_gather_plan`;
  `export_plan` takes `layout` and `places`. A DAT import's answer `"*"` names the
  platform for every DAT in it (Import a BIOS DAT…).
- **The page**: *Export layouts* is a page of its own, in the menu after Collections and
  linked from Settings, rather than a Settings section: three columns didn't fit there.
  Its ⋯ menu has Import a layout…, Save as a file…, Open the layouts folder, Save as a
  new layout…, Undo the changes and Remove; there's no *New from…*, since changing any
  layout and saving makes the new one. *BIOS files* is in the menu after Audit, with
  Gather…, Get libretro's list…, Import a BIOS DAT… and the report. The Export dialog
  picks a layout, asks for its places, and offers in *What it carries* only what the
  layout has a place for, its picture size chosen from the layout's.
- **Not as designed**: libretro's System.dat marks no file required or optional, so the
  BIOS page and the export don't either: a system's files are listed as its DAT lists
  them, and the export carries every one the library has for the collection's systems.
  The BIOS page lists the systems you have games for first. Gathered files go in
  `BIOS/<the DAT's name for the system>/` (`BIOS/Nintendo - Gameboy/`), taken out of a
  ZIP when that's where it is; an export carries loose files only, so a BIOS file in a
  ZIP is exported once it's gathered. The plain
  folder's BIOS path is `{out}/BIOS/{dat_name}/{bios_file}`. A picture with a gamelist
  tag must be under the system's games folder, since gamelists give `./` paths. The
  export's size check is the drive's free space, as before; the collection's size limit
  is still said in the dialog from the games' size alone.
- **Tests**: the core's layout tests (the built-in layouts pass their check, paths made
  from places and tokens, the check's problems and where they are, a built-in changed by
  saving a copy and a newer format refused), a collection exported to Knulli's and muOS's layouts and again
  after a layout is changed, the editor's preview with a stand-in and a clash, and BIOS
  files audited, gathered and exported; the page test gets libretro's list from a
  stand-in, audits and gathers, edits Knulli's layout in the tree (a system's folder,
  a path that breaks it), saves it as *Knulli (mine)*, and exports to a card in it with
  the BIOS files.
- **To check on a real card** (Jerred): the layouts follow each firmware's documentation
  and Batocera's scraper, not a real card. Export a small collection to each device's
  card with pictures and BIOS files ticked and look at it on the device: Knulli's and
  ROCKNIX's picture names (`images/<game>-thumb.png`, `-image`, `-marquee`), muOS's
  catalogue folders (its names for systems other than Game Boy and SNES), Batocera's
  folder names (`megadrive`, `wswanc`, `gamecube`…) and each BIOS folder. A
  `gamelist.xml` from a device that scraped its own games would settle the picture
  names. Anything wrong can be put right in a copy of the layout, and the built-in one
  fixed in the next release.

### Phase 6 design (written 2026-10-17)

Phase 6 brings one page for every game the library holds, across every system, browsed
by its pictures and found by its details, and a page for each game. It also ties off
what Phases 3 and 5 left: renaming a game's folder when its DAT renames the game, and
scraping or attaching from the page instead of the command line.

**What the Library shows**

- **Every game you have**: each DAT game with a file that matches it, in each system's
  DAT in use (the audit's *Have*). Each PC game (`PC/<Title> (<Year>)/game.json`). Each
  game Add a game… kept that no DAT knows (`_library/games/<system>/<SHA1>/`). BIOS
  files stay on their own page.
- A switch shows **every game in the DATs** instead, so games you've scraped but don't
  have can be browsed too, drawn faintly.
- All regions are shown by default. *One per title* keeps one game of each title, in
  the collection rules' region order (Phase 3's 1G1R).

**The index (D42)**

- A new table, `library`, holds one row per game:
  - what it is: the kind (DAT, PC or added) and its key
  - its system, DAT name, title, and the name it sorts by (*The Legend of Zelda* under L)
  - its details: year, developer, publisher, players, rating, regions, languages
  - its state: whether you have it, its folder, the picture shown for it, which kinds
    of media it has, how many documents, and its size on disk
- Genres and other details with several values go in `library_values (game, field,
  value)`, indexed by field and value. Search uses an FTS5 table of the title, the DAT
  name, the description, the developer and the publisher.
- `meta_games` gains the details read from `game.json` (a new migration), so the
  library is built from the index without opening a folder.
- It's rebuilt **one system at a time**, in a transaction, when that system's audit
  generation or its game folders change. A scan that touches one system rebuilds only
  that one.
- Lists page through it with keyset paging (the last row's sort key). Each filter's
  counts come from one GROUP BY over the filtered games, with the top 50 values shown
  and the rest searchable.
- **Target**: 200,000 games, a page of the list in under 100 ms, the filter counts in
  under 300 ms, on a mid-range laptop. A timing test checks it, as Phase 1's do.

**Pictures in the grid (D43)**

- **Thumbnails** are made from the game's cover, else its 3D box, screenshot or title
  screen. A PC game uses its portrait cover. They are 256 pixels on the long side for
  the grid (512 for the large size), as JPEG.
- They're kept on this computer, never in the library: `<data dir>/thumbs/<library
  id>/`, keyed by the picture's path, size and modified time, so a new picture makes a
  new thumbnail. The newest 50,000 are kept.
- Each is made on first request, at most four at once, and served by `library://` like
  the pictures themselves. The page loads only the ones in view (Model Library's
  IntersectionObserver queue).
- A game with no picture shows its title's first letter on its system's colour.

**The page**

- **Command bar**: search (titles, names, descriptions, developers), the view switch
  (Model Library's `ViewSwitch`, with grid, list and table), the sort (title, system,
  year, rating, size, file date) and ⋯.
- **Filters**, on the left, each with counts: System, Genre, Year (by decade, opening to
  years), Developer, Publisher, Players, Rating (at least), Region, Language, *Has*
  (pictures, description, manual, documents, video), *Needs a look*, and *In a
  collection*. Values within one filter combine with OR; separate filters combine with
  AND. The filters in use show as chips above the games, each with ×, and *Clear*. They
  are kept in the page's address, so Back works and a view can be bookmarked.
- **Grid**: covers in three sizes, each with its title and the system as a badge. The
  grid is virtualised (only the rows in view are drawn) and pages are fetched as it
  scrolls, since Model Library's "Show more" won't do for 200,000 games. **List**: a
  row per game with a small cover. **Table**: title, system, year, developer, genre,
  players, rating, region, size and status, with sortable columns.
- **Group by** system, genre, decade or developer: a heading for each group, with its
  count, in any view.
- **Select**: click, Ctrl or Shift, and Ctrl+A for everything filtered, with Model
  Library's keys. What's selected can be:
  - *Added to a collection…*
  - *Scraped…*
  - *Converted…*
  - given *Attach documents…* (for one game)
  - *Shown in folder*
- **Save as a collection…**: the filters become a new collection's rules, so it keeps
  up as games are scraped. Collections gain rules for genre, year, developer,
  publisher, players and rating.
- **The panel** (Model Library's inspector) shows the chosen game's cover, details and
  actions, and *Open* goes to its page.

**A game's page** (`#/game/<id>`)

- Its pictures as a gallery, video included, and its details, each saying where it came
  from.
- **Edit** any detail by hand. It's kept in `game.json` `edited` and wins over later
  scrapes (D44).
- Its documents, in the side viewer.
- Its files: where each is, its format and size, the audit's word on it, *Convert…* and
  *Show in folder*.
- Its DAT's facts: region, languages, revision, and what it's a clone of.
- The collections it's in, to add it to or take it out of.
- *Scrape…*, *Identify…*, *Attach documents…*, and **files dropped on the page are
  attached** (also on the Metadata page's panel).
- Previous and next go through the list it was opened from.

**Loose ends**

- **A game's folder renamed when its DAT renames it (D45)**: after a DAT import, the
  games whose folders have their old names are offered as one change (*Rename 12
  games' folders to their new names*), journalled with a preview and Undo. Until then
  the folder is still found by its ROMs. The command line has `games rename-folders`.
- *Scrape…* for a collection or for the games selected on the Library page (until now
  only on the command line).
- The About page's library layout and the CHANGELOG map follow.

**Not in Phase 6**: starting games (the frontends do that), favourites and play counts
(those are the frontends' too; Phase 8 may read them back), arcade sets (Phase 7),
MobyGames and magazines (Phase 8).

**Decisions proposed for Phase 6** (defaults the build follows unless changed)

- **D42** The Library page reads a `library` table in the index on this computer, rebuilt
  one system at a time, never a file in the library.
- **D43** Thumbnails are a cache on this computer (`<data dir>/thumbs/`), made from the
  library's own pictures when first shown.
- **D44** A detail edited by hand is kept in `game.json` and wins over later scrapes,
  until it's cleared.
- **D45** A game's folder is renamed to its DAT's new name only as a change the user
  runs, with a preview and Undo, never by itself.

### Phase 6 notes (built 2026-10-17)

- **Core**: `browse.rs` (D42: the `library` table, `library_values` and the FTS5 table
  `library_text`, a new migration that also gives `meta_games` the details and picture
  from `game.json`; `refresh` rebuilds a system when its stamp changes, kept in
  `index_meta` as `library:<system>`, PC games being a system of their own; `query`,
  `facets`, `keys`, `overview`, `game` and `edit`; `matching` for collection rules;
  thumbnails and `prune`, D43). `meta.rs` gains `edit_value`/`edit_dir` (D44, the edit
  marked in `game.json` `edited` and `scraped[field] = "you"`, skipped by
  `merge_details`) and `rename_folders_plan` (D45, an Organise change of kind
  `folders`, run and undone like any other). `collection.rs` gains `Rules.details`
  (search, genre, decade, developer, publisher, players, rating, has, look) and the
  `include` value `none`, only the games added by hand. The commands are `browse`,
  `browse_query`, `browse_keys`, `browse_game`, `browse_edit`, `meta_edit` and
  `organise_rename_folders`; thumbnails are served at
  `library://~thumb/<128|256|512>/<path>`. The command line has `library [filters]
  [--facets]`, `games rename-folders [--dry-run]` and `game <id> --edit <field> <value>`
  / `--unmark <field>`.
- **The pages**: *Library* is in the menu after Home (`browse.js`); a game's page is
  `#/game/<system>/<DAT name>` (`gamepage.js`). The query is kept in the address
  (`#/library?genre=Action&sort=year`), a filter change being a new history entry and
  typing in the search replacing it. Previous and Next on a game's page replace the
  entry too, so Back goes to the list it came from.
- **Not as designed**:
  - Lists page by offset, not by key: each sort has a covering index (`year_sort`,
    `rating_sort`, `size_sort`, `date_sort`, with unknowns last) and a page fetches its
    ids first, which keeps a page at 120,000 under 15 ms, so keyset paging wasn't needed.
  - The filters' counts are added up in Rust over the filtered games, one pass for the
    filters not in use and one per filter in use (leaving it out), instead of a GROUP
    BY per filter, which took about a second at 200,000 games. Each filter sends its
    500 most-used values; its Find box searches those.
  - Year is by decade only, not opening to years.
  - Grouping by genre uses a game's first genre; games with no value for the grouping
    go under *Unknown*.
  - Thumbnails load with the browser's own lazy loading rather than an
    IntersectionObserver queue; the core makes at most four at once either way.
  - A game's page lists its files with their format and size but not the audit's word
    on each, and its DAT facts are the DAT, the name, the regions and the ROM count:
    languages, revision and clone-of aren't shown yet.
  - *Add to a collection…* with a new collection makes one with `include: none`, so it
    holds only the games chosen.
- **Timing** (the ignored test `timing_the_library_of_200k_games`, run in release on
  CI): a page in 7–15 ms at any depth and sort, the counts in about 190 ms, a search
  matching every game in about 230 ms (limits 100 ms and 300 ms).
- **Tests**: the core's (the list with 1G1R and refresh, edits kept over a scrape,
  search, filters and counts, a collection by details, a folder renamed to its new DAT
  name and undone, thumbnails made and pruned, the timing test); the page test opens
  the Library with thumbnails, filters by genre and goes Back, searches, picks a game
  and opens its page, edits the developer there, drops a file on the page to attach
  it, steps to the next game and back, and saves the filters as a collection, checked
  against `library --genre Action`.
- **To check with a real library** (Jerred): open the Library on a large scraped set
  and scroll the grid quickly; filter by genre and year; open a game, change a detail,
  scrape it again and see the change kept; import a newer DAT that renames games and
  run *Rename the folders…*.

### Phase 6b design (written 2026-10-17)

Jerred asked (2026-10-17) that each source's metadata be kept apart, that pictures and
video come in variants, that the user choose what is scraped, that the space it takes be
shown (no limit), that metadata be deleted for a system or a game, and that a system or a
game be scraped again. Phase 6b builds these before Phase 7. (An import of ES-DE's own
scrapes was offered and set aside by Jerred, 2026-10-17.)

**Each source's answer kept (D46)**

- A scrape keeps each source's answer in the game's folder, `sources/<source>.json`:
  its id, title, year and the details taken, and when. Only the details chosen in the
  Scrape dialog are kept. *Fill in* adds the fields a source's file lacks; *Replace*
  writes it again.
- `game.json`'s `details`, `title` and `year` are **made from those files**: for each
  field, the value of the game's own pick for it (`pinned`, set on its page), else the
  source chosen for that field in Settings › Sources (*Details from*), else the first
  source in the scrape's order that has it. A hand edit wins over all of them (D44).
- Changing *Details from* makes every game's details again from the files kept, without
  asking the sources.
- On a game's page each detail lists what the other sources said, with *Use this*.
- A folder scraped before this has no `sources/`: its details are split into source files
  by `scraped`, which already says where each came from, the first time it's touched.
- PC games keep their own `game.json` as Phase 4 made it.

**Pictures and video from each source (D47)**

- A kind of picture or video can come from each source that has one. A **variant** is
  one source's, and there is one per source (Jerred, 2026-10-17: a variant is a different
  source's of the same kind, never a second one from the same source).
- The **chosen** variant of a kind stays at `media/<kind>.<ext>`, where the grid, the game
  page, exports and frontends already look. The others are kept at
  `media/<kind>/<source>.<ext>`; `game.json` `chosen` names the chosen one's source.
- **Exports carry only the chosen one**, named as now (`cover.png`, the layout's names);
  the others never leave the library.
- The chosen one is the preferred source's for that kind (the Scrape dialog's *A picture
  from a source of its own*), else the first source in order that has one; each source
  picks its own by the game's region, then the region order, as now. On a game's page
  each kind shows its variants, and *Use this* swaps it in, kept over later scrapes.
- **What to scrape**: the Scrape dialog keeps its choice of details and kinds, and adds,
  for each kind, *from every source that has one* or the chosen one only. Every source
  is the default for pictures, the chosen one for video. There's no size limit.
- **Sizes**: Settings › Metadata shows what the library's metadata takes, for each system
  and each kind (details, each kind of picture, video, manuals, the user's documents).

**Deleting metadata, and scraping again (D48)**

- *Delete metadata…* on the Metadata page (a system) and on a game's page (a game): the
  details from sources, any of the kinds of picture and video, scraped manuals. It's an
  Organise change of kind `metadata`: the files are set aside, with a preview, journalled,
  and undone like any other; the details are made again after it and after its Undo.
  The user's documents and hand edits stay.
- *Scrape again…* (a system, or a game) is the Scrape dialog set to *Replace* and *Ask the
  sources again*, which skips their answers kept from the past week.

**Decisions proposed for Phase 6b** (defaults the build follows unless changed)

- **D46** Each source's answer is kept in the game's folder; the details are made from
  them by field (a game's pick, Settings › Sources, the scrape's order), hand edits first.
- **D47** Pictures and video are kept as one variant per source for each kind, the
  chosen one where it is now and the only one exported; the Scrape dialog chooses which
  kinds and whether every source's; no size limit, the sizes shown in Settings.
- **D48** Deleting metadata is an Organise change with Undo; scraping again replaces and
  asks the sources afresh.

### Phase 6b notes (built 2026-10-17)

- **Core**: `sources.rs` (D46–D48). `keep` writes a source's answer (only the fields
  chosen; *Replace* writes them again, *Fill in* adds what's missing); `make` builds
  `game.json`'s `details`, `title`, `year`, `ids` and `scraped` field by field from
  `pinned`, library.json `details_from` and the scrape's order, hand edits first, and
  marks the folder `by_source`; a folder from before is split by `scraped` first (what
  nothing attributes goes to the one source in `ids`, else to `earlier`, *An earlier
  scrape*). Pictures: `store`, `choose_in`/`choose` (`chosen`, `pinned_media`),
  `variants`. `delete_plan` is an Organise change of kind `metadata` whose `aside` steps
  have the root `dir:<_library/games>`, so they're set aside in
  `_library/games/.gamerepo-set-aside/<id>/`; `organise::run` and `undo` call `after`,
  which makes those games' details again. `scrape::apply` uses them; `Options` gains
  `variants` and `fresh` (`scrapers::FRESH` passes over the week's cache while a scrape
  runs). Add a game…'s Identify keeps its source's answer the same way. `meta::sync`
  skips dot-folders. Commands: `meta_pin`, `meta_choose`, `meta_delete`, `meta_sizes`,
  `meta_details_from`, `meta_set_details_from` (a job making every game's details
  again); `scrape_choices` lists what can be deleted.
- **The pages**: the Scrape dialog's *From every source that has one* and *Ask the
  sources again*; Scrape again… and Delete metadata… in the Metadata page's menu, a
  game's panel there and a game's page's menu; a game's page lists what the other
  sources said under each detail, with *Use this*, and each source's picture of the kind
  shown; Settings › Metadata has *Details from* and the sizes.
- **Not as designed**:
  - *Details from* is in Settings › Metadata, beside the sizes, rather than in
    Settings › Sources (which is about the sources' accounts and keys, on this
    computer, while *Details from* belongs to the library).
  - The Metadata page's *Clear what was scraped* became *Delete metadata…* with Undo;
    `meta_clear` and `game --clear` remain for the command line.
  - Taking the hand-edit mark off a detail brings the sources' value back at once,
    instead of waiting for the next scrape.
  - A picture's URL carries `?v=` (the chosen source on a game's page, the folder's
    stamp in the Library), which the servers leave out, so a picture changed under the
    same name isn't shown from the browser's cache.
- **Tests**: the core's (details by field from two sources, a pick, *Details from*,
  edits, fill and replace, none left; a folder from before split; one picture per
  source, a second from the same source replacing the first, chosen and swapped, the
  sizes, a system's details and boxes deleted and undone; the scrape test asks IGDB
  too, keeps its box beside ScreenScraper's, and scrapes a game again with a pick kept);
  the page test chooses another source's box and description on a game's page, opens
  Scrape again…, deletes the game's metadata and undoes it, and works out the sizes.
- **To check with a real library** (Jerred): scrape a system with two sources and
  *From every source* ticked; on a game's page choose another source's box and
  description, scrape it again and see both kept; export it and see only the chosen box;
  Delete metadata… for a system, look in Settings › Metadata, then Undo.

### UI pass notes (built 2026-10-17)

From the UI review (a Claude Doc, "Game Repo UI review"), which Jerred accepted as
proposed. One PR, in three steps:

- **Everywhere**: a plan has `title` (what it will do, for the preview) beside `label`
  (what it did, for History and the message); paths shown short with the whole path
  in a tooltip (`shortPath`/`baseName` in `library.js`, `organise::shown`/`tail`, and
  a preview's destination shown beside its source as a relative path); messages at the
  bottom right, hidden under dialogs, three lines at most; read-only libraries grey out
  the pages and buttons that would change them; Drafting Sheet headings in the heading
  face.
- **The pages used most**: Library (regions on tiles and lines, no System column when
  grouped by system, quieter covers); a game's page (details as text until pointed at,
  the main source named once); Settings' section index (`SectionIndex`, sticky, hidden
  under 1000px wide); the Scrape dialog's kinds as a table, the rest under *More
  choices*.
- **Tidying**: Home without the index card (now *What's in it* in Settings › The
  index); Metadata's panel with *Open its page*, *Scrape…* and a ⋯ menu; Collections'
  picker in the bar, the rarer rules under *More rules*, the exports under Properties;
  Identify's results first; Documents' reader at full height; BIOS systems by the app's
  names; Export layouts without the breadcrumb; About's build details folded; a dialog
  can have one button (`cancelLabel={null}`).
- **Left for later**: PC games on the shared game page (it means the game page reading
  `game.json` in `PC/<Title> (<Year>)/` and its Unpack/program parts; its own PR before
  Phase 7 or with it), Home's *Next* strip, the Theme control shown twice (menu and
  Settings), and the Library's Players filter as a list.

### Collections rework design (written 2026-10-18)

Jerred keeps subsets of his full sets as separate folders (a best-of, a handheld's
card, a friend's list) and wants them as collections instead: point at the folders,
capture the subset as a DAT, then review it and export part or all of it from the
full set, so only the full set needs keeping.

- **D49 (agreed 2026-10-18).** The Audit page's DATs are the complete lists (No-Intro,
  Redump, the full sets). A collection is always a subset of them, made one of three
  ways: **by rules** (as now), **from folders**, or **from a DAT**. A DAT read for a
  collection never becomes one of a system's audit DATs.
- **From folders.** *New collection › From folders…* takes one folder, a folder of
  folders, or several, from anywhere (they're not added as folders with games). Their
  files are read as a scan reads them (ZIP CRCs trusted as D16 says, 7z, RAR and disc
  images read in full) and matched by hash (SHA1, else CRC32 and size, with and without
  headers) against each system's audit DAT. The review lists, by system, the games
  matched (and whether the full set has them), and the files no audit DAT knows; the
  collection takes the matched games.
- **From a DAT.** *New collection › From a DAT…* reads a DAT file in place and matches
  its games' ROMs the same way, by hash, so a list made by another tool, with other
  names, still finds the games.
- **Kept as DATs.** A collection made from folders or a DAT is kept as DATs of its own,
  one per system, in `_library/collections/<id>/`, written with the full set's names
  and hashes (so RomVault, igir and clrmamepro can use them). Its rules point at them
  (`from_files`) with every game in the DAT, no 1G1R and nothing left out by flags, so
  it's worked out as any collection is and matched by name or hash, surviving renamed
  files and newer DATs. `made_from` remembers the folders or the DAT, for *Read them
  again…*, which replaces its DATs after the same review. Its rules can still be edited
  (say, 1G1R on top), and games added or left out by hand as before.
- **D50 (proposed, built).** **The Collections page**: the collections listed down the left
  (name, games, how it was made); the one chosen opens on its games, with a tab per
  system, its size against its limit in one line above, and tabs for *Rules* (or *Made
  from*, for a folder or DAT one) and *Exports*. Games and whole systems can be ticked:
  *Export these…* exports only those (`only` in the export, remembered so *Update*
  keeps to the same part), *Export…* the whole collection.
- **D51 (proposed; dropped 2026-10-18, Jerred: not needed, he deletes the old folders himself once the full set holds their games).** After a collection from folders is saved, *Set aside these
  folders…* offers to set the subset folders aside (D20's hidden folder on the same
  drive, a change with a preview and Undo), but only the files whose games the full set
  has: anything the full set lacks is kept where it is. Nothing is touched unless asked
  (D5).

**As built (2026-10-18).** D49 and D50 as written, with these choices:
- The page's tabs are *Games*, *Rules* (*Made from* with the rules under it, for a
  collection from folders or a DAT), *Size* (the properties and size limit, which needed a
  home of their own) and *Exports*. A ticked system is `<system>/*` in `only`; its games
  can't be unticked one by one while it is.
- A file whose ROM two games of the DAT share counts as the game it makes whole (a game
  and a set that also holds it: the game).
- Duplicating a collection from folders or a DAT copies its DATs, so each has its own.
- **D51 was dropped** (Jerred, 2026-10-18) and isn't built. The old folders can be
  deleted by hand once the collection is made (nothing in it depends on them).

- **D52 (asked by Jerred 2026-10-18, for a later phase).** A collection keeps a history:
  every game added or left out (by hand, by a rules change, or by *Read them again…*) is
  recorded with when and how, shown in a history view on the collection, and each step
  can be undone there. Built in Phase 8b as D67 ("Phase 8b notes").
- **D53 (agreed 2026-10-18).** *Bring these into the library*: in the review of a
  collection from folders, the games the full set doesn't have at all can be brought in:
  each one's files copied (hardlinked on the same drive) into the first folder with games
  for its system, named as the audit DAT names the game (an archive or image as the game,
  a loose file of a one-ROM game as its ROM; a multi-file game keeps its files' names
  for Organise to put right), byte-identical copies once, as a change of kind `bring` with
  the preview and Undo, scanned after it runs. The folders read are never changed (D5).
  Games the full set has in part aren't brought in (Organise or Add a game… does that).
  Built (v0.5.8); UI pass 3 moved it to the Import page (D71, D73), and since D77 each
  system's games go to that system's own folder ("Import by system").
- **D54 (agreed 2026-10-18).** A **Help** page in the menu: the words the app uses, each
  defined once (`TERMS` in `web/ui/help.js`), and what each page in the menu is for with
  its main actions (`PAGES`), with a search; the page test checks every page in the menu
  has a section. Pages use the words as Help defines them: a game's folder under
  `_library/games/` is *its library folder* (not to be confused with a PC game's folder),
  a system's audit DAT is its *full set*.

### PC game page design (written 2026-10-18)

Until now a PC game had a page of its own on the PC games page (its panel), with one
source's details and artwork kept in `PC/<Title> (<Year>)/game.json`, while every other
game's page kept each source's answer, a picture from each and the user's edits (D46–D48).
PC games get the same.

- **D55 (agreed 2026-10-17 by Jerred).** A PC game's page is the shared game page. What
  only a PC game has stays in `PC/<Title> (<Year>)/game.json` (D6): its id, source,
  version, ids, what's installed and its program. Its details, pictures and documents are
  kept as any game's, in `_library/games/pc/<id>/`:
  - `game.json`: the details made from the sources' answers, `edited`, `pinned`, `chosen`,
    `pinned_media`, `scraped` and `identified_by`;
  - `sources/<source>.json`: each source's answer, kept by Identify… and the import as a
    scrape keeps one (D46);
  - `media/<kind>.<ext>`: the chosen picture, with the other sources' at
    `media/<kind>/<source>.<ext>` (D47). PC games have banners, heroes, logos and icons as
    well as boxes;
  - `docs/`: documents attached to it.
- **Its title and year are its own.** They name its folder, so they aren't made from the
  sources. They're changed by hand (the folder is renamed with them), or by Identify… when
  a match is picked, or from a source's answer with *Use this*.
- **Its details** are made as a DAT game's are (D46). The order is the game's own pick
  (`pinned`), then the source it was last identified by, then the library's *Details from*
  and scrape order, then Steam's and GOG's. A hand edit wins over all of them.
- **The page** has everything a DAT game's page has: details with what the other sources
  said, the pictures from each source, edits, documents (attached or dropped on the page),
  Delete metadata… and Show its folder. *Identify…* takes the place of *Scrape…*, and a
  **PC game** section has what only a PC game has: the program and its arguments, Unpack
  (and removing what was unpacked), its folder and its files. *Add to Steam* stays on the
  PC games page: it writes all the PC games at once, not one game.
- **The PC games page** keeps its list. A game's panel there has its picture, title and
  facts, *Open its page*, *Identify…* and the same PC parts as the page.
- **Libraries from before** keep working. A PC game's details from before are read where
  they were, as the answer of the source that gave them (`identified_by`, else its one id's
  source, else "an earlier scrape"), until its metadata is first changed. They're then
  brought across: kept as that source's answer, its pictures marked as that source's,
  `_library/games/pc/<id>/game.json` written, and only then the details taken out of
  `PC/…/game.json`. Run again it finds nothing to do, and an interrupted run carries on
  from what was written. Nothing is lost.

- **D56 (requirement from Jerred, not scheduled).** Updates, DLC and patches for 3DS, Xbox
  and PS4 games, often in the same file format as the game itself, must be tied to the
  game they belong to. Not built. The DATs list them as separate games, so the audit
  already knows them by hash. What's missing is a "belongs to" link in the library: the
  update's or DLC's own entry pointing at its base game, kept beside the game's metadata
  (as a PC game's `patches/` already are, D6), so the game's page lists them, the Library
  shows the base game once, and exports and collections carry them with it. Scheduled in
  Phase 8 and built in Phase 8b as D66 ("Phase 8b notes").

**As built (2026-10-18).** D55 as written, with these choices:
- `pcmeta.rs` holds the layout; sources.rs, meta.rs, browse.rs and docs.rs treat a folder
  under `_library/games/pc/` as a PC game's. Delete metadata…, Undo, *Details from* and
  Settings › Metadata's sizes work on PC games as on any game.
- Bringing a game across is lazy, on its first change (an edit, *Use this*, a picture
  chosen, Identify…, Delete metadata…). Until then the Library, the page and the command
  line read the old place. Keys a game from before has that aren't details (`gog_slug`)
  stay in `PC/…/game.json`.
- An import plans its files and `PC/…/game.json` as before (a change with Undo). After it
  runs, each game's details are kept as the answer of the source that found it, and that
  source's artwork is fetched as its pictures, so Undo is unchanged.
- Identify… on a game already identified adds the new source's answer beside the others
  and makes its pictures the ones shown, unless the user picked another source's on the
  page. The game's `ids` in `PC/…/game.json` gain the new source's id, and the page shows
  them with the ids the answers have.
- The panel on the PC games page no longer edits the title or shows the description:
  those are on the page.

### Phase 7 design (written 2026-10-18; Jerred asked for it to be built and released for testing)

Arcade sets are kept the way MAME and FinalBurn Neo want them: a ZIP per machine named by
its short name (`sf2.zip`), clones leaning on their parents, BIOS sets (`neogeo.zip`) and
devices (`namco51.zip`) as ZIPs of their own, hard disks and laserdiscs as CHDs in a
folder named for the machine (`sfiii/sfiii.chd`), and sounds in `samples/<name>.zip`.
How a clone's ROMs are spread between its ZIP and its parent's is the *set type*.

- **D57 Two arcade systems.** `mame` (Arcade (MAME)) and `fbneo` (Arcade (FinalBurn
  Neo)), ES-DE's ids, of a new kind of system, *arcade* (Settings › Systems offers it for
  a system added by hand, such as Naomi or a MAME 2003-Plus set kept apart). A DAT whose
  name starts with "MAME" is for `mame`, one naming FinalBurn Neo or FBNeo is for
  `fbneo`. MAME's own `mame.exe -listxml` output, which has no header, is read as a DAT
  named "MAME" at its build's version; it's big (300 MB), so it's streamed.
- **D58 What an arcade DAT says is kept.** Besides each machine's ROMs: its BIOS set and
  parent (`romof`), samples (`sampleof`, `<sample>`), the devices it uses
  (`<device_ref>`), whether it's a BIOS set or a device, year and manufacturer; each ROM's
  `merge` (the parent's or BIOS's ROM it is); and its disks (`<disk name sha1>`), kept as
  files of the machine named `<disk>.chd`. A CHD's own SHA1 (in its header, as MAME's DATs
  give it) is read when it's scanned, and that's what a disk matches. A hard disk or
  laserdisc CHD isn't unpacked and hashed in full (it's only ever matched by that SHA1);
  CD and GD-ROM CHDs are read as before. BIOS sets and devices aren't games: they aren't
  counted with the system's games, listed in the Library or put in collections; the Audit
  page lists them on a tab of their own. Arcade games are titled by the DAT's description
  ("Street Fighter II: The World Warrior"), the short name staying the file's.
- **D59 Playable.** A machine is *had* when every ROM and disk it lists is somewhere in
  the folders with games, matched by hash wherever it is (so a merged, split or non-merged
  set audits the same). For arcade systems the audit adds **playable**: had, and so are its
  BIOS set, every device it uses that has ROMs, and (for a DAT that leaves a clone's
  parent's ROMs out, a split DAT) its parent. A game's line says what it's waiting for
  ("needs neogeo", "needs the disk sfiii"). Samples are listed when missing but don't stop
  a game being playable (MAME runs without its sounds).
- **D60 Set types.** Each arcade system has a set type, in Settings › Systems and the
  Organise dialog: **non-merged** (the default: every game's ZIP holds every ROM it needs
  apart from its BIOS's, so any ZIP can be copied alone), **split** (a clone's ZIP holds
  only the ROMs its parent doesn't) or **merged** (a parent's ZIP holds its clones' ROMs
  too; a clone ROM whose name the parent uses for other contents goes in as
  `<clone>/<rom>`, as clrmamepro does). BIOS sets and devices are always ZIPs of their own,
  and a disk always goes in the folder of the machine whose disk it is (a clone that uses
  its parent's disk finds it there). Organise builds ZIPs as the set type says, and a file
  in the wrong ZIP is *misnamed*, so Rename these… puts a set right after its type changes.
- **D61 Arcade exports are non-merged**, whatever the library's set type: each game is its
  own ZIP (what frontends and handhelds list), with its BIOS set's and devices' ZIPs and its
  disk folders beside it. BIOS sets and devices get no gamelist entry (ES-DE hides MAME's
  BIOS and device ZIPs by name). Samples aren't exported yet: their folder is the
  emulator's and isn't in the layouts.

Not in Phase 7: MAME's software lists, reading MAME's `-listxml` by running MAME (the file
is imported like any DAT), CHDs made or checked by chdman for arcade, catver/history files.

### Phase 7 notes (built 2026-10-18)

D57–D61 as written, with these choices:
- **Where it lives.** `arcade.rs`: `Machines` (a DAT's machines from the index), `origin`
  (the machine a shared ROM comes from: its `merge`, else the same name and contents in the
  set it leans on), `places` (where each ROM goes in a set type), `needs` (the BIOS sets,
  devices and, for a split DAT's clone, the parent a machine needs), `containers_for` (what
  an export or Organise of some games takes) and `needs` per DAT (playable, missing samples),
  kept with the summaries. The index's step "arcade sets" adds the columns and `dat_links`,
  `dat_places` (the set type's places, for the audit's *named*) and `files.chd_sha1`.
- **The audit.** `audit::GAMES` leaves BIOS sets and devices out (every page that lists
  games uses it); `audit::MACHINES` has them. An arcade DAT's *named* is
  `MATCHED_ARCADE`, against `dat_places`. A clone is taken as split-listed (needing its
  parent) when none of its ROMs comes from its parent.
- **Disks.** A scan reads each CHD's header once (`scan::chd_headers`; "" for one that
  can't be read); hard disk and laserdisc CHDs aren't unpacked. Disks match with method
  `chd`. The tracks of a CHD matched as a disk aren't *unknown*.
- **Organise.** For an arcade DAT, `organise::arcade_rows` turns the machines into the
  ZIPs the set type keeps (a member of a merged parent's ZIP that's a clone's is
  *optional*: the ZIP is complete without it), and `place_disks` puts each disk at
  `<machine>/<disk>.chd`. Machines are always named by their short names (no naming
  template, no folder per game). Set aside duplicates uses the same rows, so a ROM a
  non-merged clone shares with its parent is kept in both ZIPs. Convert doesn't apply.
- **Exports** pass `set_type: non-merged` to Organise with the collection's games, so the
  BIOS sets and devices they need are copied too and left out of the gamelist. muOS's
  layout lists `mame` and `fbneo` (catalogue "Arcade", unconfirmed); the others use the ids.
- **Starter DATs** skip the arcade systems (libretro's No-Intro and Redump copies have no
  arcade DATs). ScreenScraper's, IGDB's and TheGamesDB's arcade ids are set for scraping.
- **Not built:** samples aren't exported, merged sets' clones get no gamelist entry of their
  own (exports are non-merged, so it doesn't arise), and an arcade machine's CHD isn't
  checked with chdman.

### Phase 8 design (written 2026-10-18; Jerred agreed the scope)

Jerred's scope for Phase 8 (2026-10-18): the RetroArch, Pegasus, Playnite and LaunchBox
exports, the magazine collection (D31), updates, DLC and patches tied to their base game
(D56), a collection's history with Undo (D52), and the three items the UI pass left for
later. MobyGames is dropped. A UI review by Jerred and Claude follows Phase 8: Claude
writes its findings, Jerred adds his, and one UI pass is built from them.

It's built and released in three parts, each tested before the next: **8a** the exports
and the UI items, **8b** updates and DLC with the collection history, **8c** magazines.

**8a: more export targets**

Each is a built-in export layout (D36–D38), so it can be copied and changed like the
others; the layout format gains the kinds of list each one writes.

- **D62 RetroArch playlists.** Layout `retroarch`: each system's games in
  `{roms}/{folder}/`, a playlist per system in `{retroarch}/playlists/<playlist>.lpl`
  (RetroArch's JSON playlist), and pictures in
  `{retroarch}/thumbnails/<playlist>/Named_Boxarts|Named_Snaps|Named_Titles/<label>.png`.
  `<playlist>` is the No-Intro or Redump name of the system, the name RetroArch's own
  database and thumbnail server use ("Nintendo - Game Boy"), so its scanner, its
  achievements and its own thumbnail downloads agree. `<label>` is the game's title with
  `&*/:`<>?\|` written as `_`, the way RetroArch looks for it; pictures are written as PNG.
  Each entry's core is left to RetroArch (`DETECT`). The paths in a playlist are where the
  games will be when RetroArch runs: a layout place, *Where the games are on the device*,
  set for an SD card (`/storage/roms` and so on), else where they're written. Entries in a
  playlist that Game Repo didn't write are kept.
- **D63 Pegasus.** Layout `pegasus`: each system's games in `{roms}/{folder}/` with a
  `metadata.pegasus.txt` beside them: the collection (its name, short name and file
  extensions) and an entry per game (title, file, developer, publisher, genre, players,
  release, rating, description). Pictures go where Pegasus finds them by itself,
  `media/<file name without its extension>/boxFront.<ext>` (and `boxBack`, `screenshot`,
  `titlescreen`, `logo`, `marquee`, `background`, `video`). Entries in the file for games
  Game Repo didn't export are kept.
- **D64 LaunchBox.** Layout `launchbox`, written into LaunchBox's own folder: games in
  `Games/<platform>/`, each platform's `Data/Platforms/<platform>.xml` with a `<Game>` per
  game (title, its file as a path from LaunchBox's folder, details, its manual), the
  platform added to `Data/Platforms.xml` when it's new, and pictures in LaunchBox's names
  (`Images/<platform>/Box - Front/<title>-01.<ext>`, `Box - Back`, `Screenshot - Gameplay`,
  `Screenshot - Game Title`, `Clear Logo`, `Fanart - Background`, `Box - 3D`), videos in
  `Videos/<platform>/` and manuals in `Manuals/<platform>/`. `<platform>` is LaunchBox's
  name for the system ("Nintendo Game Boy"), listed in the layout's `systems`. As with
  Steam (D24), it's written only while LaunchBox and Big Box are closed, the XML files are
  backed up first, and a game already there (by its file) is updated, not added twice.
- **D65 Playnite** (asked of Jerred 2026-10-18). Playnite keeps its library in a database
  only Playnite writes, so no file Game Repo writes can add games to it with their details
  and pictures. The options are a folder laid out for Playnite's own *emulated games*
  scanner (Playnite then finds the games and fetches their details itself), a small
  Playnite add-on that reads a Game Repo export (a separate project, in C#), or leaving
  Playnite out. Proposed: the folder now (layout `playnite`, a folder per system named as
  Playnite's platforms are), the add-on later if wanted.
- **The UI items left from the UI pass.** Home gets a *Next* strip: the games that need a
  look, the systems not scraped yet, the BIOS files missing and the audits with misnamed
  files, each linking to its page, and nothing when there's nothing to do. The theme has
  one switch, in Settings › Appearance with the skin (the menu's theme button goes). The
  Library's Players filter becomes one drop-down.

**8b: updates and DLC, and a collection's history**

- **D66 Updates, DLC and patches** (D56, Jerred 2026-10-17). An *add-on* is a DAT game
  that's an update, DLC or patch: its DAT says so in its name (No-Intro's "(Updates and
  DLC)", or "Updates", "DLC", "Patches"), or its own name has an `(Update)`, `(vX.Y)` with
  update, `(DLC)` or `(Patch)` tag. Each add-on belongs to a base game: the game in the
  system's other DATs with the same title (the name without its tags) and region, then the
  same languages; one that matches none belongs to no game until it's linked by hand. Links
  made or broken by hand are kept in library.json `addons`. Add-ons are audited with their
  own DAT as now. They aren't games of their own anywhere else: the Library shows the base
  game once, with how many updates and DLC you have, and a filter for it; a game's page
  lists its add-ons with what you have, their versions, and *Link to another game…*; a
  collection takes its games' add-ons with them (a rule, *With their updates and DLC*, on
  by default); an export copies them beside their game (a layout's `addons` path, by
  default the games' own), without entries of their own in its list. A PC game's patches
  (`PC/<Title> (<Year>)/patches/`, D6) are shown under the same heading.
- **D67 A collection's history** (D52, Jerred 2026-10-18). Every change to what's in a
  collection is a step kept in `_library/collections/<id>.json` `history` (the newest
  500): when, how (by hand, a rules change, *Read them again…*, an undo), the games it
  added and left out, and, for a rules change, the rules before it; for *Read them
  again…*, the DATs before it are kept in `_library/collections/<id>/history/`. A
  **History** tab on the collection lists the steps, newest first, with what each did.
  *Undo* on a step puts it back: a step by hand puts back or leaves out the same games
  (any step can be undone, the newest first if they touch the same games), a rules change
  or *Read them again…* goes back to the rules or DATs before it, and only the newest of
  those can be undone. An undo is a step of its own, so it can be undone too.

**8c: magazines**

- **D68 Magazines** (D31, Jerred 2026-10-17). A **Magazines** page in the menu, kept like
  PC games: a folder per magazine, `Magazines/<Title>/`, with `magazine.json` (its
  publisher, the issues and each issue's number, date, file and cover) and its issues'
  files, PDF, CBZ or CBR, named `<Title> <number> (<YYYY-MM>).<ext>`.
  - **Import magazines…** reads a folder (or several), works out each file's magazine,
    number and date from its name ("Nintendo Power 012 (1990-05)", "EGM_045_Apr1993"),
    and shows them in a review list to put right, then copies them in (hardlinked on the
    same drive, D5), as an Organise change with Undo.
  - **Covers** are the first page: a CBZ's or CBR's first picture, or a PDF's first page
    when it's a scan (one picture to the page); otherwise none until a picture is dropped
    on the issue.
  - **Audited against a list**: a DAT whose games are issues (matched by hash, else by
    magazine and number), or a list of magazine, number and date as CSV, kept in
    `_library/dats/magazines/`; the page shows each magazine's issues you have and those
    missing, and the missing ones can be saved as a list.
  - **Read** in the document viewer: PDFs as now, CBZ and CBR a page at a time. Their text
    (PDFs that have it) is searched with the documents, and the Documents page can show
    only magazines.
  - **Exported** with the plain folder layout (a folder per magazine, its issues and
    covers), ticked as part of a collection's export.

Not in Phase 8: MobyGames (dropped by Jerred, 2026-10-18), DAT updates fetched by
themselves, and a Linux build (D3).

### Phase 8a notes (built 2026-10-18)

D62–D64 as written; D65 as Jerred chose it (2026-10-18, *Folder for its scanner*). The
choices made in the build:
- **The layout format** gains three kinds of list (`layout::GAMELISTS`: `es-xml`,
  `pegasus`, `retroarch`, `launchbox`), a place that's a path on the device
  (`"device": true`: not a folder here, nothing written under it, no *Choose…* in the
  Export dialog), and two tokens: `{playlist}` (the layout's name for a system when it
  gives one, else its No-Intro or Redump name) and `{label}` (the name the list gives the
  game, with the characters RetroArch or LaunchBox can't have in a picture's name as
  `_`). A picture's `tag` is its path from the games' folder for EmulationStation and
  Pegasus, from LaunchBox's folder (with `\`) for LaunchBox; a RetroArch layout has none.
- **Names.** The list names a game by its title or full name as the Export dialog's
  choice says; RetroArch starts with the full name, since libretro's thumbnails are named
  by it. The same name is the pictures' `{label}`, so the two always agree.
- **Merging.** Each writer keeps what isn't Game Repo's: RetroArch entries by path (a
  game's own entry keeps the core RetroArch learnt), Pegasus entries by `file:` (Game
  Repo's own written again; the file's collection header kept, or written when it's new),
  LaunchBox `<Game>`s by `ApplicationPath` (only the title, the details chosen and the
  tagged paths are set; a new one's `<ID>` is a GUID made from its platform and file, so
  it's the same each time). A list that changes is set aside first, so Undo puts it back.
- **LaunchBox** is refused while `LaunchBox.exe` or `BigBox.exe` runs (Windows'
  `tasklist`, as for Steam). Its platform names, Playnite's and the few RetroArch
  playlist names that differ from No-Intro's (in `retroarch.json`'s `systems`) follow
  their documentation as of October 2026 and are unconfirmed.
- **Home's Next strip** is `audit::home`'s `next`: misnamed and bad files per system, games
  needing a look (`meta_games.review`), systems you have games of with none scraped
  (arcade left out), and systems missing BIOS files (when a BIOS DAT is in). The theme
  button left the menu (Settings › Appearance has Theme beside Skin), and the Library's
  *at least* filters (Players, Rating) are one drop-down each.

### Phase 8b notes (built 2026-10-18)

D66 and D67 as written, with these choices made in the build:
- **Telling an add-on.** `addons.rs`: a DAT whose name has a group with "update", "DLC",
  "patch" or "add-on" in it holds add-ons; elsewhere a game is one by an `(Update)`,
  `(DLC)` or `(Patch)` tag. Its version is its `(vX.Y)` or `(Version X.Y)`. Its base game
  is in the system's audit DAT: the one with the same title and first group (No-Intro's
  region), else the only one with the same title. The DAT names' `(Digital)`, `(CDN)`,
  `(PSN)`, `(Content)`, `(Standard)`, `(Updates and DLC)`, `(Updates)`, `(DLC)` and
  `(Patches)` are suffixes, so those DATs find their system by themselves, and the audit
  DAT chosen by itself is never one of add-ons.
- **New systems,** audited only: Nintendo 3DS, Wii U and Switch, PlayStation 3, 4 and
  Vita, and Xbox 360 (`n3ds`, `wiiu`, `switch`, `ps3`, `ps4`, `psvita`, `xbox360`, as
  ES-DE names them), with their ScreenScraper, IGDB and TheGamesDB ids and LaunchBox and
  Playnite names (unconfirmed, as 8a's).
- **The Library** leaves an audit DAT's own add-ons out of its rows, and keeps on each
  base game how many add-ons you have (the index's `library.addons`, a migration);
  *Has › Updates and DLC* finds them. The stamp a system's rows are rebuilt by includes
  every current DAT of it and the hand links.
- **Links by hand** are library.json `addons: {system: {add-on: base game, or null for
  none}}`; *Undo the link* takes one out. The game page's *Updates and DLC* lists the
  add-ons with their kind, version and whether you have them, and those belonging to no
  game to link there; a PC game's patches and DLC (its `patches/` and `dlc/` files) are
  shown under the same heading.
- **Collections and exports.** `Rules.with_addons` (on by default, also for collections
  saved before) adds the add-ons you have (all or some of their files) to each system as
  `System.addons`; they count in its size and against its size limit. An export copies
  them from their own DAT into the layout's `games.addons` folder (a path ending in
  `/{file}`), by default the games' own, named as their DAT names them, with no entries in
  the list it writes. *Export these…* takes the add-ons of the games ticked.
- **History** (`history.rs`): a step is kept by every `collection_save` (by hand, or
  `rules` when the rules or what it's made from changed) and `collection_from` (`made`,
  or `read` for *Read them again…*). A change of rules or a reading again lists its first
  50 games each way (it's undone by what was before, not by its games); its `before` has
  the rules and what it was made from, and a reading again's DATs are copied to
  `_library/collections/<id>/history/<step>/` (they go with the step when it's one of the
  oldest past 500). Undoing it puts back only the rules (and DATs): games added or left
  out by hand since are steps of their own. Undoing a step by hand leaves out the games it
  added (off the added list, else on the left-out list) and puts back those it left out
  (off the left-out list, and added by hand only if the rules don't bring them in).
  Making a collection is a step that can't be undone.

### Phase 8c notes (built 2026-10-18)

D68 as written, with these choices made in the build:
- **Names.** `magazines.rs` reads a file's magazine, number and date from its name: a
  number (leading zeros dropped), then a date as `(YYYY-MM)`, `YYYY-MM` or a month and
  year (`Apr1993`). A name that's only a number or a date takes its folder's name as the
  magazine. An issue is named `<Title> <number to three places> (<YYYY-MM>).<ext>`; a file
  the library already has (by SHA1) is shown as *Have it* and left unticked.
- **Bringing in** is a plan of kind `magazines` (copy, or hardlink on the same drive),
  writing each magazine's `magazine.json` last, so Undo takes the files and the list
  back together. The issues are indexed as documents of the kind Magazine from their
  `magazine.json` (only the files it lists), so they're searched and filtered with the
  documents; their title and kind are changed on the Magazines page only.
- **Covers and pages.** A cover is a picture chosen for it (copied into the magazine's
  `covers/`), else a CBZ's or CBR's first picture in natural order, else a PDF's first
  page when that page is a single JPEG, else a plain cover drawn with its magazine's name,
  number and date; covers and comic pages are cached under the data
  folder's `thumbs/<library id>/` (never in the library) and served as `~cover/<path>`
  and `~page/<n>/<path>`. Dropping a picture on the page sets the focused issue's cover;
  dropping anything else imports it.
- **Lists** are kept in `_library/dats/magazines/`: a CSV of magazine, number, date (a
  header line is passed over), or a DAT whose games are issues, matched by SHA1, else by
  magazine and number. *Save as a list* writes the missing to
  `_library/reports/Magazines missing … .csv` in the same CSV shape.
- **Exports** carry them with a tick in *What it carries* (any layout): each magazine's
  issues and covers in `Magazines/<Title>/` in the export's folder.

### UI pass 2 notes (built 2026-10-18, D69)

Jerred's list after Phase 8, built as one PR before the joint UI review.

- **Ribbons, from Model Library's and SCAD Workshop's subcategory views** (`web/ui/panels.js`).
  `useSidePanel(spec)` puts a page's own list in a ribbon to the right of the menu
  (`SidePanel`, drawn by `sidebar.js` after the nav): a header with its name, count and
  actions, the rows (`a.panel-link` with a second line), an optional *All* entry above
  them; resizable from 180 to 420 px (`sidePanelWidth`), folded to a 34 px strip with its
  name written down it (`[`, `sidePanel`), folded by default at 1250 px or narrower. In a
  window under 900 px it isn't drawn: `DrawerRows` puts the rows under the page's link in
  the menu's drawer. Pages give their list an address: `#/<page>/<arg>` (`useRouteArg`,
  `argHash`), so Back returns to the one you were on. `Inspector` is the right-hand
  ribbon: a pane with tabs and a rail of tab names down the window's edge (`]` folds it;
  `inspector`, `inspectorTab`, `inspectorWidth` per page in `gr-ui`); under 900 px the
  pane covers the page when opened.
- **Collections:** the collections in the ribbon (`#/collections/<id>`, New collection… in
  its header and the ⋯ menu); the games drawn by the Library's own `Games` (grid, list,
  table; sorted by title, system, year or size) from a `browse_query` with `collection` and
  `all`, picked with the Library's `useSelection` (click, Ctrl, Shift, Ctrl+A) for
  *Export these…* and *Leave out* in the selection bar and the right-click menu. "Made
  from" is now *Source* (the tab and its section); *Export…* is only in the top bar; the
  system tabs became a drop-down; *Left out by hand* stays a list with Put back.
- **A game's page:** a *Media* tab in the `Inspector`: every kind of picture it has, each
  source's at 256 px, a click shows it larger at the top of the pane, *Use this*
  (`meta_choose`). The gallery on the page is unchanged.
- **Left-justified:** `.pages > *` keeps its max width without auto margins.
- **Audit:** the systems in the ribbon with *All systems* above them (`#/audit/all`): a
  table of every system's counts from `audit_overview` (`audit::overview`, each system's
  primary DAT's summary), each count a link to that system at that list. A system's games
  lists take a region (`audit_list`'s `region`, matched within `gs.regions`; the first
  page returns `regions` with their counts) and a sort (`name`, `region`, `year`), and a
  List or Table look (`gr-audit-look`); the platform drop-down is gone (the ribbon is the
  picker; Home's bars link to `#/audit/<system>`).
- **BIOS files:** every system the BIOS DATs list, those with games first (as before),
  with the search; the three-way picker is gone.
- **Magazines** moved their list into the ribbon too (`#/magazines/<title>`), for one way
  of doing it across the app.

**Claude's findings for the joint review** (not built; for Jerred to add to):

1. *Right-hand panels differ by page.* Library (`lib-panel`), Metadata, Documents, PC games
   and Export layouts each have a fixed panel on the right that doesn't fold or resize; the
   game page now has the shared `Inspector`. Moving them all onto it would give every page
   the same rail, `]` and widths.
2. *System pickers.* Metadata (`#meta-platform`) and Documents (`#docs-platform`) choose
   a system from a drop-down at the top; Audit and Collections now use the ribbon. Metadata
   in particular reads like Audit (a system's DAT games) and could share its ribbon.
3. *Library filters* (`lib-filters`) are a fixed column on the left of the page; they
   could be the Library's ribbon (folding with `[`), which would leave one left-hand
   pattern.
4. *Settings' section index* is its own column; it could be the ribbon as well.
5. *Two meanings of "Source".* Help's glossary uses *Source* for ScreenScraper, IGDB and
   the rest; Collections now uses it for what a collection was made from. Help explains
   both, but a reader may trip on it.
6. *The PC games page and the Library overlap:* PC games are in the Library with their own
   page already; the PC games page could become a filtered Library view with its
   Import/Unpack actions, leaving one list of games.
7. *Grid of tabs on a collection* (Games, Source, Size, Exported to, History) plus the
   In it / Left out tabs: two rows of tabs; Left out could be a filter of the games view.

### Scraping threads and the game picture (built 2026-10-18, D70)

Jerred asked during the joint review: his ScreenScraper account allows several threads, and
the game page's picture changed size with every picture picked from the strip under it.

- **ScreenScraper threads** (`scrapers.rs`, `scrape.rs`). Before a scrape that asks
  ScreenScraper, `ss_configure` reads the account's `ssuserInfos.php` (never from the
  cache): `maxthreads` (at most 16, fewer if Settings › Sources' *Threads at once* says
  so) and `maxrequestspermin`, which sets the gap between requests' starts (a tenth under
  the rate; else 1.2 s shared between the threads). `Slot` holds the count of requests in
  flight at the threads. The scrape asks that many games at once (scoped threads, each
  game's sources in their order), then keeps their answers one after another on the main
  thread, so progress, the review list and the index are written as before; a game's
  pictures are fetched that many at a time (`fetch_all`). 429s and "maximum threads"
  still back off. *Check* says how many threads the account allows.
- **The game's picture is one square box** (`.game-hero`): `aspect-ratio: 1` at the
  column's width (at most 520 px), the picture or video scaled inside it with
  `object-fit: contain`, so picking another doesn't move the page.

### UI pass 3 design (written 2026-10-18, D71–D76)

Jerred's review of v0.5.15 (2026-10-18), with his notes as examples for a review of every
page: the menu has overlapping pages whose purpose isn't clear; BIOS files, Metadata and
Documents could sit under Audit; it's unclear how games come into the library at all
(Collections can bring games in, the library itself can't); importing, organising,
auditing and collecting should each be clearly one thing. The Audit ribbon should put each
system's count beside its name; the Audit list view goes (the table says more in less
room); a game should open from the Audit. BIOS files says *Gather*, which should be
*Import*, and the wording across the app wants a review. Collections need groups: one
collection over several systems, each with groups of its own (translations, language
packs) kept apart. Later: OCR for magazines, and tagging an issue with the games it
covers.

**D71: five verbs, one place each.** Every action is one of these, and is reached from
the page of its verb (other pages link there, they don't repeat it):

| Verb | What it does | Where |
|---|---|---|
| **Import** | Brings files into the library: games for any system (PC games too), DATs, BIOS files, documents, magazines. | The new Import page (and drag and drop anywhere). |
| **Audit** | Checks what the library holds against the DATs: games, BIOS files, metadata and pictures, documents. Changes nothing. | Audit, with BIOS files, Metadata and Documents under it. |
| **Organise** | Changes files the library already holds: names, folders, formats, duplicates set aside. Always a preview, then Run, with Undo. | Started from Audit (a system) or the Library (picked games). |
| **Collect** | Picks games for an export. Never copies files into the library. | Collections. |
| **Export** | Writes a collection to a device, a frontend or a folder. | Collections (Export…) and Export layouts. |

So Collections' *Bring in the games the full set lacks* (D53) moves to Import (*Games
from a folder*, below), and Settings keeps only settings: *Folders with games* and *DAT
files* move to Import, and *History* becomes its own page.

**D72: the menu, nested.** Children are indented under their parent and always shown
(visual nesting, no expanding):

    Home
    Library
      PC games
      Magazines
    Import
    Audit
      BIOS files
      Metadata
      Documents
    Collections
    Export layouts
    History
    ─────
    Settings · Help · About

**D73: the Import page.** One card per kind of thing, each saying in a line where the
files end up, with its one button. A drop on any page opens Import with what was dropped
(as PC games' and Documents' drops do now).

- *Games already in a folder*: add the folder to *Folders with games*; its files stay
  where they are, are scanned and audited. (Today's Settings section, with its list.)
- *Games to copy into the library*: choose files or a folder; they're matched against the
  DATs and copied (hardlinked on the same drive) or moved into a folder with games, named
  as their DAT says; files no DAT knows can still be added to a system (today's *Add a
  game…* and D53's bring-in, as one dialog).
- *PC games*: installers, archives and game folders (today's PC games import).
- *DATs*: Import DATs…, Get starter DATs…, Make a DAT from a set…, with the list of DATs
  from Settings.
- *BIOS files*: Import BIOS files… (today's *Gather*) and Import a BIOS DAT….
- *Documents* and *Magazines*: their imports.
- *Recent imports*: the last few from History, each with Undo.

The Library page's empty state and its ⋯ menu get *Import…*; Home's *Import DATs…* and
*Add a folder…* open the Import page's cards.

**D74: Audit.** The Systems ribbon's rows are one line, the count right-aligned. The list
view goes: every tab is a table (Have, Partly there, Missing: name, region, year, flags,
ROMs; Named right, Misnamed, Bad dumps, Unknown, Duplicates: file, folder, its DAT game,
what it should be called). A row's double-click (or Enter) opens the game's page, a missing
game's too (its DAT entry, *not in the library*); *Convert…* moves from each row to the
right-click menu and the selection bar. The tabs are in two labelled groups, *Games* and
*Files*. BIOS files and Metadata use the same Systems ribbon (Metadata loses its system
drop-down).

**D75: collection groups.** A collection holds groups, each with a name and its own way of
choosing games (rules, a DAT, or folders, as a collection does now); one group can span
systems, and a system can have several groups (*SNES*, *SNES translations*, *SNES
language packs*). The page shows each group as a section of the games view, the ribbon
shows a collection's groups under it, and *Add a group…* is in the collection's menu. An
existing collection becomes one group, so nothing changes until a group is added. Where a
group's games go (Jerred, 2026-10-18): every export puts all of a system's games in its
system folder, and each group becomes a custom collection or playlist where the frontend has
them (ES-DE, Pegasus, RetroArch, LaunchBox, Playnite). An ES-DE export (the ES-DE layouts and
the devices that use ES-DE) asks which, at export: *collections only* (that default),
*subfolders* (the first group at the system's folder, each other group in a subfolder,
`roms/snes/Translations/`, which ES-DE shows as a folder) or *separate systems* (each group
its own system folder, `roms/snes-translations/`, set up in ES-DE as a system of its own).
Layouts get a `{group}` token for a layout of your own.

**D76: wording.** One word per idea across the app, from a review of every label: see "UI
pass 3 notes" for the table. *Import* for everything that brings files in (not *gather*,
*bring in*, *add*); *Systems* everywhere (Home says *Platforms*); jargon such as 1G1R and
fixdat gets a plain label with the term in its tooltip.

**Claude's findings from the review** (built in the same pass unless marked):

1. The game page shows its pictures twice (the strip under the picture and the Media
   ribbon): the ribbon starts folded.
2. The Library's right-hand panel only shows a hint until a game is picked: it starts
   folded and opens on a pick.
3. Metadata repeats the game page in a side panel: it becomes a table per system (game,
   details, pictures, documents, source) opening the game page.
4. Toasts with Undo stay long and cover the bottom right of the page (seen on most
   pages): shorter, and History holds the Undo after.
5. Dialogs explain at length (Organise, bring-in, PC import): one line, the rest behind
   *More about this*.
6. A collection has two rows of tabs and a long hint: *In it* / *Left out* becomes a
   filter of the games view, the hint a tooltip.
7. The Audit's DAT drop-down repeats the title's DAT name: it moves into the ⋯ menu when
   a system has one DAT.
8. BIOS files' count reads awkwardly ("0 of 1 systems you have games for have every BIOS
   file") and its search box touches the first card.
9. Export layouts says *built in* on every row: two headed lists, *Built in* and *Yours*.
10. Magazines edits each issue's date in a field under its cover: the date is text, edited
    from the issue's menu.
11. PC games overlaps the Library (UI pass 2 finding 6): it stays a page under Library for
    now, for its imports and Steam.

**Later (roadmap):** magazine OCR (text read from scanned issues, so they're searchable as
documents are) and tagging an issue with the games it covers, linked from each game's page.
The OCR reads every format an issue can be in: a PDF's pages, and the images in a CBZ or
CBR (Jerred, 2026-10-18). Videos too (Jerred, 2026-10-20): walkthroughs, reviews and
retrospectives as a section of their own like magazines, each linked to the games it covers.

### UI pass 3 notes (built 2026-10-18)

Built as designed above, with these differences:

- The menu, the Import page (`web/ui/importpage.js`) and the History page
  (`web/ui/history.js`) are as D72–D73 say. *Games to copy into the library* reads folders
  with `collection_read_folders` and copies with D53's `collection_bring_plan`; files no DAT
  knows can go on to *Add a game…*. Settings keeps the index, Scanning (ZIPs and the
  watcher), Systems, Naming, Preferred formats, Metadata, Sources and Tools.
- Finding 1: the Media ribbon starts folded; it still shows every picture by source.
- Finding 3 (Metadata) was built smaller: the systems moved into the ribbon (no drop-down);
  the game panel stays, since it's where a scrape's candidates are chosen.
- Finding 5 (shorter dialogs) is left for a later pass.
- Finding 10: an issue's date and a magazine's publisher are edit boxes (text until
  clicked), not a field under every cover.
- Wording (D76), the words that changed: *Gather* → *Import* (BIOS files); *Bring in* →
  *Import* (games); *Platform* → *System*; *fixdat* → *Save a list of what's missing*
  (fixdat in the tooltip); *1G1R* → *One per title*; *Put it back* → *Undo*; *Take out* →
  *Leave out*; *Reveal* → *Show in folder*; *Make a DAT from a set* → *Make a DAT from a
  folder*; *Rename to DAT names* → *Rename to the DAT's names*. Help's terms and pages
  are rewritten in the menu's order.

### Collection groups notes (built 2026-10-18, D75)

Built as D75 says, with these choices:

- **The data.** A collection keeps its own fields as its first group and gains `groups`
  (each `{ id, name, rules, added, removed, made_from }`) and `group_name` (the first
  group's name, when it isn't the collection's). An app from before reads a collection of
  groups as its first group; a collection from before is one group. Group names are unique
  within a collection; ids are made by `save`. `Rules.dats` names DATs a group takes its
  games from in place of each system's audit DAT (the Library gets rows for their games
  the audit DAT lacks by name). Groups are worked out in order and a game (by key) is in
  the first that picks it, or that left it out by hand, unless a later group has it added
  by hand. A group from folders or a DAT keeps its own DATs in
  `_library/collections/<id>/<group>/`.
- **Hand edits** go through `collection_hand` (`leave_out`, `put_back`, `add` with a
  `group`): left out goes on the list of the group that has the game, put back comes off
  every group's, and a game put back that no rule brings in is added by hand to its group.
  Each is a step of the history (D67), as is adding, changing or removing a group; Undo
  of a group's change keeps the hand edits made since.
- **Save as DATs** writes `<Collection> - <System>.dat` for the first group and
  `<Collection> - <Group> - <System>.dat` for each other.
- **Export.** Every export puts all of a system's games in its system's folder (the
  default, *Collections only*). Each group is an ES-DE custom collection
  (`custom-<Collection> - <Group>.cfg`, with ES-DE's `%ROMPATH%` when the export is to
  ES-DE's ROMs folder, else the games' folder), a Pegasus collection (merged with the
  same name across systems' files) or a RetroArch playlist (`<Collection> - <Group>.lpl`).
  LaunchBox and Playnite get no group lists yet. The ES-DE layouts (`esde`, `esde-card`,
  now version 2) also offer *Subfolders* (their games' and pictures' paths have
  `{group}`: nothing for the first group, the group's name for the others) and *Separate
  systems* (`groups.system`, `{folder}-{group}`: `roms/snes-translations/`, its gamelist
  and pictures beside, named "Super Nintendo - Translations"). For a separate system the
  export copies its system's `<system>` entry from ES-DE's `custom_systems/es_systems.xml`
  or the one ES-DE ships with into `custom_systems/es_systems.xml`, when the layout's new
  `es_de` says where ES-DE's settings are; when it can't, the preview's notes say what to
  set up. A layout's `placements` are what it can do; the Export dialog asks only when
  the collection has groups and the layout can do more than one, and the choice is kept
  in the export record, so Update places them the same way (`--groups` on the CLI's
  `export` and `export update`). Other built-in layouts are unchanged, so the device
  layouts offer collections only for now.
- **`{group}`** is a token of the system's (layouts.rs and the editor's token list): a
  token with an empty value is left out with its path part, so `{folder}/{group}/{file}`
  is `gb/Alpha.gb` for the first group.
- **The page.** Each group is a section of the games view (the Library's grouping, by
  `group: "collection"`), the ribbon lists the current collection's groups under it with
  their counts (`children` in `useSidePanel`; one jumps to its section), and the Rules tab
  has a section per group with Rename…, Remove… (removing the first makes the next the
  first), its source and its rules. *Add a group…* (the ⋯ menu and the Rules tab) uses the
  New collection dialog's three ways. *In it* / *Left out by hand* is a filter of the one
  games view (finding 6), with Put back in the selection bar, and the hint is a tooltip.
- **Wording** (collections only): *Add a folder…* → *Choose a folder…*; *Make it* → *Make
  the collection*; *Read* → *Read the DAT* or *Scan the folders*; the empty page's buttons
  say *New collection by rules…*, *from folders…*, *from a DAT…*; *your full sets* → *your
  audited games* or *the Audit page's DATs*; the export's *Run* → *Export*; *Rules on top*
  → *More rules*; *Forget* → *Forget…*. The tab stays *Source*.

### Import by system (built 2026-10-18, D77)

Jerred's findings on v0.5.16 (2026-10-18): Import put a whole read's games in the first
folder with games for every system (his Game Gear games went into a Game Boy Advance
collection's folder). He asked for an option to force a copy or a move, for each system's
games to go to its own folder, and for files no DAT knows to be asked about during the
import. He also asked for the system drop-down *One game…* has, with an *every system*
choice.

**D77: where an import's games go.** For each system, the best of `addgame::places`:
1. A folder with games for that system.
2. The folders its games are in already (from the index, the fullest first).
3. Its own folder inside a folder with games for every system. That folder must hold
   several systems' games, or none yet, or that system's games: a folder with games for
   every system that holds only another system's games is never offered.

   A folder with games for every system that is named for a system (`platforms::from_folder`,
   such as *SNES*) is that system's: only that system's games go in it.
4. When a system has none of these: a new folder named for the system (Jerred, v0.5.17:
   "the app should create a folder for each system based on the system name"). It goes
   beside the other systems' folders, in the folder most of them share (*Roms* for
   *Roms/GBA* and *Roms/GB/Champion Collection*), else in the library folder.

The review can always choose *Another folder…* instead. A folder outside
every folder with games becomes one for its system (`Plan::new_roots`), and Undo takes it
away again. The first step chooses *every system* or one system, and copy (hardlinked),
always copy, or move. Files no DAT knows are grouped by folder, each taken as the system
`platforms::guess` gives it, and they come in under their own names. *One game…* uses the
same places and gains *always copy*.

Jerred, later the same day: work that runs after Read or Preview must not be lost by
clicking away. The import's place is kept outside its window, so closing the window loses
nothing and *From a folder…* reopens it there. Checking the files is a job like reading
them. While either runs, the window shows its progress with *Stop* and *Run in the
background*. The status bar's entry for that job reopens the window, and a message with
*Show* says when the result is ready. The page behind the window doesn't close it
(`Dialog`'s `sticky`).

### Hardening after the v0.5.18 review (D78–D82)

Jerred, 2026-10-18: before any new features, make the last build air tight. The review of
v0.5.18 is in [review-2026-10-18.md](review-2026-10-18.md): how it was done, every finding
with its ID (C1–C5 Critical, H1–H24 High, M1–M47 Medium, then Low), where it is, how it
was checked and the fix. Work from that file; this section says what goes in which pull
request, in what order, and what has been done. Each pull request adds a test that
reproduces each finding it fixes (failing before the fix), a CHANGELOG line, and the
review file's ID in the commit body. Mark a batch done here, with its PR, when it merges.

Order (Jerred agreed the order, and asked for the docs batch to go with the first):

1. **Safe changes, Undo, and the docs** (C1–C4, H1, H2, H4, M1–M5, M7, the reserved names;
   the plan, CHANGELOG, About and Help text in "Docs (batch 1)"). Undo checks before it
   deletes and sets aside instead of removing; copy, link and extract refuse a target
   that appeared after the preview; a failed game keeps its archive; Undo never removes a
   folder with games or the folders above it, and re-indexes what it put back; an
   unreadable library.json or config.json is refused, never rewritten.
   **Status: done, merged with batch 2 (PR #32) and released in v0.5.19.** Fixed: C1–C4, H1, H2, H4, M1–M5,
   M7 and History's Undo label (from M43), and the "Docs (batch 1)" items. The Rust tests
   in `organise.rs`, `library.rs` and `addgame.rs` reproduce the findings and name them in
   a comment (M3's checks are in `names_are_safe_and_follow_the_template`); every finding
   has a test but M2 (an index error is hard to cause on purpose). As built:
   - Undo doesn't set a written file aside: it removes it only after checking every
     original it replaced can come back (C1), and only when its size and modified time
     are still what the journal recorded (`wrote`; a changed file is kept and reported
     with `kept`, C2). While a step can't be undone the change isn't logged as undone,
     so Undo can be tried again (`finished: false` in its answer).
   - The journal records each step's `wrote` stamp and the folders it `made`; Undo
     removes only those folders, never a folder with games or one above it (H1). Older
     journals keep the climb, with the same guard.
   - Undo stops before changing anything when a step's drive or folder with games isn't
     there, and removes a folder it added only when it's there and empty (M4). It scans
     the folders it touched when it's done (M7).
   - Each step is journalled before the index is updated; an index error becomes a
     warning (`warnings` in the run's answer) and those folders are scanned (M2). The
     steps of a failed game that are passed over are listed in `failed` with `skipped`.
   - library.json that can't be read opens the library read-only and `update_meta`
     refuses to write it; config.json that can't be read is kept as
     `config.unreadable.json` before a new one is written (H2,
     `config::try_read_json_object`).
   - Left for later batches as planned: C5 (batch 3), H3 (batch 6). M6, the space check
     counting hardlinks as free, was in no batch and goes in batch 2.
2. **CI permissions** (H24) on their own, then **scanning and audit** (H7–H11, M10–M14,
   the cue byte-order mark), and M6 (try one hardlink when planning).
   **Status: done, merged with batch 1 (PR #32) and released in v0.5.19.** The tests name
   the finding in a comment. As built:
   - H24: the workflow's token reads only (`permissions: contents: read`); checkouts keep
     no credentials; every action is pinned to a commit and every tool to a version
     (Tauri CLI, selenium, playwright, tauri-driver, msedgedriver-tool). The test jobs
     upload their reports as artifacts and a `reports` job (the only one that writes,
     with `release`) pushes the `desktop-ci-<os>` branches.
   - H7: a ZIP, 7z or RAR member that can have a copier header (`hash::may_have_header`)
     is read in full even in a quick scan, so its headerless hashes match. H8: a member
     that can't be read is passed over, not the whole archive; an archive that can't be
     opened for a reason other than its format (locked, unplugged) fails and is tried
     again on the next scan. The `zip` crate is built without AES or zstd but with
     deflate64, bzip2 and lzma. RAR scratch folders are one per call.
   - H9: hashing results are committed every 250 files, every second, and after half a
     second with none; an error recording one stops the readers and fails the scan.
   - H10: a CHD with a hunk size of 0 or over 64 MiB, and a CSO whose block index runs
     past the file, are refused; a GDI sector size of 0 counts as 2352. The cue byte-order
     mark is dropped when reading and rewriting a sheet.
   - H11: arcade duplicates are the files matched to one ROM more than once where
     neither is in its own place (`DUPLICATES_ARCADE`), so a non-merged set's clones
     aren't duplicates; the count and the list come from one query (`dm`).
   - M10: a folder's files are guessed again when its system hint or place changes, at
     once (`scan::reguess_root`, from `roots_update`) and at the next scan when
     library.json changed elsewhere. M11: `arcade::refresh_places` writes an arcade DAT's
     places when it has none or another set type's (`index_meta` `places:<dat id>`), and
     drops them from a DAT whose system isn't arcade any more; it runs at every scan and
     when a system is saved. M12: unmatched cue sheets beside newly hashed files are
     looked at again. M13: a scan that changed nothing keeps the audit's summaries and the
     collections' generation, and a watcher scan reads only the index rows under its
     places. M14: an undated DAT is older than any dated one. M6: planning tries one
     hardlink per drive; where it can't be made, links count as copies (`copied` in the
     plan's `space`) and the preview says so.
3. **Exports and collections** (C5, H12–H16, M17–M19, M21, M22, M24).
   **Status: done (PR #33).** As built:
   - C5: `export::plan` keeps the recorded files of a game still in the collection that
     the library can't place now (they're wanted again, carried ones too), and says so
     in `left`.
   - H12: `collection::Sources.names` holds (system, name); a source file's system comes
     from its header name, else from its ROMs' CRC and size in the index's DATs, else
     any system. H13: a game from a DAT of the system's own that `addons::kind_of` tags
     is not a game of the collection; an add-on DAT's are.
   - H14: a folder entry (`entry_dirs`) is started from the file it's named for inside
     it in RetroArch playlists, LaunchBox's ApplicationPath and Pegasus' `file:`; Pegasus'
     `extensions` on a disc system leave out bin, img, raw, wav, sub and ccd.
   - H15: `next_game` finds `<game …>` with attributes. H16: *Export these…* with every
     game picked and a search sends the search's games as `only`.
   - M17: Check groups a system's DAT ROMs by archive or not; an arcade ZIP is checked
     against the non-merged places in it (`arcade::places`), an arcade CHD by
     `image::chd_sha1`. M18: undoing a step that read DATs again restores them
     (`history::before` with "read"). M21: `merge_pegasus` keeps the user's block for an
     exported file and sets keys with `pegasus_set`.
   - M22: with short names, titles shared by two games of a system become their full
     names (LaunchBox and RetroArch name pictures by title). M24: `export::record`
     counts text ops as written, so carried text files are recorded and set aside.
   - M19: recorded files indexed by path and by game, carried files deduplicated with
     sets, folder entries from `entry_dirs`, playlists and LaunchBox lists merged by a
     path map. `timing_export_of_8k_games_with_pictures_and_its_update` (ignored, run
     in CI): 1.4 s to plan and 1.4 s for a no-op Update on Linux. Making the plan a job
     with Stop is left for batch 4's interface work if it's still wanted.
4. **Interface fixes** (H22, H23, M33, M34, M36–M39, M43, the Low wording and layout
   items), and video previews (Jerred, 2026-10-19): audio playing twice, as if a hidden
   copy autoplayed before Play was pressed (look for two `<video>` elements for one file,
   and add a page test that plays one); .mov and .m4v shown as broken pictures
   (`isVideo` in gamepage.js and metadata.js); .avi and .mkv may not play (`mime()` in
   main.rs has no mkv); the video thumbnail uses the picture icon.
   **Status: done (PR #34).** As built:
   - Video: `web/ui/video.js` has `isVideo` (mp4, m4v, mov, webm, mkv, avi) and `Video`,
     the one player used by the game page's hero, the Media ribbon's large view and the
     Metadata page's `Picture`. The cause of the double audio was a `<video>` in each
     Media ribbon thumbnail as well as the large view: thumbnails now show the video icon
     (`Icon.video`) and never a player, and a capturing `play` listener pauses every other
     playing video or audio. A video that fails shows *This video can't play in the app*
     with *Open it in its own player* (`openPath`). `mime()` in main.rs and the CLI's
     server send mkv as video/webm (WebView2 plays Matroska with VP8/VP9/AV1) and avi as
     video/x-msvideo (which falls to the message). The page test records a WebM in the
     page, plays both players and checks only one plays, then an AVI's message.
   - H22: the Audit bar's place shrinks and its count is cut with an ellipsis; the page
     test checks no sideways scroll at 1000 px. H23: `audit_summary` returns `platforms`
     with a null summary, and Metadata and Audit forget a remembered system that has no
     DAT now.
   - M33: `opened.key` is the game the list was opened at; Previous/Next show only on
     that game. M34: the game page's *Leave out* calls `collection_hand` with `leave_out`.
   - M36: the document dialog closes on Esc and when the page changes. M37: a layout's
     unsaved draft is kept per library while away from the page, the Library's scroll is
     kept per view and query, and Import resets when the library changes. M38: Enter on a
     Library tile or line opens it. M39: DAT imports end in one message (`failedLines`).
     M43: the filter panel's column is `minmax(0, 1fr)`.
   - Low items: the Library table's columns fit 1280 px (min-width 800), *Choose…* beside
     its box, `shortPath` for long folders, `ID_NAMES` for store ids, "system" for
     "platform", *Put back*, Close-only dialogs when there's nothing to do, BIOS left out
     of collection systems, the narrow breakpoint the same 900 px everywhere, the first
     start's command bar. Not done: making the export plan a job with Stop (batch 3's
     note); it plans 8,000 games in 1.4 s, so it waits until someone asks.
5. **Metadata, PC games and magazines** (H17–H21, M25–M32).
   **Status: done, with batch 6 (PR #35).** Jerred asked for batches 5 and 6 to go
   together. The tests name the finding in a comment. As built:
   - H17: a scrape, *Making details again* and Identify take the change's place with
     `begin_meta` (its name starts `meta:`, so a scan may run beside it but no change,
     other scrape or hand edit may); every hand edit asks `editable()` first.
   - H18: Identify writes `identified_by` into game.json and `sources::make_fields` puts
     that source first in the order, under a pinned field or a field's own source.
     M27: Identify sets only `identified_by` and the ids, and `sources::make` builds the
     rest, so hand edits stay.
   - H19: `scrapers::searches_system` says whether a source's name search is limited to
     the system; IGDB and TheGamesDB without the system's id give candidates only. The
     ids were filled in for 12 systems and 6 systems added (ColecoVision, Intellivision,
     Vectrex, Pokémon Mini, PC-FX, CD-i).
   - H20: a magazine's import finds the folder with its manifest by `organise::key` when
     the title isn't found. H21: dates and names are cut by characters. M32: a cover or
     issue file outside its magazine's folder (`magazines::inside`) isn't served or
     exported.
   - M25: `meta::sync` builds the PC games' title map once. M26: LaunchBox's search
     orders exact, then prefix matches, then length, before its 500-row limit. M28:
     Identify and Delete metadata's planning open their own index connection. M29: a
     source failing three games in a row is switched off for the run (`FAILS`), and
     ScreenScraper's account is read on a thread while Stop is polled. M30: Stop is
     heard between inbox items. M31: `pcgames::read_manifest` reads leniently.
6. **One Import page** (D78–D80, which take in H5, H6, M8, M35, M40–M42 and H3).
   **Status: done, with batch 5 (PR #35).** As built:
   - D78, M41: `importFrom(card, run)` (importpage.js) opens `#/import/<section>` and
     starts the import there; Home, Audit, BIOS files, PC games, Documents, Magazines and
     Metadata call it. `listenForDrops` (documents.js, started by `mountShell`) sends a
     drop to the shown page's `useDroppedFiles` handler (a game's page, the Metadata
     panel's game, a magazine's cover), which returns true when it took it; otherwise
     `dropToImport` opens the Import page and asks what the files are (`import-drop`,
     guessed from the extensions; a page can return a guess, as Magazines does). Metadata's
     and Collections' first screens link to Import › DAT files.
   - Recent imports, History and a collection's history: `DayGroups` (layout.js) groups a
     history by day, the newest open; `ChangeHistory` (settings.js) is History's list and,
     with `IMPORT_KINDS`, Recent imports'. *Steps* opens `ChangeSteps` (organise.js), a
     page at a time from `change_items`. A collection's step names up to five games, and
     more behind a `<details>`; `history::SHOWN` is 1000.
   - D79: `HowControl` and `howArgs` (organise.js) in every import: games, One game…, PC
     games, documents, magazines and BIOS files (`bios::gather_plan` and
     `magazines::plan` take the mode; BIOS plans are kind `bios`). Every last button
     says *Import*.
   - M40: plans' `title` is present tense ("Import 2 PC games"), `label` past tense for
     History; the preview counts the plan's own kind (`COUNTS`). One game… asks for the
     file first. M42: the import review lists the games before where they go. D80: the
     Scrape window shows one line of what's fetched and *Change what's fetched…*.
   - M35: a `sticky` dialog ignores clicks behind it and Esc unless `onDismiss` puts it
     away with nothing lost; the document, magazine, PC game and collection-from-folders
     windows are sticky once they've read something.
   - H3: a ZIP already named as its game, with the file inside it misnamed, is zipped
     again in place (`organise::rezips`), the old archive set aside first. H5: a sheet the DAT doesn't know whose
     tracks are a matched game's comes in with the game. M8: a game of several files comes
     in whole, in `<place>/<game>/`, or not at all; an unknown sheet is rewritten with the
     new names. H6: a bad copy where a game goes is set aside and replaced; a good one is
     left (`subset::holds`).
7. **The rest of CI and tests** (M44–M46): chdman fetched, a dolphin-tool stand-in on
   Windows, the page test split, page tests for D77's move and new-folder paths and the
   four frontend exports, and why Windows' first scan is 25 times slower than Linux's.
   **Status: done (PR #36).** As built:
   - M45: the scan's summary says where its time went (`took`: listing, comparing,
     hashing, and the readers' opening and reading against the one writer's recording).
     On Linux the first scan of the 100,000-file timing set was 18 s: 8.5 s comparing,
     each new file's system guessed by squashing every system's names
     (`platforms::from_folder` now keeps a map, made again by `configure`), and 8.8 s
     recording, a commit (and a WAL checkpoint) every 250 files. `scan::BATCH` is 5,000,
     still at most a second apart, and the insert is a cached statement: 5 s. Windows was
     then 30.7 s, 25.5 s of it recording: each SQLite read and write costs far more there
     (under strace on Linux, recording took 49 s). `Index::open` sets `cache_size` to
     64 MiB (filled only as used) and `wal_autocheckpoint` to 10,000 pages: 7 times fewer
     reads and a third of the writes, recording 15 s under strace and 3.5 s for the whole
     scan on Linux. The target: a first scan of 100,000 files under 30 s on CI's runner
     (the timing test).
   - M44: `desktop_page.py`'s parts are `Section`s: a timeout or error is a FAIL with its
     line and `failed-<part>.png`, the page goes back to Home and the next part runs.
     Phase 7's arcade set, the magazines and a new D77 part (games of two systems moved
     in, one to a new folder named for its system, which becomes a folder with games, and
     Undo) run in homes of their own (`OWN_HOMES`). The four frontends are exported and
     read back where each looks; the Players filter is used, not only looked for.
   - M46: CI fetches chdman (MAME 0.289's Windows build, its SHA-256 checked, cached;
     Ubuntu's `mame-tools` on Linux) and sets `GAMEREPO_TEST_CHDMAN`, so its test fails
     rather than passing unrun; `tests/fixtures/fake_dolphin_tool.cmd` runs the RVZ tests
     on Windows; the timing step counts its tests; the bundles steps fail on a missing
     bundle; a pull request's reports go to `desktop-ci-<os>-pr`; only a push to `main`
     publishes; and the release job gives the published Unreleased section its version's
     heading on `main`.
8. **Groups on devices** (D81). **Status: done (PR #38).** As built, after checking each
   firmware's documentation (2026-10-19):
   - Knulli: custom collections are Batocera's (knulli.org/configure/collections,
     wiki.batocera.org/game_collection_settings): `custom-<name>.cfg` in
     `/userdata/system/configs/emulationstation/collections/`, a game a line by its full
     path (`/userdata/roms/nes/Game.zip`). The SHARE partition is `/userdata`, so the
     layout's new `collection: "es-cfg"` writes one for each group under
     `{card}/system/configs/emulationstation/collections`, naming the games from
     `collections.device` (`/userdata`). Its games' path has `{group}`, so Subfolders is
     offered too; the pictures (written into the gamelist) get `{group}` as well, nothing
     for a first group. Separate systems isn't: Batocera's systems are defined in its
     read-only system image, so there's nothing to copy one from.
   - ROCKNIX: its EmulationStation has custom collections (rocknix.org/configure/collections),
     but keeps them in `~/.config/emulationstation` on its ext4 storage partition, which
     Windows can't write (rocknix.org/faqs), and the layout writes the games card. So it
     gets Subfolders only; "Collections only" is *Together* in the Export dialog for a
     layout with no collections, and the preview says so when the groups aren't kept apart.
   - muOS: it has collections (muos.dev/tour/modules/muxcollect, `MUOS/info/collection/`),
     but their `.cfg` format isn't documented, the 2508 Goose release changed it and broke
     older files, and its developers don't plan PC tools for it. Nothing is written for
     them; the preview says the groups are with the rest.
   - LaunchBox and Playnite (no group lists) get the same note. The layout editor's
     collection inspector chooses none, ES-DE's or the device's, and *Add to it* adds one.

**D78 One Import page** (Jerred, 2026-10-18). Every import goes through the Import page:
the buttons on Home, Audit, BIOS files, PC games, Documents and Magazines open its
matching section, files dropped anywhere go there, and empty pages point to it (finishes
D71 and D73). The Import page gains *Recent imports*. In Recent imports, History and a
collection's history, actions are grouped and expandable: "if I imported 5 games today
and 500 yesterday, those should by default be grouped and I can expand them to view all
changes in a group."

**D79 One copy or move control** (Jerred). Every import uses the Import page's three
choices (copy, hardlinked on the same drive; always copy; move) and one button word.
D78 resolves it.

**D80 A shorter Scrape window** (Jerred). The details and pictures to fetch go behind
*Change what's fetched…*; the window shows the sources and the systems or games.

**D81 Groups on devices** (Jerred). Collection groups go to the device layouts whose
firmware is confirmed to support custom collections, with the same choices ES-DE has.
muOS's collections are to be checked against its documentation first ("if muOS can show
custom collections, that's a good addition"); Knulli and ROCKNIX follow Batocera's.

**D82 Later** (Jerred). A lock so two computers can't run a change on one library at once
(M9) and streaming DAT import (M15) go in a later phase. Re-applying a new picture size to
pictures already exported (M20) is device-specific and goes in whichever phase suits.
*Built later: the lock as D148 and the streamed DAT import as D149 (2026-10-22, v0.5.45);
M20 is still to do.*

**D83 A release from the tested build** (Jerred, 2026-10-19, after batch 7). A pull
request's run builds and tests the Windows app as if merged, and the push to `main` did
it all again (about 20 minutes) before publishing. Now a push whose git tree and version
a run of this repository's own already passed publishes that run's installer, so what
ships is the build that passed; anything else, such as another merge in between, builds
and tests as before (CHANGELOG.md, "For agents").

### Device client requirements (D84–D88)

Jerred asked (2026-10-19) for a download client for space-constrained devices: browse a
library far larger than the device holds, pick a few games, put them where the frontend
finds them, and take them off again. Full requirements, with numbered items C1–C23 and
S1–S7, are in the Claude Doc "Game Repo device client: requirements"
(https://claude.ai/code/artifact/884dfbd9-515b-49d1-9918-41cac8f888ba).

**Targets**: Windows PC or handheld and Android (ES-DE) first; the Steam Deck (ES-DE as
EmuDeck installs it) and Linux PCs next; muOS, Knulli, ROCKNIX later.

**Game Repo Server (S1–S7)**
- A small app built from the same core, reading the library folder Game Repo made, with
  its own index (built from the folder the first time, as on a new computer, D15, and
  kept up to date as Game Repo changes the library). It never writes to the library.
- Game Repo starts and stops it from Settings › *Serve to devices*; it also runs alone
  with a tray icon; `gamerepo-cli serve-devices` is the same server with no window.
- Announces itself on the home network; pairs a device with a six-digit code; a
  *Devices* list shows each paired device, when it was last seen and what it holds.
- JSON API: systems, collections, games with details and picture links, searchable and
  paged, with a change marker.
- A **plan** per set of games on a device: every file to write (games, discs, arcade
  dependencies, the chosen media kinds, pictures at the device's size), with place, path,
  size and hash, from the same layout engine as exports (D36, D38). The client never
  works out paths itself.
- Resumable downloads (HTTP ranges), several at once; pictures resized and cached.
- Later (9d) the same server as a NAS container, beside the library.

**The client (C1–C23)**
- Pages: Library, Queue, On this device, Settings. Finds the server on the home network
  or by address; pairs once; finds ES-DE's ES-DE folder and ROMs folder
  (`ES-DE/settings/es_settings.xml`); one library and one device.
- Browse by system and collection with box front, title, year, size; search; only
  systems ES-DE has a folder for; the last catalogue is kept for browsing away from home.
- A selection shows its total size against free space. Before downloading the user picks
  which media kinds come with the games, each with its size; remembered per device.
- Downloads run in the background, resume, pause and cancel; each file is written under
  a temporary name, checked against the library's hash, then renamed into place.
- A game brings what it needs: all discs and its `.m3u`, an arcade game's BIOS, device
  and parent sets. Formats are the library's own (D12); pictures sized for the screen.
- Placed by the built-in ES-DE layout: `<ROMs>/<system>/`, `ES-DE/downloaded_media/`,
  `ES-DE/gamelists/`; gamelists merged, keeping ES-DE's own entries (D35); optional ES-DE
  custom collection (D75, D81); says when ES-DE needs restarting.
- *On this device* lists every game ES-DE has there, with size, last played and whether
  it came from the library (by hash). Removing a game removes its files, media and
  gamelist entry after a confirmation; shared BIOS/parent sets stay while needed; saves
  never touched. Media can be removed or added on their own. *Make room* offers the
  least recently played games. A record of what it added: `ES-DE/gamerepo/device.json`.
- Rust + Tauri 2 + Preact (D1), one codebase for Windows and Android; released by CI on
  the same GitHub release as the desktop app (an `.apk` and the client's and server's
  Windows installers).

**Not in the first version**: frontends other than ES-DE; the Linux build; PC games (they
come in 9c, below); BIOS outside the ROMs folder; converting to formats the library
doesn't keep; save files; changing the library from the client; more than one library per
client; access from outside the home network.

**PC games on devices (D105; Jerred, 2026-10-20: "When PC games are installed, zips will
need to be extracted to a folder that makes sense for the platform. This will likely be
different for windows and linux"; the folders and the timing are Claude's proposal, which
Jerred agreed the same day: "you've nailed it").**
- A PC game kept as an archive (zip or 7z, D12) goes onto the device unpacked, in a
  folder of its own, `<Title> (<Year>)/`, inside a *PC games folder* that suits the
  device. It is never put there as the archive.
- Windows: the PC games folder is chosen in Game Repo Go's Settings, `C:\Games\` by
  default (Program Files would need administrator rights for every install).
- Linux and the Steam Deck: `~/Games/` by default (where Heroic and Lutris put games too),
  or a folder on the SD card. A Windows game there runs through Proton, so it is also
  added to Steam as a non-Steam game with Proton chosen, as Game Repo's Steam export
  does (D7).
- Android: not planned (Windows games there need tools such as Winlator).
- The server's plan lists the unpacked files, read from the archive, each with its path,
  size and hash. The device fetches them one by one with resume and checks, as it does
  every other game's files, so it needs no room for the archive as well and never works
  out paths itself. A game whose library folder already has an `extracted/` copy (D6) is
  sent from that.
- The game's program (its `game.json`, D6) gives it a Start menu shortcut on Windows and
  its Steam shortcut on Linux. Removing the game takes its folder and shortcuts, after
  the usual confirmation.
- Installers (GOG's `setup_*.exe` and the like) come after archives: GOG's can be
  unpacked with `innoextract` (D14), others have to run on the device.
- When: 9c, with the Linux build. The Windows side comes with it, since both use the same
  plan; Game Repo Go for Windows (9b) lists no PC games until then.

**Parked: reaching the library away from home.** Options besides a VPN such as
Tailscale: download before leaving (C8 already keeps the catalogue); the NAS's own
reverse proxy (likeliest once the server is on a NAS); a tunnel the user runs
(Cloudflare Tunnel, ngrok); port forwarding with HTTPS; a relay run for Game Repo (not
suited to private use). All but the first need HTTPS only, per-device tokens that
expire and can be revoked, and a limit on failed pairing attempts. Jerred has since chosen Tailscale, with
the Unraid server as the way in; Game Repo Go sets it up on the Deck (D179, "Setting up
Tailscale on the Steam Deck", built 2026-10-25).

**D84 Device client** (Jerred, 2026-10-19). A small client app for Windows and Android
browses the library and adds and removes games, with the media chosen, for ES-DE.
Replaces D18's "no client app" for those; the Steam Deck is next; muOS, Knulli and
ROCKNIX come later with a design of their own.

**D85 Game Repo Server** (Jerred, 2026-10-19, on Claude's recommendation). A separate
small app reads the library folder and serves it read-only; Game Repo starts and stops
it; Windows first, a NAS container (Unraid, Synology) later.

**D86 Home network only** (Jerred, 2026-10-19). Paired devices on the home network;
access from outside is parked ("Device client requirements").

**D87 Android install** (Jerred, 2026-10-19). An APK on the GitHub release, with *All
files access*; the app is for private use.

**D88 What a client installs and removes** (Jerred, 2026-10-19). Scraped media is chosen
per kind when installing and removed with the game (or on its own); the client may
remove any game ES-DE lists on the device, with its media and gamelist entry, and
nothing outside ES-DE's folders.

### Phase 9a design: Game Repo Server (written 2026-10-19; Jerred agreed it the same day)

Jerred asked (2026-10-19) for the server and client milestone to start with Game Repo
Server (D85). 9a builds requirements S1–S6 on Windows and tests them with a stand-in
client, as the sources were tested with stand-ins; 9b builds the client's screens on the
stand-in's code. D89–D95 were proposed here and Jerred agreed them (2026-10-19).

**What's built**

- `desktop/wire` (`gamerepo-wire`): what the server and a client say to each other: the
  API's types, a plan, the device's record (`device.json`), and the gamelist and
  custom-collection merges, moved out of `export.rs`, which keeps using them. It's small
  and has no archive or disc code, so the Android client can link it without the core.
- `desktop/serve` (`gamerepo-serve`): the server as a library on the core: HTTPS,
  discovery, pairing, the API, plans and downloads.
- `desktop/server` (`gamerepo-server`, Tauri 2): Game Repo Server itself, a tray icon and
  a small window opened from it.
- `gamerepo-cli serve-devices` (the same server without a window) and `gamerepo-cli
  device …` (the stand-in client). The CLI moves to a crate of its own (`desktop/cli`,
  same binary name and place in `target/`) so it can use the server's crate; CI builds it
  with `-p gamerepo-cli`.
- Settings › *Serve to devices* in Game Repo, and the server's installer on the release.

**D89 One server program, started by Game Repo**

- `gamerepo-server.exe` is installed with Game Repo (a Tauri sidecar, beside the app) and
  is also on the release as an installer of its own, for a PC without Game Repo. One copy
  runs per computer: it writes `server.json` in its data folder (its process, ports, and a
  secret for the control channel below) and a second start finds the first.
- Game Repo starts it as a separate process with the open library (`--library <folder>`)
  and talks to it on a **control channel**: plain HTTP on `127.0.0.1` only, a port of its
  own, every request carrying the secret from `server.json`. Through it Game Repo shows
  whether it's running and where, the pairing code, the Devices list, and *Stop*; it also
  tells the server when it changed the library (D90).
- Settings › *Serve to devices*: a switch (start, stop), the address devices see, *Pair a
  device*, the Devices list, the port, and two choices that default to off: *Keep serving
  when Game Repo is closed* (the server stays with its tray icon) and *Start with Windows*.
  When Game Repo is closed and the server isn't kept, it stops with Game Repo.
- Alone, the tray icon's menu has *Pair a device…*, *Devices…*, *Open the library…*
  (another library folder) and *Stop*. Its window is the same Preact component as Game
  Repo's Settings panel, talking to the same control channel.
- The installers add a Windows Firewall rule for the server on **private** networks only
  (inbound TCP on its port, UDP 5353 for discovery). Windows often puts a new home Wi-Fi
  network down as public, which the rule then keeps out, so Settings says when the
  network is public (`Get-NetConnectionProfile`) and how to make it private.

**D90 Its own index, never writing to the library** (S2)

- The server opens the library read-only: a new `Library::open_read_only` creates nothing
  (no `_library/`, no README, no `library.json`), and the library's writes go through
  `Library::writable()` (72 places today), which then refuses; the build checks that none
  goes round it, and a test proves the folder unchanged (below). A library from a newer
  Game Repo is refused with "update the server". Its index, thumbnails, made files (D93)
  and devices are in its own data folder (`%LOCALAPPDATA%\io.github.drflgd.gamerepo.server\`, part 3), as a
  second computer's would be.
- **The first index** is a copy of Game Repo's when it's on the same computer and the same
  version (SQLite's online backup, safe while Game Repo writes), then checked by a quick
  scan (size and modified time, as now). Otherwise it's built from the library like a new
  computer's (D15): its folders with games, DATs and `game.json` files, then a scan.
- **Kept up to date**: Game Repo tells it over the control channel which folders and
  systems a finished job changed, and it scans those again by size and time; alone, it
  watches the folders with games and `_library/` with `watch.rs`, and folders on network
  drives (which don't report changes) get a quick scan at start and every 30 minutes. Each
  scan ends by rebuilding the changed systems' Library rows (`browse::refresh`), so the
  catalogue is the Library page's own `library` table.

**D91 Found on the home network, paired with a code** (S3)

- **Discovery**: DNS-SD over multicast DNS, service `_gamerepo._tcp`, with the library's
  name, the server's id, its version and the API version in the TXT record (the
  `mdns-sd` crate). A device can also be given an
  address (`192.168.1.20`, or with `:port`).
- **HTTPS with a pinned certificate**: the server makes itself a certificate the first
  time (ECDSA P-256, `rcgen`), served with `rustls`. A client accepts it at pairing and
  from then on talks only to a server with that certificate, so the token never crosses
  the network in the clear and later connections can't be listened to or answered by
  another machine. The gap left: someone actively intercepting on the home network at
  the moment of pairing. That's closed later, when outside access is designed, by
  pairing with a password-authenticated exchange (SPAKE2, as Android's wireless
  debugging pairs with its six-digit code). The alternative is plain HTTP with a token,
  as media servers often do at home: simpler, but anyone on the network could read the
  token and the library.
- **Pairing**: *Pair a device* shows a six-digit code for 10 minutes. The device sends
  the code with its name and kind (`POST /v1/pair`); the server answers with a token (32
  random bytes) and keeps only its SHA-256. Five wrong codes end the pairing; it's
  started again from Settings. Every other request carries `Authorization: Bearer
  <token>`; a removed device gets 401 and the client says it must pair again. The token
  is kept in the device's secure storage (Windows Credential Manager, Android Keystore).
- **Home network only** (D86): the server answers only addresses on the local network
  (private IPv4 ranges, link-local, IPv6 unique-local and link-local), whatever the
  firewall says, and never sets up port forwarding.
- **Devices** (S3): each paired device with its name, kind, when it was paired and last
  seen, its address, and what it holds (the client reports its record's games, their
  size and the free space when it connects, `PUT /v1/device`), with *Remove*. A device
  can unpair itself too (`DELETE /v1/device`, C2).

**D92 The API: a catalogue a client can keep** (S4)

JSON over HTTPS, versioned by path (`/v1/`); `GET /v1/info` (the one request without a
token) gives the server's id, the library's name, the version and the API version, and a
client refuses a newer API than it knows with "update the client".

| Request | What it gives |
|---|---|
| `GET /v1/systems` | each system with games: id, name, ES-DE folder, game count and size |
| `GET /v1/collections` | each collection with its groups, game count and size |
| `GET /v1/games?system=&collection=&group=&q=&sort=&offset=&limit=` | a page of games (at most 500): key, system, title, year, size, the media kinds it has, its picture's link; `total` and the catalogue's `rev` |
| `GET /v1/games/<key>` | one game's details (description, developer, publisher, genres, players, rating, regions, its files, discs and add-ons, each media kind with its size) |
| `GET /v1/changes?since=<rev>&offset=` | the games changed since `rev` (as the list gives them) and the keys gone, a page at a time, with the current `rev`; `410` when `rev` is too old, so the client fetches the whole list again |
| `GET /v1/pictures/<key>/<kind>?size=128\|256\|512` | a game's picture as a thumbnail (D43's, cached on the server), with an ETag |
| `POST /v1/identify` | for files on a device (name, size, and CRC32s: a ZIP's members' from its directory, or a CHD's SHA-1 from its header), the library's game for each (C18) |
| `POST /v1/plans` | a plan (D93) |
| `GET /v1/files/…` | a file of a plan (D95) |

- Paging, sorting and search are `browse::query`'s, in SQL with FTS5 (already timed at
  120,000 games); a game's key is the Library's (`<system>/<DAT name>`,
  `<system>/~<folder>`, `pc/<id>`).
- **The change marker**: the server keeps a hash of each game's list fields and a
  counter, `rev`. When a refresh changes a game's row, or adds or removes one, the counter
  goes up and the game is marked with it, so `changes?since=` is one indexed query. A
  client that keeps the catalogue (C8) fetches it once and then only what changed, and
  browses and searches its own copy, which makes scrolling instant away from home too;
  the server's paging and search are there for the first minutes and for small clients.

**D93 The plan: the export's layout engine with the device's places** (S5)

A client asks for a plan for some games (`POST /v1/plans` with their keys, the media
kinds wanted, whether manuals come, the device's longest screen side, and the layout,
the built-in `esde` for now). The server answers with every file to write:

- each with its **place** (`roms`, `esde` or `media`, the ES-DE layout's own places, which
  the client finds on the device from `es_settings.xml`, C3), its **path** in that place,
  its size, its SHA-1, its game, its role (game, disc, playlist, BIOS, parent set, device
  set, a media kind, manual) and, for a BIOS, parent or device set, every game in the plan
  that needs it (C12, C20);
- the **gamelist entries** for each system's `gamelists/<folder>/gamelist.xml`, as data
  (the entry's path and fields), which the client merges into the device's gamelist with
  the export's own merge (D35, now in `gamerepo-wire`), keeping ES-DE's entries;
- the lines for an ES-DE **custom collection** when one is asked for (C16, D75), in
  ES-DE's `%ROMPATH%` form, merged the same way;
- each **media kind's size** for the games, the kinds not asked for too, so the client can
  show them before the user picks (C13, D88), pictures as they'll be at the device's
  size;
- the **record** to add to `ES-DE/gamerepo/device.json` once it's all written (each game's
  key, title, system, files with their roles and hashes); the format is `gamerepo-wire`'s.

How it's worked out:

- `export::plan` is split in two. The first half, new as `export::lay_out`, takes the
  games, the layout and the carry choices and gives the files with their places, paths
  and sources, and the list entries; it reads nothing at the destination. The second
  half (what's there already, merging lists with what's on disk, the journal) stays the
  export's. Exports keep their tests and give the same plans; a test checks that a
  device plan's paths are those an ES-DE export of the same games writes, with its places
  as folders.
- The library's files go as they are (its formats, D12). Files that have to be made are
  made in the server's data folder when the plan is asked for and kept there by hash
  (the newest 20 GB, set in Settings): an arcade set rebuilt for the set type an export
  uses (D61, with TorrentZip, so the same set gives the same file), a ROM taken out of a
  larger archive, a picture shrunk to the device's size (`export::shrink`, as JPEG or PNG
  as it was). A plan with files to make answers at once with `ready: false` and the
  files as they're made; most plans are ready straight away.
- A file's SHA-1 comes from the index when it has the whole file's (loose ROMs). Archives,
  CHD, RVZ and CSO files are hashed by the server in the plan's order, alongside the
  downloads (the disk is quicker than the network), and remembered by path, size and
  modified time; the client checks the hash once its file is complete
  (`GET /v1/files/…/sha1`, which waits until it's known) (C11).
- A plan is only advice: it holds no lock and the server keeps nothing for it but its
  made files, so a client can ask again at any time, and a game in the library that
  changed since gives a new plan whose files no longer match.

**D94 A game on several discs is one game on the device** (C12)

The Library lists each disc of a Redump set as a game. On a device, discs of one game
(names the same once `(Disc N)` is taken out, same system and DAT) are one game in the
catalogue, with the discs' total size; a plan writes them into a folder
`<name>.m3u/` in the system's folder, with `<name>.m3u` inside listing the discs, which
ES-DE shows as one game (its *directories interpreted as files*), and one gamelist entry
and one set of media for it. Only for systems whose ES-DE extensions include `.m3u`
(`platforms.rs`); others keep a game per disc. The ES-DE export writes discs the same
way, in 9a, as the same code (Jerred, 2026-10-19).

**D95 Downloads that resume, several at once** (S6)

- `GET /v1/files/library/<path>` for a file in the library, `GET /v1/files/made/<sha1>`
  for a made one. Only files in the folders with games and the games' media and
  documents can be fetched (never `_library/`'s settings, journal or DATs, never outside
  the library). A link stays good while the file is unchanged: its ETag is its size and
  modified time, so a resume of a file that changed (`If-Range`) starts again.
- Single byte ranges (`Range: bytes=n-`), so a download picks up where it stopped (C10).
  Files are streamed from disk in 1 MiB pieces, never read into memory (the page test's
  `library_range` reads a range whole and stays as it is).
- Up to four downloads at once per device (the client runs three by default), any number
  of devices. The client writes each under a temporary name, checks its SHA-1 and renames
  it into place (C11).
- Thumbnails and pictures carry `Cache-Control` with their ETag, so a client asks again
  only when one changed.

**The stand-in client and the tests**

- `gamerepo-cli device find | pair <address> <code> | systems | games [--system …] [--q …]
  | add <keys…> --to <folder> [--media cover,manual] [--size 640] | remove <keys…> --to
  <folder> | holdings --to <folder>`, where `<folder>` stands for a device: a folder with
  `ES-DE/settings/es_settings.xml` and `ROMs/`. Its downloading, checking, gamelist
  merging, record keeping and removing (shared sets kept while needed, saves left alone,
  nothing outside ES-DE's folders) are a crate, `desktop/device`, that 9b's client is
  built on.
- Rust tests: pairing (wrong codes, the limit, a removed device's 401, a pinned
  certificate that changed); the library folder unchanged, byte for byte and time for
  time, after a server has indexed it, served it and made files; plans against the ES-DE
  export's paths; a multi-disc game's folder and `.m3u`; an arcade game's sets, with a
  set shared by two games kept until both are removed; a download cut at 40% and resumed;
  four at once; a file changed under a resume; `changes?since=` after a library change;
  the discovery record built and read back (multicast itself isn't on every test
  machine, so it's tried end to end on Windows CI).
- Timings (`--ignored timing`, as now): with 100,000 games, a system's first page under
  200 ms at the server (leaving the network the rest of the second), `changes?since=`
  under 100 ms, one download over loopback HTTPS at least 250 MB/s (twice gigabit).
- Page test: Settings › *Serve to devices* starts the server, shows a code, the stand-in
  pairs with it, the device shows in the list, *Remove* takes it off and the stand-in
  is refused.
- CI: Windows builds the server, its installer and the stand-in, and runs the stand-in
  against the server; the release adds `Game Repo Server_<version>_x64-setup.exe` to the
  same GitHub release (with D83's reuse of a tested pull request's files).

**Not in 9a**: the client's screens and the Android build (9b); the Linux build and the
Steam Deck (9c); the NAS container, outside access, pairing by SPAKE2, other frontends,
the read-only WebDAV view and handhelds (9d). 3.10's web page for any browser is left out
too: the client covers it.

**Notes for 9b, found in this design**: pictures reach the client's page through its own
protocol (as Game Repo's `library://`), since a web view won't trust the server's own
certificate; Android needs a multicast lock while it looks for the server.

**Order of the build**, each a pull request tested before the next: (1) the groundwork in
the core: `open_read_only`, `export::lay_out`, the discs rule and `gamerepo-wire`, with
exports unchanged; (2) the server crate and the stand-in, from the CLI; (3) Game Repo
Server's tray app, Settings › *Serve to devices*, the installers and the firewall rule.

### Phase 9a notes, part 1: the groundwork (built 2026-10-19)

The first of 9a's three pull requests: the core's side of the server, with exports giving
the same plans as before except for games on several discs (D94).

- **`desktop/wire` (`gamerepo-wire`)**: a crate of its own in the workspace, with only
  `serde` and `serde_json`. It holds the plan (`Plan`, `File`, `List`, `Entry`, `Lines`,
  `Left`), the gamelist merge moved out of `export.rs` (`gamelist::merge`, the old
  `merge_gamelist`, with `next_game`, `set_tag`, `set_tag_in` and the escapes, plus
  `merge_entries` for a plan's entries) and `merge_lines` for custom collections. The
  export uses it, so an export and a device merge a gamelist the same way. The API's
  types and the device's record (`device.json`) join it in part 2, with the server.
- **`Library::open_read_only`** (D90): refuses a folder without `_library/library.json`
  (and creates nothing in it, not even the README `open` writes) and a library from a newer
  Game Repo ("update the server"); every write goes through `writable()`, which refuses.
  The design's build check that no write goes round `writable()` is a test instead:
  `a_server_reading_the_library_leaves_it_as_it_was` takes the library folder and the
  folder with games byte for byte and time for time, runs what the server will (rebuilding
  an index of its own with `dat::sync_library`, `scan::scan`, `meta::sync` and
  `browse::refresh`, then a device plan with media, details and a manual) and finds both
  unchanged.
- **`export::lay_out`** (D93): the design split `export::plan` in two. Built instead with
  less risk to exports: `lay_out` runs the export's own plan (`plan_with`) for the asked
  games, as a collection made on the spot (`include: none` with the games added by hand),
  with the layout's places in a scratch folder that doesn't exist, so nothing at a
  destination is read and every file is a step. Each step then becomes a plan file: its
  place (the longest place folder it's under) and path, size, role (the media kind the
  export carried, playlist, manual, BIOS set or device from the DAT, else game),
  `needed_by` for a BIOS set or device (`arcade::containers_for`), `made` for anything but
  a plain copy, and a SHA-1 only for a loose file the index has whole. The gamelists and
  custom collection lines come back as data (`Lists`) rather than as text steps.
  `DeviceAsk` and `Laid` (the plan with each file's step, which part 2 runs to make a
  file). Media sizes for the kinds not asked for, the device's record and made files in
  the server's folder come with the server in part 2. A test checks the device plan's
  files, by place, against the tree an ES-DE export of the same games writes, its
  gamelist merge against the export's gamelist, and its custom collection lines.
- **Discs** (D94): `platforms::disc_of` reads Redump's `(Disc 1)`, `(Disc 2 of 3)` and
  `(Disc A)`; `platforms::m3u_folders` is the nine systems whose ES-DE entry takes `.m3u`
  (psx, ps2, saturn, segacd, dreamcast, pcenginecd, pcfx, gc, wii). For the ES-DE layout
  (not a `naming` style), `disc_sets` groups a system's discs of one game (two or more,
  in disc order), organise's `Options.disc_dirs` puts them in `<name>.m3u/`, `disc_start`
  picks each disc's file for the playlist (its cue, gdi, cdi, ccd or mds, else its only
  file), and the playlist `<name>.m3u` is written as a text step recorded as
  `carried: playlist`. The game is listed once, by the first disc's game with the name
  without the disc, with one set of media. A game with one disc of a set keeps its own
  file. Updating an export from before sets the loose discs aside, as for any file it no
  longer wants; their old gamelist entries stay, and ES-DE doesn't show entries whose
  file is gone.
- **CI**: the core tests run with `-p gamerepo-core -p gamerepo-wire`; `vendor.yml`
  copies `desktop/wire` into the vendoring workspace and runs when its `Cargo.toml`
  changes.

### Phase 9a notes, part 2: the server and the stand-in device (built 2026-10-19)

The second of 9a's three pull requests: Game Repo Server as a crate, run from the CLI, and
a stand-in device client, tested end to end. No window, tray icon or installer yet (part 3).

- **Crates**: `desktop/serve` (`gamerepo-serve`), `desktop/device` (`gamerepo-device`) and
  `desktop/cli` (`gamerepo-cli`, the binary moved out of the core, same name and place in
  `target/`). The server is plain threads, one per connection (at most 64), with HTTP/1.1
  written by hand over rustls (ring) rather than a web framework, so ranges, streaming in
  1 MiB pieces and the slots per device are in plain view; the client the same. New
  crates: rustls, ring, rcgen (the certificate) and mdns-sd (DNS-SD), all at least two
  weeks old; mdns-sd is pinned (`=0.21.4`).
- **D89**: `server.json` in the data folder (`%LOCALAPPDATA%\Game Repo Server\`, or
  `--data`) holds the process, the HTTPS port, the control port and secret, the library
  and the version; a second start is refused while the first answers. The control channel
  (`GET /status`, `POST`/`DELETE /pair`, `GET /devices`, `DELETE /devices/<id>`,
  `POST /changed`, `POST /stop`) is built now, so the CLI's `serve-devices status|pair|…`
  use it as Game Repo will.
- **D90**: the first index is a copy of Game Repo's (`VACUUM INTO`, only when its schema is
  this build's), else made from scratch; the server keeps it up to date itself (DATs,
  scan, metadata, the Library rows, then the catalogue) when told over the control
  channel, when a watched local folder changes, or every 30 minutes. Until the first pass
  is done the catalogue answers 503 ("still reading the library"). The library is opened
  with `open_read_only`; the tests take the library and the folders with games byte for
  byte and time for time.
- **D91**: the certificate is ECDSA P-256 for the name `gamerepo-server`; a device pins its
  SHA-256 at pairing and refuses any other ("pair it again"). Pairing codes are six
  digits, ten minutes, five wrong ones end the pairing; `devices.json` keeps each token's
  SHA-256 only. Connections from outside the home network's addresses (private,
  link-local, loopback, IPv6 unique-local) are closed unanswered. The TXT record carries
  `id`, `library`, `version` and `api`.
- **D92**: the catalogue is `serve_games` in the server's index, made from the Library's
  `library` rows of the DAT games had **whole**: a game had in part is left out, as an
  export leaves it out. For that the core's `library` table gained a `partial` column (a
  new index step, which makes every system's rows again once). PC games and files no DAT
  knows aren't in it yet. Each row has a hash; a refresh gives the rows that changed (and
  those gone, kept as `gone`) the next marker. The first marker is the time, so a
  catalogue made again never follows a marker from before (410). Pages sort by title,
  year or size, each with an index of its own (a deep page by size was 330 ms with
  100,000 games before them, 25 ms after). `GET /v1/games/<key>` gives the game's details
  and files as Game Repo's game page has them.
- **D93**: a plan is `export::lay_out` in a scratch folder under the data folder, as part 1
  built it. Each file gets the catalogue key of its game (`key`; empty for a set or BIOS
  file, whose `needed_by` lists the catalogue keys that need it) and a URL. The kinds'
  sizes come from a second `lay_out` with every media kind and manuals; pictures not
  asked for are estimated from their size and the device's screen (`estimated`). Made
  files are kept by **recipe** (a hash of the step, its sources' paths, sizes and times),
  not by their SHA-1, since a plan names them before they're made; a made file's URL is
  `/v1/files/made/<recipe>` and answers 202 until it's ready. The SHA-1 of any file is
  `GET <its URL>?sha1`, which waits up to 20 s, then 202. `PlanAsk` has `bios` too. The
  device builds its record from the plan (the server sends no separate record).
- **D95**: a file in a folder with games is `/v1/files/roots/<root id>/<path>` and one in
  the library folder `/v1/files/library/<path>` (only `_library/games/**/media|docs/**`,
  `_library/docs/**` and files outside `_library`), rather than one `library/<path>`, as
  the folders with games needn't be in the library. ETag `"<size>-<mtime ms>"`,
  `If-Range`, single ranges, 429 with `Retry-After: 1` past four downloads per device.
- **The device** (`gamerepo-device`): ES-DE's folders from `es_settings.xml`
  (`ROMDirectory`, `MediaDirectory`, `~` the device's home), files fetched three at a time
  to `<name>.gamerepo-part` with the ETag beside it, checked by SHA-1 and renamed into
  place; entries and collection lines merged with `gamerepo-wire`; the record
  `ES-DE/gamerepo/device.json` lists each game's files and its entries (collection lines
  as `line:…`), so `remove` deletes only what it added and keeps a file another held game
  lists. The stand-in keeps its pairing in `ES-DE/gamerepo/server.json`; 9b's client keeps
  the token in the system's secure storage.
- **Tests**: `serve/tests/devices.rs` (pairing, wrong codes and the limit, a removed
  device, a changed certificate; a game on two discs as one game and its `.m3u` folder;
  pictures made smaller; a shared BIOS set kept until both arcade games are gone; resume
  at 40%; a file changed under a resume; four at once and a fifth refused; `changes` after
  a game is added and one goes; identify; the library unchanged). Timings: a page of a
  100,000-game catalogue in every order under 200 ms (25–30 ms here), `changes` under
  100 ms (1 ms), a 512 MiB download sent at least 250 MB/s (870 MB/s here). The same
  download written to disk and synced is only reported, as that's the disk's speed more
  than the server's (320 MB/s here, 84 MB/s on Windows CI). `tests/serve_devices.py` runs the two programs on Windows CI: found by
  DNS-SD (it worked in the cloud session too), paired by a code from the control channel,
  games added and removed, a removed device refused, the library unchanged.
- **CI**: builds with `-p gamerepo-cli`, tests `-p gamerepo-core -p gamerepo-wire
  -p gamerepo-serve -p gamerepo-device`, timings with `-p gamerepo-core -p gamerepo-serve`;
  `vendor.yml` vendors the new crates too.

### Phase 9a notes, part 3: the tray app, Settings and the installers (built 2026-10-19)

The last of 9a's three pull requests: Game Repo starting and stopping the server, Settings ›
*Serve to devices*, Game Repo Server's own program with its tray icon and window, and the
installers.

- **Game Repo's side** (`core/src/serving.rs`, the `serve_*` commands in `api.rs`): the
  server is started as its own process with `--library`, `--data`, `--port`, `--parent`,
  Game Repo's index as `--index-from`, and `--keep` when ticked; its output goes to
  `server.log` in the server's data folder, whose last lines are the message when it
  doesn't start. Game Repo keeps the child's input open: with `--parent` the server reads
  it until it closes (Game Repo ended, however it ended) and then stops unless it's kept,
  so a crashed Game Repo doesn't leave a server behind it. *Keep serving* is told to a
  running server (`POST /keep`) as well as kept in Game Repo's settings (`serve`: `on`,
  `port`, `keep`). `on` brings the server back when Game Repo opens (`serve_resume`; why it
  didn't start shows in Settings). After a job or a command that changes the library
  (`TELLS_SERVER`), Game Repo tells a server serving that library (`POST /changed`).
- **Start with Windows** is HKCU's Run value "Game Repo Server" (the name Tauri's
  uninstaller already removes for the server's own install), pointing at the program;
  started with no library, the server serves the library and port it served last
  (`settings.json`). It's offered only where the program is installed (not for
  `gamerepo-cli serve-devices`).
- **The data folder** moved to `%LOCALAPPDATA%\io.github.drflgd.gamerepo.server\` (the
  server app's identifier, as Tauri names its folders): the server's own installer puts
  the program in `%LOCALAPPDATA%\Game Repo Server\`, which was to be the data folder, and
  its uninstaller's "delete the app's data" now removes the server's data.
- **Settings › Serve to devices** (`web/ui/serve.js`): the switch, the address, *Pair a
  device* with the code counting down (it goes when a device pairs, and "Paired with …"
  says which), the devices with what each holds and when it was seen, *Remove…* asked
  in the row, "serving another library" with *Serve this one instead*, the public-network
  note (`Get-NetConnectionProfile`) and, folded, the port, *Keep serving* and *Start with
  Windows*. It polls `serve_status` every 2 s (every second while a code shows).
- **Game Repo Server's program** (`desktop/server`, `gamerepo-server`): Tauri 2 with
  `tray-icon`; the same options as Game Repo gives `serve-devices`. The tray menu has *Pair
  a device…* (makes a code and opens the window), *Devices…*, *Open the library…* (serves
  another, on the same port), *Start with Windows* (a tick) and *Stop*; a click opens the
  window. The window is `server.html`, the same panel with *Open another library…* and
  *Stop serving* in place of the switch; closing it hides it. One per computer: a second
  start asks the first to show its window (`POST /show`) and ends. It ends when its
  server is asked to stop (Game Repo's *Stop*, or Game Repo ending when it isn't kept).
- **Installers** (`desktop/installer/hooks.nsh`, in both): the firewall rules are
  "Game Repo Server" for its own install and "Game Repo Server (with Game Repo)" for the
  copy beside the app, each for that program on private networks only: TCP (the port can
  change) and UDP 5353. Adding a rule needs an administrator, so it's asked for once
  (when the rule isn't there); if that's declined, Windows asks itself when the server
  first listens. Installing or removing stops that copy of the server first; removing
  (not updating) takes its rules away, and Start with Windows when it pointed there.
- **Tests and CI**: the page test's part "serve" (a home of its own) starts the server
  from Settings on a free port, pairs `gamerepo-cli device` with the code shown, sees it
  in the list, removes it and sees it refused, stops and starts it, and checks it stops
  when the backend that started it ends. `serve_devices.py --server` runs the stand-in
  against Game Repo Server's own program. Windows CI builds the server with its
  installer, runs the stand-in against it, copies it beside Game Repo and builds Game
  Repo's installer (checked to carry it), and the release adds
  `Game Repo Server_<version>_x64-setup.exe`.

### Phase 9b design: the device client for Windows and Android (written 2026-10-20; Jerred agreed it the same day)

Jerred asked (2026-10-20) for 9b to start: the client of the "Device client requirements"
(C1–C23) for Windows and Android, with ES-DE, on Game Repo Server as 9a built it. 9a's
stand-in already does the hard part of a device's side (`gamerepo-device`: pairing with the
pinned certificate, plans, downloads that resume and are checked by SHA-1, the gamelist
merge, the record, removing with shared sets kept); 9b puts screens on it, adds what a
device needs that a folder standing in for one doesn't, and builds it for both systems.
D96, the app's name, is Jerred's (*Game Repo Go*, 2026-10-20); D97–D104 were proposed here
and Jerred agreed them by merging the design (PR #44, 2026-10-20). What part 1 built, and
where it differs, is in "Phase 9b notes, part 1".

**What's built**

- `desktop/device` (`gamerepo-device`) grows into the client's whole backend, still
  without the core (it links `gamerepo-wire`, rustls, SQLite and nothing with archives or
  discs, so it builds for Android as it is): the catalogue kept on the device (D98), the
  queue (D99), *On this device* (D100), removing safely (D101), media on their own (D102),
  the client's settings, and one command table, `app::App::call(cmd, args)`, as the core's
  `api.rs` is for Game Repo.
- `desktop/client` (`gamerepo-client`, Tauri 2): the app itself, for Windows and Android,
  a thin shell over that command table, with pictures through a protocol of its own
  (`picture://`, from the device's cache or the server; a web view won't trust the
  server's own certificate, "Notes for 9b").
- `desktop/client/android` (`tauri-plugin-gamerepo-device`, Kotlin): what only Android can
  do (D97).
- `web/client.html` and `web/client/` (Preact): the four pages, Library, Queue, *On this
  device* and Settings, with the desktop app's look (its tokens, skins and themes) laid out
  for a phone first.
- `gamerepo-cli client-ui --home <folder>`: the client's pages and command table served
  over HTTP with `tests/tauri_shim.js`, as `gamerepo-cli serve` does for Game Repo, so the
  client is tried in Chromium at a phone's size and a PC's, against a real server.
- Game Repo Server: three small additions (below, "What the server adds").

**D96 One client app for both systems, named "Game Repo Go"** (Jerred, 2026-10-20)

- One app from one codebase: `Game Repo Go_<version>_x64-setup.exe` for Windows and
  `Game Repo Go_<version>_arm64.apk` for Android, beside Game Repo's and Game Repo
  Server's on the same release. Identifier `io.github.drflgd.gamerepo.go`.
- Jerred chose it from *Game Repo Client* (Claude's suggestion, beside *Game Repo Server*)
  and *Game Repo* on Android only: it fits under an Android icon and reads as the app for
  on the go. In the code and these notes it's still "the client" (`desktop/client`,
  `gamerepo-client`).

**D97 The Android parts in a plugin of the client's own**

Tauri 2 builds the Rust and the page for Android; a small Kotlin plugin does the rest:

- **All files access** (D87): asks for it on first start (Android's own *Allow access to
  manage all files* screen) and says plainly what it's for; without it the client can
  browse but not add. Android 10, which has no such permission, uses the older storage
  permission. ES-DE needs the same access, so devices that run ES-DE allow it.
- **The device's storage**: its volumes (internal storage and SD cards), so the client
  finds `ES-DE/settings/es_settings.xml` on any of them (C3), and the free space where the
  ROMs go (C9).
- **Downloads in the background** (C10): a foreground service while the queue runs, with
  Android's usual notification ("Downloading 3 games, 45%") and *Pause* and *Cancel* on
  it; a Wi-Fi lock so the connection doesn't sleep; a multicast lock while looking for the
  server ("Notes for 9b"). Android 15 lets such a service run six hours a day; past that
  the queue pauses and goes on when the client is next opened.
- **The pairing token** in the Android Keystore (an AES key kept by Android encrypts it
  in the app's own files); on Windows it's in Windows Credential Manager.
- **Controllers** (Retroid, AYN, Ayaneo): the D-pad already reaches the page as arrow
  keys; the plugin turns the left stick into them too, A into Enter, B into Back, X into
  ticking a game, and the shoulder buttons into a page up or down. On Windows the page reads controllers itself
  (the Gamepad API).
- The APK is built for arm64 (every handheld Jerred named), with an x86_64 build only
  for CI's emulator.

**D98 The catalogue is kept on the device** (C5, C8)

- The client keeps the catalogue in SQLite in its own data folder: the systems (with every
  system's ES-DE folder), the collections and their groups, and every game as the list
  gives it, with FTS5 for search. The first time it fetches the whole list a page at a
  time ("Reading the library: 12,000 of 100,000 games"), then only `changes?since=` each
  time it connects, and the whole list again on a `410`. Browsing, scrolling and search
  are its own copy's, so they're instant and work away from home; a game's details are
  fetched when it's opened and kept.
- **Pictures** (box fronts, at the screen's size) are fetched as they come into view and
  kept in a cache of their own (500 MB by default, set in Settings; the least recently
  shown go first). Away from home a game without a cached picture shows its title.
- **What's shown** (C6): the systems the device has an ES-DE folder for (ES-DE makes them
  all when it's set up, so in practice those it knows), with *Show every system*; games
  already on the device are hidden unless *Show games on this device* is on.

**D99 The queue: games, not files, kept until they're done** (C9–C13, C22)

- A selection shows its games' total size against the free space (C9), the size of the
  media kinds chosen included. *Add to device* first shows the media kinds the library has
  for those games, each with its size, from the plan (D93; C22), ticked as last time on
  this device, and *Add 3 games (2.4 GB)*. The choice is remembered per device.
- The queue (`queue.json` in the client's data folder) holds games, each with its plan
  and its state: waiting, downloading (bytes and speed), paused, waiting for the library,
  done, or what went wrong. Files go three at a time (Settings: 1–4) as the stand-in
  fetches them, each resumed, checked and renamed into place (C11); a game's gamelist
  entry and record are written when its last file is in, so ES-DE never lists half a game.
- When the server can't be reached the queue waits ("Waiting for the library") and goes
  on by itself once it's found again; a plan whose files changed in the library since is
  asked for again. Closing the client and opening it later goes on where it stopped.
- **Windows**: closing the window while games are downloading leaves an icon by the clock
  that shows the progress, and the client quits when the queue is done; Android's is the
  notification (D97).
- When it's done: "Restart ES-DE to see the new games" (C17), as ES-DE reads its gamelists
  when it starts.

**D100 *On this device* is every game ES-DE has there** (C18, C20, C21)

- The client looks through ES-DE's ROMs folder, system by system, for the files ES-DE
  would list (each system's extensions, from the server and kept with the catalogue;
  `<name>.m3u/` folders as one game, as ES-DE treats them), with each game's size including
  its media and manual (ES-DE's `downloaded_media/<system>/<kind>/<name>.*`) and when it
  was last played (the gamelist's `lastplayed`).
- **Where each came from**: a game the record lists came from the library; any other is
  identified by the server (`POST /v1/identify`, a ZIP's CRCs from its directory or a CHD's
  SHA-1 from its header, never the whole file), remembered by path, size and modified time,
  so it's asked once. Games the library doesn't know show as *from elsewhere*.
- **Sorting**: by last played (the default), size, name or system; *Make room* (C20), shown
  when a selection is bigger than the free space, ticks the least recently played games
  (never played ones by when they were added, oldest first) until there's room, for the
  user to change and confirm.

**D101 Removing a game safely** (C19, C21, the safety requirement)

- Removing shows what goes (each file, its media and manual, its gamelist entry) and the
  room it frees, and asks first. A BIOS, parent or device set another game on the device
  needs stays (the record's `needed_by`, as the stand-in does). Saves are never touched:
  ES-DE's emulators keep them elsewhere.
- A game *from elsewhere* goes with every file it's made of: a `.cue`'s or `.gdi`'s tracks,
  an `.m3u`'s discs, a `<name>.m3u/` folder, and its media by ES-DE's names. Nothing is
  removed outside ES-DE's folders (the ROMs folder, the ES-DE folder and the media folder);
  a path that leads out of them (`..`, a link) is refused.
- **Set aside, then deleted**: a removal first moves its files into `.gamerepo-removing/`
  in the same folder (the ROMs folder, the media folder; a rename on the same drive, so
  it's instant), writes `ES-DE/gamerepo/removing.json`, updates the gamelists and the
  record, and then deletes what it set aside. A removal cut short (the battery, a crash) is
  found on the next start and offered *Finish removing* or *Put back*. ES-DE looks only in
  each system's own folder, so it never lists what's set aside.

**D102 Media on their own** (C23)

- A game on the device shows its media kinds, each with its size: one can be removed on its
  own, keeping the game, and one the library has can be added later without downloading
  the game again (a plan asked for with `roms: false`, below).
- For a game *from elsewhere* that the library knows (D100), its media can be added the
  same way; it then shows as from the library and its entry is merged as the client's own.

**D103 One layout for touch, mouse, keys and controllers**

- Library: systems and collections down the side on a PC, a picker at the top on a phone;
  the games as box fronts with title, year and size, scrolling a virtual list (only what's
  in view is in the page, so 100,000 games scroll as 100), with a search across every
  system; a tick on each, and a bar at the bottom with the selection, its size against the
  free space and *Add to device*.
- A game's page (C7): its pictures, description, players, genre, its size on the device
  with the kinds chosen, and whether it's already there.
- Queue: each game with its progress, *Pause*, *Cancel*, and *Pause all*.
- *On this device*: the list of D100 with the free space at the top, ticks, *Remove…* and
  *Make room…*.
- Settings: the library (its name and address, *Pair with another library…*, *Unpair*),
  the ES-DE folder and ROMs folder found (each can be changed, C3; "ES-DE isn't installed
  on this device" when there's none), the media kinds ticked by default, downloads at
  once, the ES-DE custom collection games are put in (none, *On this device*, or the
  collection they came from, C16), the picture cache's size, and the version.
- Every control can be reached with the arrow keys and Enter, in a set order, so a
  controller (D97) moves through the Library and the Queue as a mouse would.

**D104 Releases**

- CI builds the Windows installer as it builds the server's, and the APK on Linux with
  the Android SDK and NDK the runners have. Both go on the same release with the same
  version (`set_version.py` bumps the client too; Android's version code follows it).
- **An APK has to be signed, always with the same key**, or Android refuses each update
  over the last one. The key is kept as two repository secrets (the key file and its
  password); this session can't set secrets, so Jerred adds them once, with a script in
  `tools/` that makes the key on his PC and opens the page to paste it into. Until then CI
  builds and tests the APK but doesn't publish it.
- Installing it on Android needs *Install unknown apps* for the browser or file manager
  that opens it, once; the release notes say so.

**What the server adds**

- `GET /v1/systems?all=1`: every system ES-DE knows (from `platforms.rs`), with its
  folder and extensions and the library's game count (none for most), so *On this device*
  knows what ES-DE lists in a folder the library has no games for.
- `PlanAsk.roms` (default `true`): `false` gives a plan of the media and manuals only, for
  games the device already has (D102).
- `limit` up to 5,000 for a client reading the whole list (D98); a page stays at 500
  otherwise.

**Tests**

- Rust tests in `gamerepo-device`: the catalogue read whole, then by changes, and again
  after a `410`; search and paging in its own copy; the queue kept across a restart and
  resumed, waiting while the server's away and going on when it's back, a game's entry
  written only when its last file is in; *On this device* with games from the library,
  from elsewhere (identified and not) and multi-file games (`.cue`/`.bin`, `.gdi`, `.m3u`
  and `<name>.m3u/` folders); a removal cut short at each step, then finished and put
  back; shared sets kept; nothing outside ES-DE's folders touched (every file outside them
  compared byte for byte and time for time); media removed and added on their own;
  *Make room*'s order.
- Timings: the whole catalogue of 100,000 games read over loopback in under 20 s; a page
  and a search of the device's copy under 50 ms.
- Page test (`tests/client_page.py`): `gamerepo-cli client-ui` with a real server on a
  synthetic library, at a phone's size and a PC's: found by address, paired with the code
  from the control channel, a system browsed, a search, three games ticked against the
  free space, the media kinds chosen, the queue watched to the end, the games in ES-DE's
  folders and gamelists, *On this device* with a game from elsewhere, *Make room*, a
  removal, Settings, and every page moved through with the keyboard alone. Screenshots
  for each.
- Windows CI: builds the client and its installer, runs the page test against the Windows
  server, and drives the real app with WebDriver, as Game Repo's is driven.
- Android CI: builds the APK and runs it on an emulator (x86_64, Android 14) with the
  server on the runner: All files access granted by `adb`, an ES-DE folder made on the
  emulator's storage, the page driven through the web view's debugging socket, a game
  added (its files and gamelist checked with `adb`), the notification seen while it
  downloads, and the game removed. A real device can't be in CI: the first one is
  Jerred's.

**Not in 9b**: the Linux build and the Steam Deck (9c); other frontends, the NAS server,
outside access and handhelds (9d); PC games (9c, D105); BIOS files outside the ROMs folder; save files;
a second library.

**Order of the build**, each a pull request tested before the next: (1) the client's
backend in `gamerepo-device` with the server's additions, tried with the stand-in from the
CLI; (2) the client's pages and the Windows app, with its installer on the release; (3)
the Android build: the plugin, the APK, the emulator test and the signing key.

### Phase 9b notes, part 1: Game Repo Go's backend (built 2026-10-20)

The first of 9b's three pull requests: everything Game Repo Go does below its pages, in
`gamerepo-device`, with the server's additions, tried through the stand-in CLI and tested
end to end against a real server. No pages, window or APK yet (parts 2 and 3).

- **Where**: `desktop/device/src/` gains `catalogue.rs` (D98), `queue.rs` (D99), `scan.rs`
  (D100), `removing.rs` (D101, D102) and `app.rs` (the settings, `Secrets`, and the command
  table `App::call(cmd, args)`). The stand-in's `device add`/`remove` run on the same code
  (`add_planned`, `removing::remove`), so the CLI and the client share one path. The CLI
  runs the client's backend as its pages will: `gamerepo-cli device app <command>
  [<args as JSON>] --to <device folder> --data <client's folder> [--wait]`.
- **The server's additions**: `GET /v1/systems?all=1` gives every ES-DE system but BIOS,
  with its folder and extensions (the platform's own, plus `zip` and `7z` for cartridges
  and arcade, `chd` for discs, `m3u` where a game on several discs gets a folder).
  `PlanAsk.media_only` stands for the design's `roms: false`, so the default stays a whole
  plan; `PlanAsk.named` (a game's key and its file on the device) names its media and
  gamelist entry after the device's file, for a game from elsewhere (D102). `limit` goes
  up to 5,000; a page is still 500 unless asked.
- **D98 catalogue**: SQLite (WAL) with one connection for reading and one for writing, so
  the pages aren't held up while a sync writes; FTS5 over titles and names. A sync reads
  the systems, collections and their members, then the games whole (5,000 at a time) the
  first time, for another library, or after a `410`, and otherwise only the changes. A
  whole read keeps the details and pictures of games still in the library. Pictures go in
  `pictures/` (500 MB by default; the least recently shown go first, down to nine tenths).
- **D99 queue**: one game at a time, its files three at once (1–4). Where it differs: a
  game's files are kept in `.gamerepo-coming/` in their place (the ROMs folder, the media
  folder) until every one is in and checked, then put in place together, because ES-DE
  lists files, not only entries: a `<name>.m3u/` folder with one disc of two would show.
  A file already whole there is only checked when the game goes on. Pause keeps what came;
  Cancel drops it; Resume also tries again a game that went wrong. A refused connection or
  a cut one is "Waiting for the library", tried again every 15 s; a file damaged twice, or
  gone from the library (404, 410, 416), asks for the plan again once; 401 or 403 says to
  pair again. `queue.json` keeps each game's plan and bytes; a game that was downloading
  when the client closed waits to go on. `added` counts games since the "Restart ES-DE"
  notice was cleared.
- **D100 On this device**: the scan follows ES-DE: each system's extensions (from the
  catalogue's systems), folders starting with a dot skipped, links not followed, what a
  `.cue`, `.gdi` or `.m3u` names part of its game, a `<name>.m3u/` folder one game with its
  playlist first; media from `downloaded_media/<system>/<kind>/` by name; names, plays and
  `lastplayed` from the gamelist. A BIOS or device set the record says games share isn't
  listed as a game. Games from elsewhere are checked in the background, a hundred at a
  time, each remembered by its path, size and modified time: a ZIP by its directory's
  CRCs, a CHD by its header's SHA-1 (versions 3 to 5), a disc by its first cue sheet, and
  a loose file up to 64 MiB read whole for its CRC (a cartridge has nothing smaller to go
  by); a 7z or a larger file isn't asked about and shows as from elsewhere.
- **D101 removing**: `removal` shows the files, those kept (needed by another game, or
  media another game of the same name has), the entries and lines, and the room freed.
  `remove` writes `ES-DE/gamerepo/removing.json` (with the entries as they were written and
  the record's games as they were), sets the files aside in
  `<place>/.gamerepo-removing/<id>/`, takes out empty folders, changes the gamelists,
  collections and record, then deletes what it set aside. One cut short is offered *Finish
  removing* or *Put back* (not once deleting began), and another removal waits for it.
  Every path is checked inside its place after following links. A game from elsewhere goes
  with its files, its media by ES-DE's names, its gamelist entry and any custom collection
  lines naming it.
- **D102 media on their own**: `add_media` queues a media-only plan named for the device's
  file (a game from elsewhere is then taken into the record with its own files);
  `remove_media` is a removal of those kinds only.
- **Settings**: the ES-DE and ROMs folders when they aren't found (C3), the media ticked
  (cover, screenshot and marquee at first, then as last chosen), manuals, files at once,
  the custom collection (none; one for every game the client adds, *Game Repo Go* unless
  renamed; or the collection they came from), the picture cache, *Show every system*,
  *Show games on this device*, the device's name and screen size. The pairing token is
  kept by `Secrets`: a file for the stand-in and the tests here, Windows Credential
  Manager and the Android Keystore in parts 2 and 3.
- **Commands**: `status`, `find`, `pair`, `unpair`, `sync`, `systems`, `collections`,
  `games`, `game`, `picture` (a data URL for now; part 2 may serve pictures itself),
  `prepare`, `add`, `queue`, `pause`, `resume`, `cancel`, `clear_done`, `on_device`,
  `make_room`, `removal`, `remove`, `pending_removal`, `finish_removal`, `put_back`,
  `add_media`, `remove_media`, `settings`, `set_settings`. The page is told `queue`,
  `sync`, `device` or `settings` when one changes.
- **Tests**: `serve/tests/client.rs` against a real server on the synthetic library
  (helpers shared with `devices.rs` in `serve/tests/common/`): the catalogue read whole,
  then its changes, then whole after a `410`, kept away from home; the queue with a game on
  two discs paused part way (nothing in the ROMs folder or gamelist), the client closed
  and opened, cancelled, waiting for the library and going on by itself, and a file gone
  from the library; *On this device* with games from the library, a game from elsewhere
  the library knows, two it doesn't, a removal cut short at each step then put back or
  finished, a BIOS set kept, media removed and added alone, and the library, saves and
  everything outside ES-DE's folders compared byte for byte and time for time. `scan.rs`
  has its own tests (the files a game is made of, ZIP and CHD reading, *Make room*'s
  order). `tests/serve_devices.py` drives a second device through `device app` (paired,
  the library read, a game added through the queue, a game from elsewhere recognised, one
  removed), so Windows CI tries the backend through the CLI too.
- **Timings** (release build, in the session): 100,006 games read over loopback in 4.2 s
  (the target is 20 s); a page at 90,000 of the systems on the device 17 ms, a system's
  page by size 1.4 ms, a search 2.5 ms (the target is 50 ms). A page of some systems first
  took 287 ms: SQLite read the system's index and sorted what it found, so the page now
  reads its order's index (each ends with the system) and passes over the other systems'
  games, and asks for no system at all when ES-DE has a folder for every one with games.

### Phase 9b notes, part 2: Game Repo Go's pages and Windows app (built 2026-10-20)

The second of 9b's pull requests: the pages, the Windows app around them and its installer
on the release. Android is part 3.

- **Where**: `desktop/client/` (`gamerepo-client`, Tauri 2): `main.rs` (the commands `api`,
  which runs `App::call` off the window's thread, `app_info` and `pick_folder`; the
  `picture` protocol; the icon by the clock; "go-changed" events) and `secrets.rs`. The
  pages are `web/client.html`, `client.js`, `client.css` and `web/client/` (`state.js`
  holds the store and the address, `#library`, `#game/<key>`, `#queue`, `#device`,
  `#settings`; `keys.js` the keys and controllers; one file per page or dialog). They take
  `lib/` and `ui/icons.js`/`ui/state.js` from Game Repo and nothing else, so part 3 reuses
  them as they are. `gamerepo-cli client-ui` serves them with the backend over HTTP.
- **Pictures**: the `picture` protocol (`http://picture.localhost/<key>/<kind>?size=` on
  Windows and Android, `picture://localhost/` elsewhere) answers from the device's cache or
  the library, at 256 or 512 pixels by the card's width and the screen, cached by the web
  view for a day. The page never holds data URLs, and the web view never has to trust the
  server's certificate. The `picture` command's data URL stays for the stand-in.
- **The look**: Game Repo's `styles.css` and its colour names only, no colours of its own;
  the menu is a `.sidebar`, the Library's bar a `.cmdbar` and the games `.card`s, so a
  skin's textures reach them. Skin and theme are chosen in Settings › *Look* and kept on
  the device. Phone first: under 760 px wide the menu runs along the bottom and the systems
  are a picker above the games; wider, both are down the side.
- **Library** (C5–C9): the games a page of 200 at a time, and only the cards in view (two
  rows either side) drawn, so a list of 100,000 scrolls as one of twenty. Places: every
  game, a system, a collection or one of its groups. A search covers every system (D103)
  and leaves the place; a place picked ends the search. Orders: title, year and size, each
  either way. Ticks stay while moving between places; the bar under the games shows their
  size against the free space, with *Make room…* when they don't fit.
- **Add to device…** (C10–C12): `prepare` for the ticked games, then the media kinds the
  library has for them with their sizes (ticked as last chosen), manuals, and what doesn't
  fit. A game's page offers *Add to device…* and *See what's on this device*.
- **Queue**: refreshed every 0.7 s while a game is coming (the backend's events say when one
  starts or ends); *Pause*, *Resume* or *Try again*, and *Cancel* for each game and all;
  *Restart ES-DE* once games are in, cleared with *OK*.
- **On this device** (C13–C20): every game ES-DE has, with where it came from (*From the
  library*, *The library has it*, *From elsewhere*, *Checking…*); ordered by played longest
  ago (*Make room*'s order), size, name or system; a game opened shows its media with
  *Remove* each and *Add media…*; *Make room* ticks games for the room asked; *Remove…*
  shows each file and the room it frees first. A removal cut short is a note on every page
  with *Finish removing* and *Put back*.
- **Keys and controllers**: the arrow keys move between controls in the order they're
  drawn, and in the games by card and row (Page Up and Down by a screen); Enter opens,
  Space or X ticks, Esc or Backspace goes back. On Windows the page reads controllers
  itself (the Gamepad API: the d-pad and left stick are the arrows, A Enter, B Back, X
  ticks, the shoulder buttons a page); on Android the plugin will (part 3).
- **The Windows app**: one copy at a time (a second start shows the first's window). The
  pairing is a generic credential "Game Repo Go/server" in Windows Credential Manager, for
  the signed-in user on this computer. Closing the window while games download hides it
  and shows an icon by the clock with their progress (D99): a click opens the window again,
  *Quit* stops them until Game Repo Go next opens, and Game Repo Go closes when they're
  done.
  The installer, `Game Repo Go_<version>_x64-setup.exe`, installs for the user without an
  administrator, so it adds no firewall rule: finding the library on the network may make
  Windows ask once to let Game Repo Go use private networks, and typing the library's
  address works either way.
- **The library at another address** (not in the design): when the library can't be
  reached, Game Repo Go looks for it on the network by its id (a 3 s look, at most once a
  minute, from the queue's wait or a sync) and, when it answers there with the certificate
  pinned at pairing, keeps the new address with the pairing unchanged. So a computer given
  another address by the router needs no new code; one that only announces itself at an
  address the device can't reach is never taken.
- **Tests**: `tests/client_page.py` (28 checks) runs the pages in Chromium at a phone's size
  and a PC's against `client-ui` and a real `serve-devices`: pairing (a wrong code
  refused), the Library with pictures, a system and a search, ticks against the free space,
  *Add to device…* with a kind unticked, the queue to the end and the files and gamelists,
  *On this device*'s sources, *Make room*'s order, removals of a game and of a picture,
  Settings and the look, the Library in each of Game Repo's skins, the keys through every page, and the library away from home; the
  library, saves and ES-DE's settings compared byte for byte afterwards.
  `tests/client_ui.py` drives the built app with WebDriver: paired, a picture through the
  protocol, a download, the credential kept and gone after *Unpair*. Windows CI runs both,
  `cargo test -p gamerepo-client`, and checks the installer is made; the release carries
  it. `tests/serve_devices.py` checks the library found again at another address.

### Phase 9b notes, part 3: Game Repo Go for Android (built 2026-10-20)

The last of 9b's pull requests: the Kotlin plugin, the APK, the emulator test and the
signing key. Built as D97 says, except where noted.

- **Where**: the plugin is `desktop/client/plugin/` (`tauri-plugin-gamerepo-device`, a
  crate of its own whose `android/` holds the Kotlin), not `desktop/client/android`, since
  Tauri makes the app's Android project in `desktop/client/gen/android`. That project isn't
  committed: CI makes it with `tauri android init` each time, so a Tauri update brings its
  template with it. `gamerepo-client` is now a library (`src/lib.rs`, the APK's
  `libgamerepo_client_lib.so`) with `main.rs` starting it on Windows; `src/android.rs` is
  Android's side in Rust. The page asks nothing of the plugin itself: it calls the app's
  `storage`, `pick_folder` and `leave`, and Rust asks the plugin, never from Android's main
  thread (each answer comes from there).
- **All files access** (D87): a note on every page until it's allowed, with *Allow access*
  opening Android's own screen for Game Repo Go; when the person comes back it's checked
  again and ES-DE is looked for on every storage volume. Browsing works without it.
  Android 10 asks for the older storage permission instead.
- **Downloads in the background** (C10): the foreground service runs while the queue has
  games coming, waiting for the library or paused from its notification, which shows the
  games left, the percentage and the size, and has *Pause* or *Resume*, and *Cancel*
  (*Resume* isn't in the design). Android 13 and later ask once, on the first download,
  whether Game Repo Go may show notifications. Past Android 15's six hours a day the
  service stops; the queue goes on while the app runs and when it's next opened. The
  multicast lock is held only while the library is being looked for
  (`gamerepo_device::on_browse`), not for the whole download.
- **The pairing** is sealed with an AES key the Android Keystore holds, in the app's own
  preferences (`gamerepo-go-secrets`); nothing else of it is written down. It's unsealed
  once a start and kept in memory, as every call to the library needs it.
- **Controllers**: the plugin turns A, B and X into Enter, Esc and X, the shoulder buttons
  into Page Up and Down, and the left stick or hat into the arrows (repeating after 0.4 s),
  before the web view sees them, so the page's own keys do the rest. A key gives the web
  view focus first when it hasn't any, so a handheld's first press isn't spent on that.
- **Back** (not in the design): Android's Back closes a dialog, goes back a page, and on
  the Library sends Game Repo Go to the background, as Esc does on Windows.
- **The APK**: arm64, Android 10 (API 29) or later, built by the *Android app* CI job on
  Linux with the runner's SDK, NDK and Java 17. Gradle makes it unsigned; CI aligns it and
  signs it with `apksigner` using the key from `tools/android_signing_key.cmd` (the key's
  name inside the file is whatever Windows gave it, so CI reads it from the file). Without
  the secrets it's signed with a throwaway key for the check below and not published, with
  a warning on the run.
- **Tests**: `tests/client_android.py` runs a debug x86_64 build (only a debug build's web
  view can be driven) on an emulator with Android 14 against `gamerepo-cli serve-devices`
  on the runner, at 10.0.2.2: the access note and Android's screen for it, pairing by
  address, a picture through the protocol, the Keystore, a controller's keys, a game added
  into ES-DE's folders, the notification and its *Pause* while the library's away, the game
  coming once it's back, a removal, Back, and no page errors. Then `--smoke` installs the
  signed, minified arm64 APK on the same emulator (Android 14's emulator runs arm64 apps
  by translating them) and checks it starts on the pairing page with the access note,
  which needs the plugin to have come through minifying. `tests/client_page.py` checks the
  note and Back in Chromium. Not tried: a real phone or handheld, an SD card, and
  controllers other than the emulator's keys.
- **Release**: the *What passed* job now waits for Windows and Android, so *Already tested*
  publishes the APK with the installers; the notes give the certificate's SHA-256.

### Phase 9c design: the Steam Deck and PC games on devices (written 2026-10-20)

Jerred asked (2026-10-20, after trying Game Repo Go for Android: "The app works and
connects to the server as it should, go ahead and build phase 9c") for 9c as the roadmap
has it: Game Repo Go built for Linux and usable with the Steam Deck's controls in Game
Mode, and PC games on devices, unpacked into a folder that suits the platform (D105).
D106–D112 are proposed here with the defaults Claude picked; since Jerred asked for it
to be built, they're followed unless he says otherwise. Two pull requests, as 9b's parts:

1. Game Repo Go for Linux and the Steam Deck (D106–D109).
2. PC games on devices, for Windows and Linux (D110–D112).

**D106 One AppImage for Linux and the Steam Deck.**
- `Game Repo Go_<version>_amd64.AppImage` beside the other downloads on each release,
  built on Ubuntu 22.04 so it runs on SteamOS 3 and on current desktop Linux. An AppImage
  needs nothing installed, which suits SteamOS's read-only system; no Flatpak or `.deb`
  for now.
- On the Deck it's started from Desktop Mode, or from Game Mode once it's in Steam (D107).
  ES-DE as EmuDeck sets it up is found as on Windows, from `~/ES-DE/settings/es_settings.xml`,
  whose ROMs folder may be on the SD card.
- Its data is in `~/.local/share/io.github.drflgd.gamerepo.go/`.

**D107 Game Mode.**
- Controllers: Steam Input gives a non-Steam app a standard controller, which WebKitGTK
  hands to the page's Gamepad API, so the Windows code (D103) works as it is: the D-pad
  and left stick move, A presses, B goes back, X selects a game, the shoulder buttons page.
- Typing: a text box reached with a controller in Game Mode opens Steam's on-screen
  keyboard (`steam://open/keyboard`), since nothing else would.
- Settings › *Steam* › *Add Game Repo Go to Steam* adds the app itself as a non-Steam game
  (its AppImage and icon), so it's in Game Mode's library. It follows D109.
- The pages fit the Deck's 1280×800 screen, full screen in Game Mode. Under Game Mode's
  compositor WebKitGTK's DMA-BUF renderer is turned off, which avoids the blank window some
  WebKitGTK apps show there.

**D108 The pairing on Linux is kept in a file only its user can read** (`secrets.json`,
mode 600, in the data folder), as Steam keeps its own sign-in. Not the Secret Service or
KWallet: Game Mode can't unlock a keyring, and an unanswered prompt would stop pairing.

**D109 Steam's files are written only while Steam is closed.**
- Steam keeps non-Steam games in `userdata/<id>/config/shortcuts.vdf` and the Proton chosen
  for each in `config/config.vdf`, and rewrites both itself, so Game Repo Go writes them
  only while Steam is closed, as Game Repo's Steam export does (D28), backing each up first
  (the last five kept).
- While Steam runs (always, in Game Mode) the changes wait, and Settings says so with
  *Restart Steam*: a small helper that outlives Steam closes it (`steam -shutdown`), writes
  the changes and starts Steam again (Game Mode brings it back by itself). Otherwise they're
  written the next time Game Repo Go finds Steam closed.
- Only the shortcuts tagged *Game Repo Go* are the app's; every other is kept as it was.
  The Steam user is the one signed in most recently, changeable in Settings.
- The VDF code moves from the core into a small crate of its own, `gamerepo-steam`, which
  the core and Game Repo Go's backend share.

**D110 PC games in the catalogue.**
- The server lists the library's PC games (D25, D55) as one more system, *PC games*
  (`pcgames`, not ES-DE's `pc`, which is DOS), with each game's title, year, unpacked size
  and pictures. Only devices that ask for it get it: Game Repo Go on Windows and Linux, from
  this version. Android doesn't (D105), nor does the earlier Game Repo Go.
- A game can go on a device when it has an archive of its game (zip, 7z or rar, of the kind
  *install*) or an `extracted/` folder (D6). One that only has an installer is listed with
  why it can't go yet; GOG's installers come later with `innoextract` (D14).

**D111 A PC game's plan.**
- A new place, `pc`: the device's PC games folder (D105: `C:\Games\` on Windows, `~/Games/`
  on Linux, either changed in Settings). Each file goes to `<Title> (<Year>)/<its path in the
  archive>`.
- The server unpacks the archive once, into its data folder beside its made files (the
  newest kept up to the same limit), and the plan gives each file with its size and SHA-1;
  until it's unpacked the plan isn't ready, as with made files (D93). An `extracted/` copy is
  sent as the library has it.
- Only the game's install archives go in this version; its patches, DLC and extras are
  listed as left, with why.
- The device fetches and checks the files as it does every other game's (resumed, written
  under a temporary name, renamed into place), so it never needs room for the archive too.

**D112 Starting and removing a PC game.**
- Windows: a Start menu shortcut in a *Game Repo Go* folder, to the game's program
  (`game.json`'s *launch*, D6).
- Linux: a Steam shortcut (D109), with Proton for a Windows program (`.exe`, `.bat`; Proton
  Experimental unless Settings says another), and as it is for a Linux one. Its pictures go
  in Steam's grid folder when the game has them, as D28 does.
- A game without a program gets no shortcut, and Game Repo Go says so.
- *On this device* lists PC games with the others. Removing one takes the files Game Repo
  Go wrote and its shortcut; files the game made itself in its folder (saves, settings) are
  kept with the folder, and Game Repo Go says how many (saves are never touched, D88).

### Phase 9c notes, part 1: Game Repo Go for the Steam Deck and Linux (built 2026-10-20)

The first of 9c's pull requests: the AppImage, Game Mode, Settings › *Steam* and the
Steam helper. Built as D106–D109 say, except where noted.

- **Steam's files** (D109): `desktop/steam/` (`gamerepo-steam`) holds the binary VDF code
  that was in the core, now with Steam's text VDF (`text.rs`, written back as Steam writes
  it), the Proton chosen per shortcut in `config.vdf`'s `CompatToolMapping` (name,
  `config` empty, priority 250, as Steam writes it), Steam's users from `loginusers.vdf`,
  backups beside each file, and `running()`. Game Repo's Add to Steam uses it unchanged in
  what it writes; its shortcuts are tagged *Game Repo* and backed up as `.gamerepo-*`, Game
  Repo Go's tagged *Game Repo Go* and backed up as `.gamerepogo-*` (the last five of each),
  so neither touches the other's. Steam is found at `~/.steam/steam`,
  `~/.local/share/Steam` or Flathub's folder, or where Settings says.
- **Is Steam running**: on Linux, any process named `steam` that isn't a zombie (read from
  `/proc`; `pgrep` counts zombies, which kept the helper waiting in the test).
- **What Game Repo Go wants in Steam** is kept in `steam.json` in its data folder
  (`desktop/device/src/steam.rs`): each shortcut it wants (its key, name, program, folder,
  icon, Proton or not and pictures) and what it last wrote (Steam's folder and user, the
  shortcuts' ids, the Protons, the grid files). `apply` writes it only when Steam is
  closed, and takes out what's no longer wanted, from the previous user's file too when the
  user changes. Part 2's PC games use the same `want`.
- **Restart Steam**: Settings asks first (Steam closes with any game it's running, and in
  Game Mode Game Repo Go too), then starts the helper, the app itself with `--steam-apply
  <data folder>` (`gamerepo-cli device steam-apply --data` for the tests' stand-in), as a
  unit of the user's systemd (`systemd-run --user`, `KillMode=process`, with the session's
  `PATH`, display and bus passed on, since a unit gets the user manager's), else in a
  session of its own (`setsid`). It runs `steam -shutdown`, waits up to 90 s for Steam to
  close, writes, and starts Steam again outside Game Mode. What it did goes in
  `steam-restart.log` in the data folder; Settings looks again every 3 s while something
  waits.
- **Settings › Steam** (Linux only): Steam's folder when it isn't found, the user when
  there are several, *Game Repo Go in Steam's library* (the AppImage, `$APPIMAGE`, with the
  app's icon written to the data folder as its icon and grid icon), and what waits with
  *Restart Steam…*, or *Write them now* when Steam is closed.
- **Game Mode** (D107) is told by `SteamGamepadUI=1`, `XDG_CURRENT_DESKTOP=gamescope` or
  `GAMESCOPE_WAYLAND_DISPLAY`. There, Enter or A on a text box opens Steam's keyboard
  (`steam steam://open/keyboard`, the app's `keyboard` command), the DMA-BUF renderer is
  off, and closing the window quits rather than hiding to the tray, which Game Mode
  doesn't have.
- **The pairing** (D108): `secrets.json`, written as a new file with mode 600 and renamed
  into place; an older one is set to 600 when read.
- **Words** (Jerred, 2026-10-20: "tick" to change to "queue" or "add to queue", whichever
  makes more sense): Game Repo Go's ticks pick games to add together, which isn't the
  queue itself, so the buttons that put games in the queue say *Add to queue…* (they said
  *Add to device…*) and picking several says *Select* (*Selected*, *Selected games*), on
  every platform, as does Make room on *On this device*.
- **CI**: the *Steam Deck app* job (Ubuntu 22.04) runs `gamerepo-steam`'s, the device's and
  the client's Rust tests and the core's Steam tests, `client_page.py` (Settings › Steam
  against a stand-in Steam folder and a stand-in `steam` command, Restart Steam closing a
  running one, A on a text box in Game Mode), builds the AppImage, starts it, runs
  `tests/steam_helper.py` with it against a stand-in Steam, and drives the built app with
  `client_ui.py --gamepad`: a virtual Xbox 360 pad made with uinput (as Steam Input gives
  one) moves between games, opens one with A and comes back with B through WebKitGTK's
  Gamepad API, and the pairing's file is mode 600. *What passed* and the release wait for
  it, and *Already tested* needs its AppImage.
- **Not tried**: a real Steam Deck, Game Mode itself (gamescope, Steam Input, the
  on-screen keyboard), the Flatpak Steam, and an SD card's ROMs folder.

### Phase 9c notes, part 2: PC games on devices (built 2026-10-20)

The second of 9c's pull requests: D110–D112, built as they say, except where noted.

- **Catalogue (D110).** `catalogue.rs` adds the library's PC games (the `library` rows of
  kind `pc`) as system `pcgames`, named *PC games*, each keyed `pcgames/<id>` (its Library
  key `pc/<id>` in `serve_keys`). Its size is its unpacked files': the `extracted/` folder's,
  else the install archives' members (read from their directories, kept in `serve_sizes`).
  Only a device that asks (`pc=1` on `/v1/systems`, `/v1/games` and `/v1/changes`) gets
  them; Game Repo Go asks on Windows and Linux, and reads its list whole again when what it
  asks for changes. **Changed:** a game with only an installer isn't listed at all, since no
  size can be known for it; asked for by key, its plan says why it can't go.
- **Plan (D111).** `plans.rs` splits a plan's PC games from the rest. Each file goes in place
  `pc` at `<Title> (<Year>)/<path>`, from `extracted/` (`/v1/files/pc/…`) or from the
  install archives unpacked by `unpacked.rs` (`/v1/files/unpacked/<id>/<path>`, its SHA-1
  from `files.json`). An archive is known by its paths, sizes and modified times, so a new
  copy is unpacked again; a game being unpacked is in the plan's `waiting`, and Game Repo Go
  asks for the plan every 2 seconds until it's empty (its queue item says *Being unpacked on
  the library first*). Patches, DLC and extras are listed in `left`.
- **Shortcuts (D112).** The plan's `programs` give each game's program: `game.json`'s launch
  when it's in `extracted/`, else the likeliest `.exe`, `.bat`, `.cmd` or `.sh` (not a
  setup or redistributable). On Windows `device/src/pcgames.rs` makes a `.lnk` in the Start
  menu's *Game Repo Go* folder with WScript.Shell (through PowerShell, paths in the
  environment, no window); it's one of the game's files in the record, so removing the game
  takes it. On Linux it's a Steam shortcut through D109's waiting shortcuts, with Proton for
  a Windows program; the game's cover, banner, hero, logo and icon come with the plan into
  the app's `pc-media/` for Steam's grid. A Linux program is made executable.
- **Removing.** Removing takes the record's files as for any game; `after_removal` takes the
  Steam shortcut out and counts what's left in each game folder (the files the game made),
  returned as `kept_made` and said in the toast. ES-DE isn't restarted for PC games: they
  don't count toward *Restart ES-DE*.
- **Settings.** *PC games* (Windows and Linux): the folder, with *Use the usual folder*; a
  path that isn't whole is refused.
- **Tests.** `serve/tests/client.rs` (a PC game unpacked by the server, another sent from
  `extracted/`, one with only an installer, a patch left; files, the Steam shortcut on Linux
  and the `.lnk` on Windows, removal keeping a save); `unpacked.rs`'s own test; step 13c of
  `tests/client_page.py` (the pages on Windows, Linux and the Steam Deck job).

### Phase 9e design: the big-screen view, Download and the queue, and Jerred's tryout fixes (written 2026-10-20)

Jerred tried 0.5.33 on Android and the Steam Deck (2026-10-20 17:30): "As far as
functionality, everything works great so far". His list, in his order:

1. The Linux app is clunky with a controller in Game Mode (Desktop Mode is fine): it needs
   a redesign for that view, taking a lot of cues from Steam Big Picture's library browsing,
   for the Linux and Android builds, with the option to switch back to the classic mouse
   and keyboard view.
2. *On this device* grows large: an option to group by system, one system open at a time,
   and to remove a whole system's games.
3. "Add to queue" downloads straight away, so it's called *Download*; *Queue* should only
   put games in a queue that's started by hand, with a summary of the size on disc and the
   space free before it starts.
4. On the Deck he'd set ES-DE's folder and an old ROMs folder that didn't belong together;
   removing the games then stopped with "gamelists/gba/gamelist.xml leads out of ES-DE's
   esde folder, so it isn't removed", and after he set the right folder they still showed
   as on the device, so they couldn't be added again.
5. RetroDECK and EmuDeck set up automatically on Linux and Windows, where that's possible.

D113–D117 are Claude's defaults, followed unless Jerred says otherwise. Three pull requests:
the fix (D117, PR #54), then Download, the queue, *On this device* by system and RetroDECK
and EmuDeck (D114–D116), then the big-screen view (D113), which builds on them.

**D113 A big-screen view for controllers, after Steam Big Picture.**
- Two views of the same pages: *Big screen* and *Classic* (today's, D103). Big screen is
  the default on Android and in Steam's Game Mode or Big Picture; Classic everywhere else
  (Windows, Linux's desktop, the Deck's Desktop Mode). Settings › *Look* › *View* switches
  either way on any device, and big screen's own menu has *Switch to the classic view*.
- Its frame: the pages as tabs along the top (*Library*, *Downloads*, *On this device*,
  *Settings*), changed with the shoulder buttons (L1 and R1) from anywhere; the button
  hints along the bottom, as Steam's are (Ⓐ Select, Ⓑ Back, Ⓧ Add to queue, Ⓨ Search, ☰
  Options), showing only what the focused thing does; dark, large type (18 px and up), and
  the skin's colours (D71).
- Moving: the D-pad and stick go to the nearest control in that direction (not the next in
  a list, as D103's order does); the focused tile grows a little and is outlined in the
  skin's accent colour; holding a direction repeats and scrolls. Touch works on every tile
  and button too, for phones.
- Library: a home of shelves, one per system ES-DE has with games (in ES-DE's order),
  each a row of box fronts with *All 2,345* at its end, and *Every game* and each collection
  further down; Up and Down move between shelves, Left and Right along one. A system or
  collection opened is a grid of box fronts filling the screen (the same virtual list as
  D103), with Ⓨ for search and ☰ for the order. Games already on the device carry a mark.
- A game's page: its screenshot or fan art large behind its title (its box front when
  there's none), year, system, players and size; *Download* as the big first button with
  the size, then *Add to queue*, *Media…* (the kinds and their sizes) and, when it's on the
  device, *Remove…*; the description below.
- Downloads and *On this device* (D114, D115) as lists of large rows; their actions on the
  buttons and in ☰.
- Dialogs open as a panel from the right, as Steam's do, with the first button focused;
  Ⓑ closes one.
- Text boxes: Game Mode's on-screen keyboard as now (D107); Android brings up its own.

**D114 Download, and a queue started by hand.**
- *Download…* (today's *Add to queue…*) chooses the media kinds and starts at once, as
  now; on a game's page it's the big button, and for games selected it's on the bar.
- *Add to queue* puts the games in the queue *not started*, with the media kinds last
  chosen and no dialog (Ⓧ in big screen, a button in classic). Nothing downloads until
  *Start downloads…*.
- The Queue page becomes *Downloads*: what's downloading (with its progress, *Pause*,
  *Cancel*), *Queued* (each game with its size and *Remove from queue*, and *Start
  downloads…*), and *Done*. The queue is kept across restarts (D99), queued games too.
- *Start downloads…* shows the summary first: each game with its size on disc (what's to
  fetch, games and media), the total, the space free where they go (the ROMs folder's
  drive, and the PC games folder's when that's another), and what's left after. Without
  room for all of them it says how much more is needed, offers *Make room…*, and starts
  only once there's room.

**D115 On this device by system.**
- Its first order is *By system*, the new default: each system a row with its name, its
  number of games and their size; opening one closes the one open before; in it, its games
  as now, played longest ago first. The other orders (*Played longest ago*, *Largest*,
  *Name*) show one list, as now.
- Each system has *Remove all…* (in ☰ in big screen): the removal of D101 for every game of
  the system, showing what goes and the room it frees first.

**D116 RetroDECK and EmuDeck found by themselves.**
- Game Repo Go looks for ES-DE where RetroDECK and EmuDeck put it, as well as where ES-DE
  puts itself, and takes the ROMs and media folders from that ES-DE's own settings, so the
  folders always belong together:
  - RetroDECK (a Flatpak, Linux only) starts ES-DE with its folder in
    `~/.var/app/net.retrodeck.retrodeck/config/ES-DE/` (before 0.8.0b,
    `…/config/emulationstation/.emulationstation/`). Its `es_settings.xml` names the ROMs
    and media folders in full (`~/retrodeck/roms`, or `retrodeck/` on the SD card), and its
    `gamelists` and `collections` are links into `~/retrodeck/ES-DE/` (D117). RetroDECK's
    own `config/retrodeck/retrodeck.json` (`paths.rd_home_path`) names its folder.
  - EmuDeck on Linux uses `~/ES-DE/` (found already), its ROMs folder `Emulation/roms` and
    its media `Emulation/tools/downloaded_media`, both named in `es_settings.xml`;
    `~/.config/EmuDeck/settings.sh` (`emulationPath=`) names the Emulation folder, which
    may be on the SD card.
  - EmuDeck on Windows installs a portable ES-DE in
    `%APPDATA%\EmuDeck\EmulationStation-DE\ES-DE\` (`settings\es_settings.xml`; older
    versions without `settings\`), and `%APPDATA%\EmuDeck\settings.ps1`
    (`$emulationPath=`) names the Emulation folder.
- When it finds more than one, Settings › *ES-DE* lists each by name (*RetroDECK*,
  *EmuDeck*, *ES-DE*) with its ROMs folder, and asks which to use, instead of picking one.
- Settings warns when the ROMs folder chosen by hand isn't the one ES-DE's settings name,
  with *Use ES-DE's* (the mismatch in item 4).
- RetroDECK is Linux only; EmuDeck is found on Linux and on Windows.

**D117 Removing follows ES-DE's own linked folders; games left behind are marked** (the fix,
built in PR #54).
- RetroDECK and EmuDeck keep some of ES-DE's folders elsewhere and link them in. A link
  at the first level of one of ES-DE's folders (its `gamelists` or `collections`, a
  system's folder) is now followed when removing; one deeper down still isn't (D88).
- A game Game Repo Go added whose own files aren't where it put them (a folder changed in
  Settings since) isn't counted as on the device: *On this device* marks it *Files not
  found*, with no size, Make room passes it by, the Library offers it again, and removing it
  takes it off the list with its gamelist entries and the media still in ES-DE's folders.
  The copies in the old folder are left as they are, as that's no longer ES-DE's.
- A game whose own files are only partly gone (a disc deleted by hand, Jerred's question
  of 2026-10-20 18:26) isn't counted as on the device either: *On this device* marks it
  *Files missing* with the size of what's left, and the Library offers it again. Both kinds
  have *Download again…*; added again, only the files that are gone come (those still there
  match the record), and the record's entry is replaced. Built in PR #55.

### Phase 9e notes, part 1: the fix (built 2026-10-20, PR #54)

D117 as it says. `removing.rs`'s `inside()` also accepts the place a first-level link of
one of the device's places leads to; `missing()` says a game's own files (not its media,
not files another game needs) are all gone, and `app.rs` leaves such a game out of what's
on the device, *Make room* and what the Library marks as held. A removal lists the files
that aren't there as `gone`, and the dialog says they're only taken off the list. Test:
`serve/tests/client.rs`, `games_left_in_an_old_roms_folder_can_be_added_again_and_removed_through_linked_folders`
(gamelists linked out, as RetroDECK does); step 9b of `tests/client_page.py`.

### Phase 9e notes, part 2: Download, the queue, by system, RetroDECK and EmuDeck (built 2026-10-20)

D114–D116, built as they say, except where noted.

- **The queue (D114).** `queue.rs` has a fourth state, `Queued`, which the worker passes
  by; `enqueue` puts games in it, `start_queued` makes them waiting, and *Download* on a
  queued (or failed, or paused) game starts it with the media now chosen. `add` takes
  `start: false` for *Add to queue*, which keeps the media kinds last chosen and doesn't
  change them. `start_summary` asks one plan for each set of media kinds among the queued
  games and returns each game's size (what's to fetch), the total, and for the ROMs folder
  and the PC games folders their size and free space (one line when they're on the same
  drive, `same_drive`); `short` is how much more is needed. The page's *Start downloads…*
  dialog (`queue.js`'s `StartDialog`) shows it and starts only with room. **Changed:** the
  summary is one line per drive, not per folder, as that's where the room is.
- **By system (D115).** `device.js`'s `BySystem`: the rows are those of the other orders,
  grouped by `system`, each group a button opening it (one at a time; a device with one
  system opens it) and *Remove all N…*, the D101 removal for the group's games. Systems go
  by name; the page opens *By system* each time, and *Make room* changes it to *Played
  longest ago*.
- **RetroDECK and EmuDeck (D116).** `installs.rs` lists the places each sets ES-DE up
  under the user's folders (or each Android storage volume) and opens each with
  `Device::open_esde`, which now accepts ES-DE 2's `es_settings.xml` at the folder's top as
  well as `settings/es_settings.xml`. `app.rs`'s `device()` uses the folder set in Settings,
  else the one found, else asks: more than one found is an error naming them, shown in
  Settings › *ES-DE on this device* with *Use this one* for each (it sets the folder and
  clears the ROMs folder, so ES-DE's own is used). `status` gives `device.installs`,
  `device.by` and `device.esde_roms` (ES-DE's ROMs folder when the one set by hand
  differs), which shows the warning with *Use ES-DE's*. **Changed:** EmuDeck's
  `settings.sh` and `settings.ps1` aren't read: the ES-DE it sets up names its ROMs and
  media folders itself, so they're only used to label `~/ES-DE` as EmuDeck's.
- **Files gone (D117, the rest).** `removing.rs`'s `partial()` (some of a game's own files
  gone, not all) beside `missing()`; such a game isn't in `keys_on_device`, its row has
  `partial` and only what's there in its size, and *On this device* has *Download again…*
  for it and for a missing one. Test: the disc deleted by hand in
  `games_left_in_an_old_roms_folder_can_be_added_again_and_removed_through_linked_folders`.
- **Labels.** *Download…* and *Add to queue* on the Picked bar and a game's page; the
  page is *Downloads*, its nav badge counts what's downloading, else what's queued.
- **Tests.** `serve/tests/client.rs`, `queued_games_wait_to_be_started_and_retrodeck_and_emudeck_are_found`;
  steps 3b, 4, 6 and the PC step of `tests/client_page.py`.

### Phase 9e notes, part 3: the big-screen view (built 2026-10-20)

D113, built as it says, except where noted.

- **Which view.** `state.js`'s `usualView()` is *Big screen* on Android and in Game Mode
  (`info.game_mode`), *Classic* elsewhere; Settings › *Look* › *View* (`#set-view`) keeps a
  choice in `go-look` (`view`, empty for the usual one), and `applyLook` sets
  `data-view="big"` on the page, which `client.css`'s big-screen section keys on. Big screen
  with the theme *System* is dark.
- **`web/client/big.js`.** The frame (`BigBar`, the tabs; `Hints`, the bottom bar), the
  Library's `Shelves` (one per system with games, in the sidebar's order, each loading its
  first 15 games by title once it's near the screen, then *All N*; *Every game* and the
  collections last), `BigGame` (the hero picture: fan art, else a screenshot, else the box
  front, at 512, as no larger size is served), and the dialogs `OptionsDialog` (☰: the
  page's order, *Make room…* on *On this device*, *Switch to the classic view*),
  `ChooseDialog` (a `<select>`'s choices as a panel of buttons) and `MediaDialog`. A system
  or collection opened is the classic view's grid with larger cards; Downloads, *On this
  device* and Settings are the classic pages made larger by CSS.
- **Hints.** The bottom bar reads `data-a`, `data-x` and `data-say` from the focused
  control and its parents (a tile says *Open* and *Add to queue*, and its system, title and
  size), else names what Ⓐ does to it (*Choose*, *Type*, *Tick*, *Select*); each hint is a
  button too, for touch.
- **Moving (`keys.js`).** In big screen an arrow goes to the nearest control whose centre
  is that way (distance ahead plus twice the distance across), skipping those with
  `tabindex="-1"` (the tabs, the hints, the toast's button, which have their own buttons);
  Up and Down scroll a long text (`.go-scroll`) before leaving it. PageUp and PageDown (L1
  and R1) change tab; Y searches; ☰ (Start, `ContextMenu`; F10 on Android, as its web view keeps the menu key) opens Options; Enter on a list
  opens `ChooseDialog`. `data-input` on the page says whether the last input was a pointer
  or keys: the focus ring and focusing the first thing on a page (`data-first`) are only for
  keys, so touch shows neither. `useFocus` puts the focus back where it was on each page
  (by `data-key` or id), and a dialog closed gives it back to what opened it. Android maps
  the controller's Y and Start (`Controllers.kt`) to the keys the page reads.
- **Dialogs** open as a panel from the right, with their main button at the top and
  focused (once it's enabled: *Start downloads…*'s waits for its summary).
- **Phones.** Under 760px wide and portrait the tabs go along the bottom with their icons
  and the hints are hidden, as there's no controller; short screens (480px high) make the
  bar and tiles smaller.
- **Changed:** *On this device*'s order is kept in the store across visits (so Options
  can change it), not reset to *By system* each time; *Make room* still changes it to
  *Played longest ago*. Holding a direction repeats (on a controller after 400 ms, then
  every 90 ms) without speeding up.
- **Tests.** Step 13 of `tests/client_page.py` (Android, a phone held upright) and step
  13d (Game Mode at 1280×800: the frame, moving, Ⓧ, a game and back, the tabs, *Start
  downloads…* as a panel, Options, a list as a panel, search, the switch to classic);
  step 5 of `tests/client_android.py` presses the controller's buttons on the emulator.

### Jerred's Steam Deck tryout of 0.5.37 (built 2026-10-21)

Jerred, 2026-10-21 01:08, downloading a PC game he'd zipped himself on the Steam Deck: no
unpacking was shown after the download, the game was two folders deep (he'd zipped its
folder, not what's in it), no Steam shortcut appeared, and the Deck's 16:10 screen wants
Game Repo Go fitted to it ("offering some different resolutions or checking the screen for
different ratios at launch"); he said yes to Restart Steam on Downloads and to unpacking
progress. The shortcut wasn't lost to the extra folder (the program is looked for at any
depth): Steam was running, so it waited for Steam to close (D109). D124–D127 are Claude's
defaults, followed unless Jerred says otherwise.

**D124 A game zipped as its folder isn't put in that folder again.** When every file of a PC
game (from `extracted/` or its unpacked install archives) is in one top folder, the plan
leaves that folder out (`plans.rs`'s `lone_top`): the files go straight into
`<Title> (<Year>)/`, and the program and the folder it starts in with them. A game already on
a device keeps its paths until it's removed and downloaded again.

**D125 Restart Steam on Downloads.** On Linux, once a PC game is in while Steam's running and
its shortcut waits, Downloads says *Restart Steam to see the new PC games in it*, with
*Restart Steam…* (asked first, as Steam closes with what it runs, and in Game Mode with Game
Repo Go) as Settings › Steam has it (`queue.js`'s `SteamWaiting`, `#queue-steam`). It goes
once the shortcuts are written.

**D126 How far the library's unpacking has got.** The server's unpacker counts the bytes
written of the whole (the archives' members' sizes, read from their lists first); a plan's
`unpacking` gives each waiting game's `done` and `size`, and Game Repo Go's queue item
(`unpacked`, `unpack_size`) shows *X of Y unpacked* with its bar, or a moving bar while it
waits its turn. A small archive is unpacked before Game Repo Go first asks for the plan, so
nothing shows for it: that's what Jerred saw.

**D127 Full screen.** Settings › *This device* › *Full screen* (`full_screen`: `usual`,
`always`, `never`; on Windows *No* or *Yes*). The usual is full screen in Steam's Game Mode
(`steam::game_mode`), else a window; a window the screen isn't bigger than (the Deck's
desktop is 1280×800, the window 1180×800) is maximised when it opens (`lib.rs`'s `fit`, run
at launch and when the setting changes). The page is laid out for any shape of screen, so a
16:10 one needs no size of its own; the big-screen view's tests run at 1280×800.

- **Tests.** `serve/tests/client.rs`'s PC games test (no doubled folder) and `plans.rs`'s
  own test of `lone_top`; `unpacked.rs`'s test of the count; step 13b of
  `tests/client_page.py` (Full screen's choices, kept) and 13c (Steam running while a PC game
  downloads: Downloads offers Restart Steam, which closes it and starts it again; the game's
  files at the top of its folder).

### Jerred's import notes (built 2026-10-20)

Four of Jerred's notes of 2026-10-20 21:19, built as he asked, in one pull request:

- **Stopping a large zip.** `archive::copy_stoppable` copies a megabyte at a time and
  checks Stop between them; `organise::copy_file` (which every copy and the staging of a
  zip's member go through) removes the part-copied file when it stops. Members not wanted
  are skipped the same way, as reading past them in a zip is a copy to nowhere.
- **The progress bar at the bottom.** `addJob`'s `update(text, part)` takes how much is
  done (0 to 1, from a job's `item`/`items` or `done`/`total`), and the status bar shows it
  beside what's running, or a moving bar when it isn't known; the list of what's running
  has one for each.
- **"need review".** Home's *Next* says "N files in <system> need review" (Help too).
- **Leaving games where they are.** Import's *How* has *Leave them where they are*
  (`HowControl`'s `leave`): the folders are added to *Folders with games* (with the System
  chosen, if one is) and scanned, and nothing is copied. A folder with games outside the
  library folder with games a DAT knows is `outside` in Home's listing
  (`roots::in_library`); while there's one, the Import page shows *Move into the
  library…* (`#import-gather`), which
  makes `organise::gather_plan`: for each system with games outside, a move of the games
  with none of their files inside (`Options.outside_library`) into that system's folder in
  the library (its first D77 place there, else a folder named for the system beside the
  other systems' folders), merged into one plan, previewed and undone as one change. A
  system with no DAT is listed as left out. The folders stay in *Folders with games*, and
  files no DAT knows stay in them.

### Phase 10 design: variants, custom DATs and tags (written 2026-10-20)

Jerred, 2026-10-20 21:19: most files no DAT knows are translations, hacks, prototypes or
mods that add a feature. There should be support for several DATs per system, chosen on the
Audit page; a *custom* DAT per system, filled with these variants; their names compared with
the main DAT's (libretro's, shipped) to suggest the original game, shown on Audit's
*Unknown* tab beside the file's name; the parentheticals at the end of a variant's name kept
in its name everywhere, even when its details come from the original, and treated as tags
the user can add to and pick from a drop-down; with no game to match, the file added to the
custom DAT as it is, renamed and matched again; and until then, the files kept out of the
library. His examples (Game Boy Advance):

- *Dark Eden (Prototype).gba*: a prototype of a game that may or may not have come out.
- *Donkey Kong 3 (NA, Animal Crossing GameCube Link).gba*: the North American release, from
  Animal Crossing's link to the GameCube.
- *Dragon Quest Monsters - Caravan Heart (English Translated).gba*: a translation of a game
  released only in Japan.

D118–D123 are Claude's defaults, followed unless Jerred says otherwise. Two pull requests:
the custom DAT, the suggestions and the tags, with variants in the Library, collections,
exports and devices (D119–D123); then several DATs per system on the Audit page (D118).
Arcade systems are left out for now: their hacks and bootlegs are sets of many ROMs, which
MAME's own DATs and the *Unknown* tab handle as they are.

**D118 A system is audited against several DATs.** Each system has a *main* DAT, chosen as
now (the one Audit's *DAT* picker sets, libretro's No-Intro or Redump DAT by default), its
custom DAT (D119), and any of its other DATs ticked *Audit with it too* (a DAT of
translations from a translation group, say). Audit's picker becomes *DATs…*, which lists the
system's DATs with the main one chosen by a radio button and the others by ticks; it's
there with one DAT too, with *Import a DAT…*. The totals are the main DAT's, with a line for
each other one ("Custom: 14 variants · Translations (2024-05): 3 of 120"); the lists show
every ticked DAT's games, each named with its DAT where it isn't the main one; *Unknown* is
the files none of them knows. The Library, collections, exports and devices take a system's
games from the same DATs, in that order, a game listed once by name, as collection groups'
DATs are taken now (D75). Kept in library.json as `audit_dats` (the main one, as now) and
`also_dats: {system: [DAT name]}`.

**D119 A custom DAT per system, written by Game Repo.** It's a Logiqx DAT kept with the
others, at `_library/dats/<system>/Custom - <System>.dat` (name *Custom - <System>*,
version *custom*), made the first time a variant is added. Each variant is a game in it,
under the name the user gives it, with its file's size, CRC32, MD5 and SHA1 from the scan,
and `cloneof` naming its original in the main DAT (D120); a game of its own has none. A
game of several files (a cue sheet and its tracks, a game's folder of discs) is one game
with all of them. It's loaded and matched like any other DAT, so its games are *Have* on
Audit once their files are found, *Misnamed* until they're renamed to their names
(*Rename to the DAT's names…*, as for any DAT), and *Missing* if their files go. Every
change writes it again (to a temporary file, then in its place) and loads it again; the
twenty versions before are kept in `_library/dats/<system>/custom-versions/`, and each
change's message has *Undo*. Its header's comment says that `cloneof` names games of the
main DAT, so it can be used in clrmamepro or RomVault as it is. When a new version of the
main DAT renames an original, the variants' `cloneof` follows by the original's ROMs, as
D45 does for game folders. Settings › DATs lists it with the others (marked *Custom*), with
*Show the file*.

**D120 The original is suggested by comparing names.** For each unknown file, its name
(without the extension) is split into its title and the parentheticals and brackets after
it (`dat::parse_name`), GoodTools' codes are read as words ((U) USA, (E) Europe, (J) Japan,
[T+Eng] English Translated, [h] Hack, [p] Pirate, [b] Bad Dump, [a] Alternate, [f] Fixed,
[t] Trainer; [!] is dropped), and the title is compared with the titles of the main DAT's
games: made lower case, without accents and punctuation, "&" as "and", "The" at either end
dropped, Roman numerals as numbers. The same title is a sure match; otherwise the closest
by the words and letters they share, if close enough, is a likely one. Among games with
the same title (a game's releases and revisions) the one whose ROM is the file's size comes
first (a translation patch keeps the size of the release it was made for, usually), then
the collection rules' region order. Up to three are offered, each marked *Same title* or
*Close name*. *Dragon Quest Monsters - Caravan Heart (English Translated)* suggests
*Dragon Quest Monsters - Caravan Heart (Japan)*, and its tag is *English Translated*.

**D121 The parentheticals are tags, kept in the name.** A variant's tags are the parts of
the parentheticals and brackets after its title, split at commas: *Donkey Kong 3 (NA,
Animal Crossing GameCube Link)* has the tags *NA* and *Animal Crossing GameCube Link*. They
live in its name in the custom DAT, so nothing else has to keep them, and the name is kept
as written until its tags are changed; a tag added is written in parentheses of its own at
the end. The tag list is in library.json (`variant_tags`), started with *Prototype, Beta,
Demo, English Translated, Translated, Hack, Mod, Homebrew, Unlicensed, Pirate, Bug Fix,
Restoration, Colorized, Enhanced*, and every tag used in a custom DAT joins it. The review
(D123) has a drop-down of the list for each variant, with *New tag…*, which adds one to the
list; Settings › Library › *Variant tags* renames or removes them. The Library filters by
tag (*Tags*), and a collection's rules can take or leave out variants, and variants with a
tag.

**D122 A variant keeps its own name, and uses the original's details.** Wherever a game's
name shows (the Library, its page, collections, exports, devices), a variant shows its own
name with its tags. Its details, pictures and manuals are the original's (from the
original's game folder) until it has its own: its own game folder
(`_library/games/<system>/<its name>/`) keeps what's changed by hand, its documents, and
what a scrape of it found (*Scrape* on its page asks the sources for it by its own file, and
what they know wins over the original's). Scraping a system or collection scrapes the
originals of its variants, not the variants. In the Library a variant sits beside its
original, and isn't folded into it by *One per title*; its page says *Variant of* the
original, with a link, and the original's page lists its variants. An export or a device
gets a variant as a game of its own, under its own name, with the original's pictures
under the variant's names (`cover.jpg` and so on, D46).

**D123 Files no DAT knows stay out until they're dealt with, on Audit's *Unknown* tab.**
As now, the Library, collections, exports and devices don't have them. The *Unknown* tab
lists each file with its suggested original (D120), its tags and its folder, and for each:
*Add as a variant* (of the suggestion), *Choose the game…* (search the main DAT), *Add as a
game of its own* (no original), *Edit…* (its name and tags: the title in a text field, the
tags as chips with the drop-down, the original with a search) and *Leave it*. Several can
be ticked and added with their suggestions at once (only those with one). Adding renames
nothing: the file is then *Misnamed* if its name differs, and *Rename to the DAT's
names…* renames it as one change with Undo. *Remove from the custom DAT* on a variant's
page puts its file back on *Unknown*. Home's *Next* ("N files in Game Boy Advance need
review") opens the tab; an import that brings in files no DAT knows ends with "N files no
DAT knows need review" and *Review them…*. *Add a game…*, for a ROM no DAT knows, adds it
to the custom DAT the same way (games added before, kept in folders named by their SHA1,
show as they do now).

### Phase 10 notes, part 1 (built 2026-10-20)

D119–D123, in `desktop/core/src/variants.rs` and `web/ui/variants.js`; D118 (several DATs
per system) is part 2. Where it differs from the design:

- **The custom DAT's file** is `_library/dats/<system>/<name> (custom).dat` (name *Custom -
  <System>*, version *custom*), so a DAT of the same name imported by hand doesn't take its
  place. Its kept versions are `custom-versions/<time>-NNN.dat`, newest last. A DAT changed
  in its place (by hand, or by clrmamepro) is loaded again at the next scan or start, by its
  size and time (`dat::keep_stamp`, kept in `index_meta` as `dat_file:<path>`).
- **Suggestions (D120)**: the same title scores 1; a DAT title that's the first two or more
  words of the file's 0.8; otherwise the larger of the words' and the letter pairs'
  likeness, 0.6 or more to be offered. Arcade systems get none (Unknown is as it was).
- **Tags (D121)**: Settings › Library › *Variant tags* isn't built yet; the list grows with
  *New tag…* in the dialog. The Library's filter is *Tag*.
- **A variant's details (D122)** aren't read through from the original: its own game
  folder gets a copy of the original's sources' answers (their titles with the variant's
  tags) and links to its pictures, when it's added and whenever the original is scraped.
  Scraping a variant scrapes its original (the sources rarely know a translation or a hack
  by its hash); a game of its own is scraped as any game. What's changed by hand on a
  variant stays its own. Exports and devices get variants as any Library game.
- **Unknown (D123)**: *Leave it* is doing nothing (the file stays on Unknown). Each row has
  *Add* (with a suggestion) or *Choose…*, and *Edit…*; its right-click menu has *Add as a
  variant of* each suggestion, *Choose the game…*, *Add as a game of its own* and *Edit
  its name and tags…*. Ticked files are added with their suggestions, or as one game of
  several files (*Add as one game…*). *Remove from the custom DAT* is on the Variants tab
  and in a variant's page's menu, with *Edit the variant…*. Home's *Next* has "N files in
  <System> no DAT knows need review" (kind `unknown`), and an import that brings files no
  DAT knows ends with "N files no DAT knows need review." and *Review them…*. *Add a
  game…* writing to the custom DAT isn't built yet.
- **Collections**: `Rules.variants` ("" with the other games, `without`, `only`) and
  `Rules.tags` (variants with one of them); variants aren't left out by the flags, the
  regions or *One per title*. The Library's *Save as a collection…* with a tag chosen takes
  only variants with it.

### Phase 10 notes, part 2 (built 2026-10-20)

D118, in `audit.rs` (`also_dats`, `set_also`), `dat::update_current` and the Audit page:

- **Kept** in library.json `also_dats: {system: [DAT name]}` as designed, and in the index
  as `dats.also` (set by `update_current` from library.json, so a new version of a DAT
  ticked is ticked too). The main DAT is never one of them, and the custom DAT always is.
- **The picker**: the *DAT* drop-down stays for changing the main DAT quickly; *DATs…*
  beside it (there with one DAT too) has the main DAT by a radio button, *Audit with it
  too* ticks for the others, the custom DAT as a line of its own, and *Import a DAT…*
  (`audit_dats_set`).
- **The lists are the main DAT's**, not every ticked DAT's together: each DAT audited
  with too has a line under the totals ("Audited with it too: Translations (2024-05) 3 of
  120") with *Show its lists*, which shows that DAT's tabs without making it the main one
  (`audit_summary`'s `view`), and *Back to* the main one. Unknown and Variants are the
  system's, so they aren't there while another DAT's lists show. Merging several DATs'
  lists into one table is left for later.
- **Unknown** is the files none of the system's audited DATs knows (`UNMATCHED` leaves out
  the matches of DATs with `also`). The Library and collections take a system's games from
  its main DAT, its custom DAT, then the DATs ticked, a game once by name (`browse::
  rebuild_system`, `collection::dats_of`; not for a collection of variants only).

### Phase 10 notes, part 3: PC games in Game Repo (Jerred's tryout, built 2026-10-21)

D124–D127 are Game Repo Go's Deck fixes ("Jerred's Steam Deck tryout of 0.5.37"). These three are from Jerred trying PC games in
Game Repo: a game no store sells any more couldn't be left unmatched, a PC game couldn't be
removed, and every import into a game added its files to what it had.

- **D128 No match.** The review list has *No match* on an item a search, its name or you
  matched (and on one going into a game there): `pcgames::unmatch` takes away what the
  answer put in (ids, details, artwork, how it was found) and gives back the title, year
  and source its files and name gave (the item's `read`, kept when it's read), as a new game
  of its own (status `own`, "Its own game", never an update), its title and year for you to
  change. Identify… has *None of these* (`onNone`) for the same. On a game in the library,
  `pcmeta::unmatch` empties `game.json`'s ids, drops its GOG slug, `identified_by` and
  artwork still to fetch, and takes the `id` out of each source's answer; its title stays,
  and so do the details and pictures the sources gave (the message offers *Delete
  metadata…*, which has Undo). It isn't a change of its own: Identify… again puts the ids
  back. Commands `pc_item_unmatch` and `pc_unmatch`.
- **D129 Remove a PC game.** *Remove from the library…*, in the PC games panel and in a PC
  game's page's ⋯ menu, is an Organise change of kind `pc_remove` (`pcgames::remove_plan`,
  `pc_remove_plan`), with the usual preview, History and Undo; as it starts, the panel or
  page showing the game closes (OrganiseDialog's `onRun`). It sets aside each file on
  its own (Undo doesn't put a whole folder back where one's been made again): every file of
  `PC/<Title> (<Year>)/`, then `_library/games/pc/<id>/`, and `game.json` last, so a step
  that fails leaves the game listed. Its folder's files go to the set-aside folder at the
  top of the PC games folder, its details' to `_library/games/`'s. `after_remove` takes away
  the folders it left empty (never the PC games folder or `games/pc`) and makes the index
  forget the game, or know it again after Undo (`meta::sync`, `browse::refresh`). A Steam
  shortcut is left: changing `shortcuts.vdf` needs Steam closed and can't be undone with the
  rest, so the preview says it stays until Add to Steam… is run again (`steam::added`).
- **D130 One install and one unpacked copy a game.** An item of part *install* or
  *extracted* going into a game that has that part already sets the old one aside first
  (its files in `game.json`, and for an unpacked copy everything in `extracted/`, with the
  program if it was in there) and records the new; the review list says "Replaces its
  installer" or "Replaces its unpacked copy" (from the item's `game_parts`), and the preview
  lists what's set aside with why. Patches, DLC and extras add up as before. It's once per
  game per import, so the items of one import that are the same part (an installer's
  `.bin`s, discs) are the new one together, and replacing the installer leaves the unpacked
  copy as it is. The `game.json` it replaces is set aside at the top of the PC games
  folder too, so a game's folder holds only the game.

### Two later items: the main DAT in the DAT files list, the big screen's size (built 2026-10-21)

Jerred, 2026-10-21 02:52, after v0.5.38: "What's next". Two of the roadmap's later items,
both his of 2026-10-20, built first as Claude's recommendation while he chooses; D131 and
D132 are Claude's defaults, followed unless he says otherwise.

**D131 The main DAT, chosen in the DAT files list too.** Where the DAT files are listed
(Import › *DATs*, which Settings' *DAT files* became with D78), a system with more than one
DAT it can be audited against (each one's version in use, not its custom DAT) shows *Main
DAT* on its main one and *Audited with it too* on those ticked (D118). Each other one has
*Make it the main DAT*, which does what Audit's *DAT* drop-down does (`audit_dats_set`: the
main DAT by name in `audit_dats`, the DATs audited with it too kept, less the new main one),
and the system's heading has *DATs…*, the same dialog as Audit's. The `dats` command marks
each row `main` and `also` (`audit::mark_roles`).

**D132 The big screen's size.** Game Repo Go's Settings › *Look* › *Size*, shown while the
view is the big screen: *Smaller, for a phone*, *As it is, for a TV or the Steam Deck*, or
*Larger, for a TV across the room*, kept on the device with the view and skin (`go-look`'s
`size`). It's CSS `zoom` on the page (0.8 or 1.2) under `data-size`: the type, box fronts,
buttons and gaps all change together, and the frame still fills the window (the bar, the
tabs along a phone's bottom and the hints stay at the edges); 0.8 brings the big screen's
type to about the classic view's on a phone.

- **Tests.** Step 13 of `tests/client_page.py` (on a phone held upright, *Smaller* draws a
  tile at 0.8 of its height, kept in `go-look`, the tabs still along the bottom); the end of
  `tests/desktop_page.py`'s variants part (the roles marked, *Make it the main DAT* kept in
  library.json and shown in Audit's drop-down).

### Reading a big game once on import (built 2026-10-21)

Jerred, 2026-10-21 11:27: importing a PC game, "the process of scanning a larger game can
take significant time"; 11:32: it was a ZIP, and a fix would probably apply to larger
console games (PS4) too. The cause: reading the inbox hashed every file whole (CRC32, MD5
and SHA1, one after another on one thread: about 230 MB/s on the cloud machine) before the
list showed, so a 50 GB ZIP took minutes; a console Import read each file whole when it
read the folders, again for its plan, and the copy again to check it; *Add a game…* hashed
its files before the preview. D133 is Claude's default, followed unless he says otherwise.

**D133 A game is read once on import.**

- **PC games.** Reading the inbox takes each file's size, looks inside (a ZIP's or 7z's
  list of names, a `goggame-*.info` or `steam_appid.txt`) and identifies it, as before; a
  file's contents are read only for an item whose every file is as big as one in the
  library (to tell *In the library already*, by SHA1; a file of theirs that `game.json` has
  no SHA1 for is read then too, as is one with the same name in the game an item goes
  into). `game.json` lists a file imported from now on by its size, with its CRC32 and SHA1
  only when they were read.
- **Console games.** Import's *Read* hashes a file only when it's as big as a ROM of an
  audit DAT (or as one with a header taken off: 16, 64, 128 or 512 bytes); a file as big as
  none is listed as one no system's DAT has without being read (a PS4 package, a Switch
  game with no DAT). Archives are listed as before (a ZIP's or 7z's recorded CRCs, D16).
  The import's plan reads nothing, except a game of several files named as its ROMs (a
  disc's tracks) and a file as big as another being imported (byte-identical copies come
  in once). *Add a game…* reads nothing before its preview; the scan after it hashes the
  files for the index, as before.
- **The copy.** A file with no hashes recorded is copied with its CRC32 worked out as it's
  read, then the copy is read back and checked against that and its size (one read of the
  original, not two); one with hashes is checked by its SHA1 (or CRC32). Neither works out
  an MD5, which only matching a DAT needs. A hardlink, or a move on the same drive, reads
  nothing, as before. This replaces reading an archive's members back (`check_archive_copy`)
  for a copy with no hashes.
- **Hashing.** A file of 16 MB or more has its MD5 and SHA1 worked out on threads of their
  own while it's read, CRC32 on the reading thread: about twice as fast on the cloud
  machine (230 to 430 MB/s), wherever files are hashed (a scan, Audit). `hash::read_hashed`
  and `hash::identity` (CRC32 and SHA1, no MD5) read about 450–500 MB/s there, bound by
  SHA1 on a processor without SHA instructions and far faster on one with them; CRC32 alone
  is several GB/s, so a copy's check goes as fast as the drive.

So a 50 GB zipped PC game is listed in seconds; imported onto the same drive (a hardlink)
it's read not at all, and copied to another drive it's read once, written, and read back.

- **Tests.** `hash`: a big file hashes the same on threads; `read_hashed` hands on every
  byte, with CRC32 alone or with SHA1, stops when asked and passes on a write's error.
  `organise`: a file with no hashes is checked by what was read as it was copied (a copy
  that isn't what's expected never takes its name; the same file there already is done, a
  different one never replaced). `pcgames`: nothing is read from an inbox with nothing like
  it in the library, `game.json` lists the imported files by size, a second read finds them
  all in the library (theirs read then), and a file the same size but different isn't.
  `subset`: a file as big as no ROM of the DATs isn't read.

### More from the sources for PC games (built 2026-10-21, D138)

Jerred, 2026-10-21 13:24: "Games that aren't listed on GOG or Steam currently have no way to
sync metadata. Mobygames, IGDB, others?" The comparison of sources (IGDB, MobyGames,
PCGamingWiki, LaunchBox, TheGamesDB, SteamGridDB, Wikidata, RAWG, Epic, itch.io) is in the
project's files (`metadata-sources/pc-metadata-sources.md`): Game Repo already asked
ScreenScraper, IGDB, TheGamesDB and LaunchBox about PC games, but behind Steam and GOG,
for Windows games only, by the exact title, and one game at a time. MobyGames stays
dropped (its API key hasn't been free since September 2024). Jerred, 13:41: the issue was
that ScreenScraper wasn't put first; fix those gaps, and let Identify search a source of
your choosing when a game doesn't match with the default search. No new source for now
(SteamGridDB for artwork and PCGamingWiki were offered).

**D138 PC games get more from the sources there are.**

- **ScreenScraper first.** The default order is ScreenScraper, Steam, GOG, IGDB,
  TheGamesDB, LaunchBox. An order saved in config.json before (`sources`) that is still
  the old default (Steam, GOG, ScreenScraper…, on or off as it was) is read with
  ScreenScraper first; one chosen in Settings › Sources since (`sources_rev` 1) or of its
  own is kept as it is.
- **DOS and Windows 3.x too.** ScreenScraper is searched for a PC game among its Windows
  (138), DOS (135) and Windows 3.x (136) games, each answer once; IGDB among PC (6) and DOS
  (13). LaunchBox already searched Windows, MS-DOS and Windows 3.X; TheGamesDB's PC has
  them.
- **Other titles.** A source's other titles for a game (ScreenScraper's names by region,
  IGDB's alternative names, LaunchBox's alternate names) are kept with its answer (`also`),
  and an import's search, or Find details…, takes a game whose title is the same as any of
  them, the year agreeing as before.
- **Find details…** (PC games' ⋯ menu) asks the sources, as an import's search does, about
  every PC game matched to no source yet; one found takes that source's details and artwork
  (its title stays its own), and the rest are listed with Identify…. A game said to be no
  source's (None of these, or No match on an import's list) is marked `unmatched` in its
  `game.json` and left alone; Identify takes the mark off.
- **Identify… asks one source.** Beside the year, *Every source* (in order, as before) or
  one source; one chosen is asked even when it's off in Settings, and one not set up is
  shown but can't be chosen.

### In-app updates (built 2026-10-21, D134–D137)

Jerred asked (2026-10-21) whether Game Repo and Game Repo Go could update themselves, and
whether that would still work with the repository made private. His choice: the
repository stays public for now, built so that moving to a private code repository with a
public one for releases only ("option B") is an easy change. D134–D137 are Claude's
defaults, followed unless he says otherwise. Game Repo Go on Android is part 2.

**D134 What updates, and when.** Game Repo (Windows), Game Repo Server installed on its
own (Windows) and Game Repo Go (Windows, and the Steam Deck and Linux as an AppImage)
update themselves with Tauri's updater (tauri-plugin-updater, `desktop/update`).
- **When.** A few seconds after it starts, unless *Check for updates when … starts* is
  off (on by default, kept in `updates.json` in the program's config folder), and when
  asked: Game Repo's About and Settings › *Updates*, the server's window and its tray
  menu's *Check for updates…*, and Game Repo Go's Settings › *About and updates*.
- **Found.** The panel says *Game Repo 0.5.42 is out*, with what's new in each version
  after this one (the release notes of those versions). Game Repo's status bar says so too
  and opens Settings › Updates; Game Repo Go shows a notice that opens Settings; the
  server's tray item becomes *Update to 0.5.42…*.
- **Installed only when asked.** Nothing installs until *Update and restart*. It
  downloads with its progress shown, checks the download's signature against the public
  key the program was built with (D135), and then: on Windows runs the installer
  passively (a progress window, no questions) and opens the program again; as an AppImage
  replaces the AppImage and starts it again. Before installing, Game Repo stops the Game
  Repo Server it started, the server stops serving, and Game Repo Go stops its downloads,
  as when each quits.
- **A copy that can't update itself says why** and offers only the releases page: one
  built without the key; one not put there by its installer (no `uninstall.exe` beside it
  on Windows, not an AppImage on Linux, a `.deb` included); and the Game Repo Server that
  sits beside Game Repo, which updates with Game Repo (D137). On Android, Game Repo Go
  hands the update to Android's installer (D139).

**D135 The signing key.** The programs install only an update signed with the key whose
public half they were built with (minisign's Ed25519, as Tauri signs).
- **Made once, on Jerred's PC.** `tools/updater_key.cmd` (double-click) asks Game Repo
  0.5.41 or later to make it (`game-repo.exe --make-update-key <folder>`, a random password
  of 32 letters and digits) in Documents\Game Repo update key\, with a README on keeping it
  safe, and adds the three repository secrets: with GitHub CLI if it's signed in,
  otherwise by opening GitHub's page for each with its value copied. Run again, it uses
  the key it made; it never makes a second. The private key never passes through a chat,
  the repository or the project's files.
- **Secrets.** `UPDATER_PRIVATE_KEY` and `UPDATER_KEY_PASSWORD` sign; `UPDATER_PUBKEY` is
  built into the programs (`tools/update_files.py --build-config` writes the Tauri config
  that has the builds sign their installers and carry the key). With no key in the
  secrets the programs are built as before, without updates, and a release has no update
  files (a warning says so).
- **Getting started takes two releases.** The release that brings updates (0.5.41) has
  the key maker but no key. Once the secrets are added, the next release is signed and
  built with the key: installed by hand once, as now, every release after it is offered
  by the programs themselves. Jerred added the secrets on 2026-10-21 (after 0.5.43 was
  out); each build now checks its signatures against the public key as it makes them, so
  a key that doesn't match fails the pull request rather than the release.
- **If the key is lost**, a new one can be made, but copies built with the old one won't
  take a release signed with the new one: install that release by hand once on each
  computer and device.

**D136 Where releases are, in one setting.** Where releases are published and where the
programs look for updates come from one place: the repository variable `RELEASES_REPO`
(`owner/name`), else this repository. CI builds it into the programs
(`GAMEREPO_RELEASES`, `gamerepo_wire::RELEASES`) and publishes there.
- **Each release** carries `latest-game-repo.json`, `latest-game-repo-server.json` and
  `latest-game-repo-go.json` (`tools/update_files.py`): the version, what's new (CHANGELOG's
  Unreleased section as this version, and up to 20 releases before it), and each system's
  installer address and signature. Each signature is checked against the public key, in
  Python with nothing installed, before anything is published, and after publishing each
  address is checked against the release's assets. The programs read
  `https://github.com/<releases>/releases/latest/download/latest-<program>.json`.
- **Option B** (a private code repository, releases in a public one), with nothing in
  the code changed:
  1. Make the public repository, with a README (a release needs a commit to tag).
  2. Add the repository variable `RELEASES_REPO` naming it and the secret `RELEASES_TOKEN`
     (a fine-grained token with *Contents: read and write* on that repository only).
  3. Let the next release be published. It goes to both: there, and here while this
     repository is still public, so the copies installed now (built to look here) take
     it, and it is built to look there. The tag stays here, where the next version is
     counted.
  4. Once the computers and devices have taken it, make this repository private. From
     then on releases go only there.

**D137 Game Repo Server's updates.** The server Game Repo installs beside itself (D89)
updates with Game Repo, so its window says that and offers no button; Game Repo stops it
before installing and starts it again as before when it opens. The server installed on
its own (a NAS later, or another PC) checks and updates itself like the others, from its
window and its tray menu.

- **Tests.** `desktop/update`: a copy says why it can't update itself (no key, another
  system, not installed), the setting is on until turned off, a key it makes signs what
  the updater accepts (checked with minisign-verify), the update file's address.
  `tests/update_files.py`: Ed25519 against RFC 8032's vector; a release's update files
  (names as GitHub keeps them, the signature, what's new); an installer changed after
  signing, one signed with another key, for another version or as another file, one
  without a signature and a trusted comment changed are each refused with nothing
  written. `tests/updater_key.py` (Windows CI, with the Game Repo just built): the helper
  makes the key and its password, the Tauri CLI signs with it and the signature checks for
  its version, a changed installer is refused, run again it keeps the key, a key without
  its password is refused. The page tests drive each panel with the CLI's stand-in for
  the updater (`/test/update`): the check as it starts, About, the status bar, Settings ›
  Updates with its tick, Update and restart, a copy that can't, the server's window, and
  Game Repo Go's Settings and its notice.

### Game Repo Go's updates on Android (built 2026-10-21, D139)

Part 2 of Jerred's ask for updates (D134–D137). D139 is Claude's default, followed unless
he says otherwise.

**D139 On Android, Android's installer.** Tauri's updater has no Android side, so Game
Repo Go does the same with Android's own pieces: the same panel, setting and notice as on
Windows and the Steam Deck (D134).
- **The check.** As D134: a few seconds after it starts unless Settings says not to, and
  Settings › About and updates › *Check for updates*. Its update file,
  `latest-game-repo-go.json`, has an `android-aarch64` entry: the release's APK and its
  signature. A release without a published APK has none, and the panel says the new
  version isn't out for this device.
- **Download and install.** The button says *Download and install*. Game Repo Go
  downloads the APK into its cache with the progress shown and checks it against the
  update key's public half it was built with and the version it was signed as (the
  updater's check, in `gamerepo_device::update`); one that doesn't match is deleted and
  never reaches Android. Then Android's package installer asks (the first time, it asks
  to allow Game Repo Go to install apps), checks the APK is signed with the same Android
  key as the copy installed (`tools/android_signing_key.cmd`), and replaces Game Repo Go,
  which is then opened again by hand. Backed out of, the panel says the update wasn't
  installed; refused because the copy installed was signed with another key, it says to
  install it from the releases page.
- **Two signatures.** The APK carries Android's (checked by Android) and the update
  key's (checked by Game Repo Go first), so only an APK CI built and signed is offered.
- **Getting started.** As D135: the first release built with the update key is installed
  by hand once; every one after it is offered in the app. A copy built without the key
  says so and links to the releases page.
- **Where.** `desktop/device/src/update.rs` (the update file, the signature check with
  minisign-verify), `desktop/client/src/android_updates.rs` (the commands, the setting, the
  check as it starts), `Updates.kt` in the Kotlin plugin (Android's HTTPS for the file and
  the APK, the PackageInstaller session and its answer) and the `REQUEST_INSTALL_PACKAGES`
  permission. CI signs the published APK with the update key (`signatures-android`), and
  `tools/update_files.py` puts it in Go's update file when it's there.
- **Tests.** `gamerepo-device`: the update file names this device's APK; an APK changed,
  signed with another key or as another version is refused. `tests/update_files.py`: the
  APK in Go's update file with its address, refused without its signature, left out when
  there's no APK. On the emulator, `tests/client_android.py --update` (the debug build made
  with a test key and looking at the test's update file): the check as it starts, *Check
  for updates* finds 9.9.9, an APK changed after signing is refused, the right one brings
  Android's installer to the front, and backed out of, the page says it wasn't installed.

### Jerred's list of 2026-10-22: a folder imported into a collection, fixes, and C, D and F (D140–D149)

Jerred, 2026-10-22: he wants to import a folder of games and make a collection of them,
where some are in the library already, some aren't, and some no DAT knows. Collections ›
*From folders* only matches files to games the DATs know, so the rest would be missing.
His answer: *Import into a collection* on the Import page, which brings in what's new and
sends unknown files through Audit's *Unknown* tab (D123) to the custom DAT; *From folders*
stays as it is, a read-only match. He agreed to Claude's shape for it (below) and queued,
from the roadmap's options, C (magazines' text), D (videos) and F (smaller fixes), with
five fixes of his own. D140–D149 are Claude's defaults, followed unless he says otherwise.
Built in this order, each a pull request: D140–D143 (the import into a collection and the
fixes), the wording (D144), C (D145), D (D146), F (D147–D149).

**D140 Import into a collection.** Import › *Games into the library* gets one more choice
under its games: *Also put these games in a collection*, either *A new collection* (a
name, the folder's by default) or one there is, which gets a new group named after the
folder (D75). What goes in is every game the import's folders hold that a DAT knows, ticked
in the import's list: those the library has already (they aren't imported again) and those
the import brings in. The collection or group is kept as From folders keeps one, as DATs of
its own, one per system, with `made_from` `{kind: "import", paths}` (D49), so *Read again*
works on it as on any other, with its history (D67).
- **Files no DAT knows wait for it.** The import's unknown files given a system (not those
  left out) go to Audit's *Unknown* tab as now, and the collection keeps them in its
  `waiting` list (each file's SHA1, size and name). When one is added to the custom DAT
  (as a variant or a game of its own, D123), or a DAT imported later knows it, its game
  joins the collection's DAT for its system, as a step of its history; a file taken off
  *Unknown* without being added (*Leave it*) leaves the list. The collection's page says
  "N files are waiting on Audit › Unknown" with a link, and its games list shows them as
  waiting.
- **On the page** it's one line under the import's games ("Also put these games in a
  collection: [No ▾]"), with the name under it when *A new collection* is chosen.
- **From folders matches every DAT of a system.** Collections › *From folders* (and *From
  a DAT*) match against the same DATs as the Library: the main DAT, the ones ticked
  *Include in Audit* (D118) and the custom DAT (D119), so a variant already added isn't
  called unknown. It stays a read-only match; a game the library doesn't have is still
  shown with the link to the import.

**D141 Empty collections.** *New collection* gets a fourth way, *Empty*: a name, and no
games (rules *Only the games added by hand*). Games are added later with *Add to a
collection…* in the Library or on a game's page, or by changing its rules. An empty
collection's page says how, with a button to the Library.

**D142 Two fixes.**
- *Audit with it too* (D118) becomes *Include in Audit*.
- ScreenScraper's *Threads at once* is filled in from the account: each time the account
  is read (Settings › Sources › *Check*, or a scrape starting) its `maxthreads` is kept
  (`threads_allowed`), and the field shows it, marked *as your account allows*. A number
  typed in is kept as the user's own (at most the account's); emptied, it goes back to
  the account's.

**D143 The taskbar's icon.** The programs carry the new icons (checked in 0.5.44's
installer: `game-repo.exe`'s icon is the folder pad), but Windows keeps the icons of
shortcuts and pinned programs in a cache, so a taskbar pin or Start menu shortcut made
before 0.5.38 can go on showing the old one. Each installer now asks Windows to refresh its
icons after installing (`SHChangeNotify` with `SHCNE_ASSOCCHANGED`, and `ie4uinit.exe
-show`, not waited for), and the installers themselves show the program's icon in place of
NSIS's. CI runs Game Repo Go's installer and its uninstaller silently to check it.

**D144 A review of the wording.** Every page, dialog, message and the Help page, read for
plain, short wording and one word for one thing (the glossary in Help is the list: a
*system*, a *source*, *the library*, *audited games*, *variants*, *unknown files* and so on,
each used one way). The changes are one pull request with the glossary as
`docs/wording.md`, which later work follows; what's changed is listed in its notes.

**D145 C: magazines' text, and the games each issue covers.** Each issue's text is read
page by page and kept beside it (`Magazines/<Title>/.text/<file>.json`, the pages' text),
so search finds it and the viewer can highlight it.
- **Text.** A PDF's own text where it has some; otherwise (a scanned PDF, a CBZ or a CBR)
  its pages are read with Windows' own OCR (Windows.Media.Ocr, in the languages Windows has
  installed, nothing to install); Tesseract is used instead when it's in `tools/`, on PATH
  or set in Settings › Tools (D14). Reading a magazine's issues is a job with progress and
  Stop, done once per file (by its size and time), started from the magazine's page or
  Settings.
- **Games.** Each page's text is matched against the titles of the library's games (and
  their systems' DATs, so a game not owned is found too): whole titles, with D120's name
  comparison. An issue's page lists the games found, with the pages they're on, ticked
  when sure; the ticks are kept in `magazine.json` and can be changed (and games added by
  hand). A game's page lists the issues that cover it, opened at the page.
- **As built (2026-10-22, `magtext.rs`).** A PDF page with fewer than 20 letters and
  digits of its own is read as a picture: Windows draws it from the PDF itself
  (Windows.Data.Pdf, in the same Windows PowerShell 5.1 script as the recognition,
  `ocr.ps1`), while Tesseract is given the page's largest picture (a JPEG as it is, 8-bit
  grey or colour pixels as a PNG; other kinds stay unread, with a note). Pages left unread
  for want of a reader are read again once there is one. A title is *sure* (ticked) when it
  has two words or more that aren't small everyday words or numbers and 8 letters or more
  (6 for a game you have); shorter titles are found, not ticked, only for games you have;
  the longest title at each place in the text wins. A title several systems have gives the
  ones you have, else the first. A tick changed or a game added by hand stays when the
  issue is read again. The viewer's *Text* shows the page's text with the words searched
  for (or the game's title) marked; the PDF itself isn't marked. Started from the
  Magazines page (*Read their text*, and every magazine's in its menu) or Settings › Tools.

**D146 D: videos.** Videos get a section of their own, like magazines: *Videos* in the
sidebar, kept in the library as `Videos/<Kind>/<Title>.<ext>` (kind *Walkthrough*,
*Review*, *Retrospective* or *Other*), with `videos.json` holding each one's title, kind,
date, length, source and the games it's about. *Import videos…* reads folders (MP4, M4V,
MOV, WebM, MKV, AVI), guesses the games from the file name (D120's comparison), and brings
them in as an Organise change with Undo. A video can also be a web link (YouTube and the
like, opened in the browser). The Videos page lists them with filters by kind, game and
system; a game's page lists its videos; the player is the one game pages use now
(`web/ui/video.js`). Exports and devices don't take videos for now.

- **As built (2026-10-22, `videos.rs`, `web/ui/videos.js`).** The kinds' folders are
  plural: `Videos/Walkthroughs/`, `Reviews/`, `Retrospectives/`, `Other/`. A name's kind
  comes from its words (*longplay*, *playthrough*, *let's play*, *speedrun* are
  walkthroughs; *history of*, *documentary*, *making of* retrospectives; *review*, *AVGN*
  reviews), else from a folder named for a kind; its date from a full date in it
  (2019-04-12, 2019-04, or yt-dlp's 20190412; a bare year is taken as the game's, not the
  video's); a yt-dlp name's `[id]` gives its source (YouTube) and its address. The games
  are found in the title by D145's title finder (D120's comparison of words, across the
  library's games and their DATs), as a video's name holds more than the title. The
  length is read from the file's header (MP4, M4V and MOV's `mvhd`, Matroska and WebM's
  `Info`, AVI's `avih`, or OpenDML's `dmlh`), nothing else read. A video imported again
  is known by its *print* (its size and first and last megabyte, hashed) rather than a
  full hash, as videos are large. A link's source is named from its address (YouTube,
  Vimeo, Twitch, the Internet Archive, else the site). A file plays on the Videos page
  (`#/videos/<id>`); Remove… sets a file aside as an Organise change with Undo, and takes
  a link off the list at once. A video's file keeps its name and folder when its title or
  kind changes.

**D147 F: shorter dialogs** (review finding 5). A dialog says what it does in one line;
the rest goes behind *More about this* or into Help. Organise, bring-in, the PC import,
Scrape and the export dialogs first, then the rest in the same pass.

- **As built (2026-10-22, `More` in `web/ui/dialogs.js`).** *More about this* is a folded
  `<details>` at the foot of a dialog (or under the line it adds to). Organise…'s and
  Convert…'s previews say in one line that every file is checked and the change can be
  undone; Organise… keeps its TorrentZip and disc-image notes and the naming under More.
  The imports' previews (games, PC games, documents, magazines, videos, BIOS files) say
  where each goes and whether the files stay or move, with the folder names and the
  manifests under More. Export's preview and choices, Save as DATs, a collection's
  review, a new group, Scrape…'s note on how the sources are asked, Identify's, Add to
  Steam's, Audit's DATs, Make a DAT, and Import into a collection's waiting files do the
  same. An ask dialog (Get starter DATs?) shows its first paragraph and folds the rest.
  Warnings (not enough space, Steam running, no source ready) stay in sight.

**D148 F: two computers, one library** (M9). A change (an Organise plan, an import, a
custom DAT's change) takes a lock file in `_library/journal/` naming the computer and when
it started, refreshed while it runs. Another computer that finds a fresh lock says "Game
Repo on <computer> is changing this library" and waits or lets the person stop; a lock
not refreshed for ten minutes is old and taken over. Undo and finishing a change the other
computer left work as now once the lock is free.

- **As built (2026-10-22, `lock.rs`).** The lock is `_library/journal/change.lock`, JSON
  naming the computer, this run of the app, what it's doing, the Organise change's id,
  when it started and when it was last refreshed (every minute, by a thread of its own).
  It's fresh when either the time it says or the file's own time is under ten minutes
  old, as two computers' clocks may not agree. Every Organise change and Undo waits for
  it (the progress says "waiting: Game Repo on X is changing this library (…)", and Stop
  ends the wait); importing DATs and a custom DAT's changes, being quick, say who has it
  and to try again. A change within a change (an import's Organise step) is let through.
  History shows the other computer's change as running, with its computer's name.

**D149 F: very large DATs** (M15). DAT files are read as they're parsed (from a
`BufReader`, a zip's member as a stream) instead of whole into memory, with progress and
Stop, so a 300 MB MAME listxml takes a fraction of the memory it does now.

- **As built (2026-10-22, `dat.rs`).** `parse_file` reads a DAT through a `BufReader`, and
  a ZIP's DATs member by member as a stream, each copied to `_library/dats/` as it's read
  and renamed into place once it's parsed, so no DAT is held whole in memory. The import
  says how far through the file it is (each megabyte) and Stop ends it. A 120 MB
  synthetic listxml took 218 MB at most, from 328 MB; what's left is the parsed games
  themselves and SQLite's cache.

### Jerred's list of 2026-10-22, second part: the Library's place, Previous and Next, Videos, Magazines and Documents laid out as the Library (D150–D156)

Jerred, 2026-10-22: the Library should keep its settings and filters when he goes to
another page and back; a game's page should have Next and Previous through the Library or
collection he opened it from; Videos and Magazines should be viewed and organised as the
Library is (grid, list and table, filters in the ribbon on the side, groups, series and
creators); Documents the same but simpler, as they mostly go with a game; and a
collection's *Leave out* should say *Remove from collection*. D150–D156 are Claude's
defaults, followed unless he says otherwise. One pull request.

**D150 The Library keeps its place.** The Library's address is its query (search,
filters, sort, group); its view and cover size are kept already. The last address is
remembered for each library (prefs `gr-library-last`, with the library's id), so the
menu's *Library* (and a game page's Back when there's no history) goes back to it, after
another page or a restart. An address with its own query (a system's bar on Home, a
collection's *Show in the Library*) is shown as it is; *Clear* empties it. Coming back from
a game's page, the game last shown is picked and scrolled to.

**D151 Previous and Next on a game's page.** They were there only when a game was opened by
a double-click, Enter or the menu, as two small arrows. Now the panel's *Open* keeps the
list too, and the buttons say *‹ Previous* and *Next ›*, with "3 of 120 in the Library" (or
"in Best Of", a collection's name) between them. ← and → (and Page Up and Page Down) step
through the list as before; Back goes to the list.

**D152 The shelf: Videos and Magazines laid out as the Library.** One layout of the
Library's own parts (`web/ui/shelf.js`) for things the page holds all of at once: the
filters on the left, each value with how many it has, as the Library's (with the filters in
use as chips over the list, each with ×); a search; *Grid*, *List* and *Table*; *Sort*
and reverse; *Group by*, each group a heading with its count; a panel on the right for the
one picked (its details, changed there) or the several picked (what can be done to all of
them); a click picks one, Ctrl and Shift more, Ctrl+A all those shown, Esc none; a
right-click opens the same actions; Enter opens one. Each page's filters, search, view,
sort and group are kept (prefs `gr-shelf-<page>`), so they stay when you come back (D150).
The magazines' ribbon beside the menu is replaced by the filters (*Magazine*), as the
Library's systems are filters.

**D153 Videos.** Each video gets a *series* (a show, a let's play in parts) and *tags*
(labels of your own, several to a video: "Favourites", "To watch"; *tag* rather than
*group*, which is a collection's part); its *source* is shown as *Creator* (a channel, a
site). Filters: Kind, Series, Creator, Tag, System, Game, Year (from its date), and Is (a
file, a link, no game yet). Group by: Kind, Series, Creator, Tag, System, Year. Sort: Title, Date, Length, Added. A tile shows the picture chosen for
it (*Choose a picture…*, kept in `Videos/pictures/`), else its first game's cover, else its
kind on a colour. The panel has its details and games as the page had, *Watch* and *Remove…*;
with several picked: *Set the series…*, *Set the creator…*, *Set the kind*, *Add a tag…*,
*Remove a tag*, *Add a game…* and *Remove…* (the files in one change, with Undo). A
file plays above the list (`#/videos/<id>`), as now.

**D154 Magazines.** Every issue is a tile (its cover), across the magazines. Filters:
Magazine, Publisher, Tag, Year, System (of the games ticked in it), Text (read, not
read) and Has (games, a cover of your own). Group by: Magazine (the first time), Publisher,
Tag, Year, Decade. Sort: Magazine and number, Date, Added, Size. *Missing issues too* (in
the filters, as the Library's *Every game in the DATs*) shows the issues the lists name and
you haven't, as faded tiles. A magazine's heading has its menu: *Rename…*, *Publisher…*,
*Read its text*, *Save a list of what's missing*, *Show its folder*. The panel has the
issue's cover, number, date, games, tags and *Read*; with several picked: *Move to
another magazine…* (the files moved into its folder and renamed for it, their text and
covers with them, as a change with the preview and Undo), *Add a tag…* and *Remove a
tag*. The lists the issues are checked against are under ⋯ › *Lists…*.
`#/magazines/<title>` (a link from a game's page) shows that magazine's issues.

**D155 Documents, kept simpler.** The same layout without what documents don't need: no
table, one document picked at a time, its viewer in the panel as now. Filters: Kind,
System, Game (with a box to find one), From (yours, a source) and Text (read, not read
yet), with their counts. Group by: Game (the first time), Kind, System. Sort: Title, Game,
Kind, Size; a search lists the best matches first in each group. *List* is as now, with
the found words; *Grid* shows each document's first page (a picture, a PDF's or a comic's
first page, else its game's cover, else its kind). A document's game links to its page. The
core lists them a hundred at a time as now (`docs_list` gains the filters as lists, the
sort and group, and the counts).

**D156 Remove from collection.** A collection's *Leave out* is *Remove from collection*
on its right-click menu, its bar and a game's page, and the games so removed are
*Removed by hand*; *Put back* stays. The rules' flags list is *Remove from it*: Betas,
Demos and the rest. The core's words (`leave_out`) stay.

**As built (2026-10-22).** `web/ui/shelf.js` is the shelf: the page gives its items and
`fields` (each a filter with its counts under the other filters, and a way to group; one can
be `hidden`, only to group by, as the magazines' Decade), its sorts, tile, line and table, its
actions on what's picked and its panel; an item with several values (a video's tags, its
games) is in each of their groups. Videos and Magazines read every item at once and do the
rest in the page; Documents asks the core (`docs::query`, a hundred at a time, with each
filter's counts and the groups' counts) and draws the same filters and groups itself. The
magazines' side ribbon is gone (the Magazine filter does it); their lists moved to ⋯ ›
*Lists…*. A picture or an issue's text moves with an issue moved to another magazine
(`magazines::move_plan`, one change with Undo). A video's picture is copied to
`Videos/pictures/<id>.<ext>` and set aside with it when it's removed. Previous and Next keep
the list's name in `opened.name`; the Library's address is kept in `gr-library-last` with the
library's id, so another library starts on its own.

### The backlog (D157–D159)

Jerred, 2026-10-22: a backlog under Collections, the same as a collection with features of
its own: a ranked list of games to play, whose ranks can be changed; beside it a list of
completed games; a game marked *completed* moves from the backlog to that list; a game can
be marked *in progress*, and is then highlighted. D157–D159 are Claude's defaults, followed
unless he says otherwise. One pull request.

**D157 One backlog to a library, under Collections.** *Backlog* is in the menu under
*Collections* (as *PC games* is under the Library) and at the top of the collections'
ribbon, on both pages. It's a list of its own rather than a collection with a flag: a
collection is worked out from the DATs, so it can't hold a PC game, and a backlog should. It
holds any game the Library shows, by its key (`<system>/<DAT name>`, `pc/<id>`), with its
title and system kept too, so a game that leaves the Library is still named. It's kept in
the library with the collections, as `_library/backlog.json` (to play in order, then
completed, the newest first; when each was added, started and completed), so it goes where
the library goes. Exports and devices don't take it: a backlog is a list for you, not a set
of files.

**D158 Two lists side by side, ranked by dragging.** *To play* on the left, numbered, the
first the one to play next; *Completed* on the right, the newest first, each with the date
it was completed. A game (or the games picked with it) is dragged to its place; dragged to
Completed it's completed; dragged back from Completed it's put where it's dropped. Its menu
(a right-click, or the bar with games picked) has *Move to the top*, *Move up*, *Move down*,
*Move to the bottom* and *Move to place…*, and Alt+↑ and Alt+↓ move it too. Games are added
from the Library (*Add to the backlog*, with any number picked), from a game's page, and with
*Add games…* on the page (found by title, yours or every game in the DATs, at the bottom or
the top). Every change has Undo (the toast's, and Ctrl+Z). A game opened from either list has
Previous and Next through that list.

**D159 In progress and Completed.** *In progress* marks a game in To play (as many as you
like) and highlights it: the skin's accent along its edge, a tint, and an *In progress*
label; the bar counts them, and the date it was started is kept. *Completed* moves it to the
top of Completed with today's date (its start kept). *Back to the backlog* puts a completed
game at the bottom of To play, to play again. A game's page has a *Backlog* section: its
place ("3 of 12 to play"), In progress, Completed, Remove from the backlog, or Add to the
backlog.

**As built (2026-10-22).** `desktop/core/src/backlog.rs` keeps the list and makes each change
(`backlog_add`, `backlog_move`, `backlog_playing`, `backlog_complete`, `backlog_remove`); each
returns the backlog as the page shows it (each game with the Library's picture, title, system
and year, `browse::rows_of`) and as it was before, which `backlog_restore` puts back for Undo.
A move's place counts in the list without the games moved. `web/ui/backlog.js` is the page:
the drag is the pointer's own (not the browser's drag and drop, which the window takes for
files), with a line where the games would go. Previous and Next take a list of keys as well
as the Library's query (`opened.keys`).

### Updates and DLC by their names (D160–D164)

Jerred, 2026-10-23: how are updates and DLC handled for Switch and 3DS games? Some come as
files of their own, named as the base game with more at the end. He agreed they should be
matched to their game by name, and asked for a way to show them grouped with their game or
not. He also asked how a system is added: Switch, among others, wasn't there. It is built in
(with 3DS, Wii U, PS3, PS4, Vita and Xbox 360, D66), but a system shows only once it has a
DAT, and *Get starter DATs* had none for it. D160–D164 are Claude's defaults, followed unless
he says otherwise. One pull request.

**D160 An add-on told by the name files are given.** Besides No-Intro's tags and DATs (D66),
a name is an update with an `[UPD]` or `(Update 1.2)` tag, a DLC with `[DLC]` or `[Add-on]`,
and a title ID says what it is: sixteen hex digits in brackets, as Switch, 3DS and Wii U
files are often named. A Switch base game's ID ends in 000, its update's in 800, its DLC's
are the base's plus 1001 on; a 3DS or Wii U title's ID shares its last eight digits with the
base game's, the first eight saying base (00040000, 00050000), update (0004000E, 0005000E) or
DLC (0004008C, 0005000C). A version is read from `[v131072]` and `(Update 1.2)` as from
`(v1.2)`. The title ID isn't shown in the Library (it says nothing to a person).

**D161 Its game found by name.** In order: a link by hand; the game its custom DAT entry
names (D162); the base game with its title ID; the one with the same title and region; the
only one with the same title; else the game whose title is the longest its name starts with,
so "Alpha - Booster Pack [DLC]" is Alpha's (by region if several have that title, else none).
Titles are compared as their words, so "Alpha: Quest" and "Alpha - Quest" are one.

**D162 Files no DAT lists.** Audit › Unknown says a file whose name makes it an update, DLC or
patch is one, with the game its name says it belongs to ("an update of Tetris Worlds (USA)").
*Add* puts it in the system's custom DAT under its own name, with that game as its original,
as a variant is put there (D123); it's then an add-on of that game like any other (counted,
listed on its page, taken into collections and exports), not a variant, so it doesn't take
the game's details and pictures. For a system with no DAT at all, such as Switch, *Make a DAT
from a folder…* makes every file a game, and the updates and DLC among them are found by
their names the same way.

**D163 With their game, or games of their own.** The Library's filters have *Updates and DLC
with their game* (ticked, as before, with how many there are). Unticked, each update, DLC and
patch is a game of its own in the list, beside its game (its title starts with the game's),
with what it is ("Update v1.1", "DLC") on its tile, line or row, and its game's picture and
details unless it has its own. Its page says what it is and which game it belongs to, with
*Link to another game…*. The choice is in the address with the rest of the view (`apart=1`),
so the Library keeps it. A collection's rules, Game Repo Server and the counts on Home leave
add-ons out as before.

**D164 Starter DATs found where libretro keeps them.** *Get starter DATs* looks in the folder
of the system's kind first (No-Intro's for cartridges, Redump's for discs) and then the
other: libretro keeps 3DS's and Vita's with No-Intro's. Switch, Wii U and PS4 have none there,
so they still need a DAT imported or made from a folder.

**As built (2026-10-23).** `addons.rs` has `title_id`, `Bases` (a system's base games by
title ID, title and region, and title, with `find`) and `shown_name`; `links` reads a custom
DAT entry's `cloneof`. `variants::annotate` marks Unknown's files with `addon` and puts the
game first among `suggested`, and `variants::add` doesn't make an add-on take its game's
details. The Library's rows have `addon` and `base` (a migration, which also puts `addon` after `have`
in the sort indexes, so a page of games is still read from an index alone), filled by
`browse::rebuild_system` from `addons::links` (the add-on DATs' games too), and
`Query.addons_apart` shows them; the facets count them as `addons_apart`. `addon_link` makes
the system's rows again. `starter::get` tries both folders.

### Adding a system, PlayStation 5 and Redump's own DATs (D165–D167)

Jerred, 2026-10-23: PlayStation 3, 4 and 5 and Xbox 360 are missing; add them, with an *Add
system* option offering ways to make one, from a folder or by uploading a DAT; and add Redump
as a second source of DATs for the disc systems, downloaded from the app as libretro's are.
PS3, PS4 and Xbox 360 were built in (D66) but, like Switch, show only once they have a DAT;
PS5 wasn't. D165–D167 are Claude's defaults, followed unless he says otherwise. One pull
request.

**D165 PlayStation 5 built in.** `ps5`, audited only like PS4 (DAT *Sony - PlayStation 5*;
folders PS5, PlayStation 5; `.iso` and `.pkg`, shared with others, so a file is found by its
DAT or folder). ScreenScraper 284, IGDB 167, TheGamesDB 4980, LaunchBox *Sony Playstation 5*.
ES-DE has no PS5 system, so an export puts its games in a `ps5` folder.

**D166 Add a system….** On Home's Systems, Audit's ribbon (+) and ⋯ menu and its first page,
Import › DAT files, and Settings › Systems. Choose the system, the ones with no DAT yet first
(PS3, PS4, PS5, Xbox 360, Switch among them), those with one (to add another DAT) after, or *A
system Game Repo doesn't know…* (its name, folder name and what its games are on, with its DAT
names, folders and extensions folded under). Then where its DAT comes from:
- *Download its DAT*: libretro's copy (as *Get starter DATs*, though it has one already), or
  Redump's own for a disc system (D167). Only for the systems the app knows.
- *From a DAT file*: a `.dat`, `.xml` or `.zip`, imported for that system whatever its name
  says, and remembered so its next version is found.
- *From a folder of its games*: a folder already in the folders with games, or one added for
  this system; it's scanned and a DAT made of it (*Make a DAT from a folder*, named "My
  PlayStation 5 games" unless changed) and imported for it.
- *Nothing yet*, for a new system only: added as Settings › Systems added one before.
When its DAT is in, its Audit page opens. Settings › Systems' *Add a system…* is this dialog
too, at *A system Game Repo doesn't know…*; *Change…* keeps the form it had.

**D167 Redump's own DATs.** *Get Redump's DATs…* (Import › DAT files) downloads the DATs of the
disc systems ticked (those with a DAT are ticked at first) from redump.org, as its Downloads
page gives them (`/datfile/<system>/`, a ZIP), and imports them. Redump's change most days, so
each ticked is downloaded again; a version already imported is kept. One Redump gives only to
people signed in is said so, to download it there and import it. Their full DAT (every track
of each disc) is used before libretro's one-track copy, whatever the dates: libretro's copies
are dated `2026.10.07`, No-Intro's and Redump's are not, so of DATs with one name, theirs come
after libretro's when the newest is chosen (a version chosen by hand still wins). This also
makes a Redump or No-Intro DAT imported by hand win over libretro's copy, which the dates
alone didn't always. The DAT list says which is libretro's copy, and a disc system's Audit
page whose DAT is libretro's copy offers *Get Redump's own…*. The address is `redump_source`
in config.json on each computer (`http://redump.org/datfile/` unless set). Systems with
Redump's DATs: PlayStation 1–5 and Portable, Saturn, Sega CD, Dreamcast, PC Engine CD, Neo
Geo CD, 3DO, PC-FX, Jaguar CD, CD-i, GameCube, Wii, Wii U, Xbox and Xbox 360.

**As built (2026-10-23).** `platforms.rs` has `ps5` and `redump_slug` (and `platforms` says
`redump`); `redump.rs` downloads and imports (a ZIP's DATs read in memory, a page that isn't
a DAT refused); `dat::libretro_copy` and `update_current`'s order; `roots::locate` and the
`roots_locate` command find the folder with games a folder is in; `scan` takes `paths`;
`dat redump [<platform>...]` on the command line. The dialog is `web/ui/addsystem.js`.
redump.org couldn't be reached from the cloud session the change was made in, so its
addresses are as its Downloads page and other tools give them, not tried here.

### Set aside in History, PC games as a shelf, the Documents grid, a collection's systems (D168–D171)

Jerred, 2026-10-23: see what's in "Set aside" in History and delete particular files; PC
games laid out as the Library is, with filters for year, publisher and the rest and its
views (grid, list); Documents' grid view is still a vertical list and should be a grid; and
under a collection's name, its systems, to see just that system's games in it. D168–D171 are
Claude's defaults, followed unless he says otherwise. One pull request.

**D168 What's set aside, file by file.** History has two tabs: *Changes*, as it was, and *Set
aside*, every change still holding files, newest first, each file with its game, where it
was and its size. A change's own row has *Set aside* beside *Steps*, opening the same list
under it. Files are ticked (or *All*) and *Delete…* deletes them for good, after saying it
can't be undone; the rest stay. The journal notes what was deleted (`{"deleted": [...]}`),
and Undo of that change leaves the steps they came from as they are, saying so, and puts
the rest back. Only files the change set aside can be deleted this way. *Empty…* and *Empty
everything set aside…* stay for emptying a whole change or all of them.

**D169 PC games as a shelf.** The PC games page is laid out as Videos and Magazines are
(D152): filters down the left (Year, Genre, Developer, Publisher, Store, Players, Has, Program),
each value with how many it has, chips for those in use; Grid (covers), List or Table
(title, year, developer, publisher, genres, store, size), Sort (title, year, rating, size,
added) and its reverse, Group by (decade, year, genre, developer, publisher, store); Ctrl
and Shift pick more, a right click has the menu (Open its page, Identify…, Show in folder,
Remove from the library…), Enter or a double click opens its page. The panel on the right is
the one the page had (the program, unpacking, its folder and files). Import… and Add to
Steam… stay in the bar; the view, filters and the rest are kept (`gr-shelf-pcgames`).

**D170 Grids flow across.** In a shelf's grid (Documents, Videos, Magazines, PC games),
groups sit side by side when they're small: a game with one manual takes the room of its
tiles, not a row of its own, so grouped by game the documents are a grid, not a column. A
group with more tiles than fit a row takes the whole row, as before.

**D171 A collection's systems in the ribbon.** Under the collection shown, its systems are
listed with their game counts (when it has more than one), after its groups when it has
those (each list headed). A system shows just its games in the collection (the Games tab,
as the System choice above them does), and clicking it again, or the collection's name,
shows them all again.

**As built (2026-10-23).** `organise::aside_files`, `aside_all` and `delete_set_aside`, and
the `change_aside` and `change_aside_delete` commands; `undo` passes over a step whose
set-aside file was deleted. `AsideFiles` is in `web/ui/organise.js`, History's tabs in
`settings.js` (`HistorySection`, `SetAside`). `pcgames.js`' page is a `Shelf`. The grid's flow
is CSS (`.shelf-grids`, each section's `--n`). The ribbon's children take `head` and `active`,
and an item's `run` (`panels.js`).

### Updating every system's DATs (D172–D173)

Jerred, 2026-10-23: a feature in Settings to download the latest DATs from RetroArch
(libretro) and Redump for all systems, keeping previous versions as a selectable backup
unless deleted. D172–D173 are Claude's defaults, followed unless he says otherwise. One pull
request.

**D172 Update DATs….** Settings has a *DATs* section: how many systems have a DAT, when they
were last updated, *Update DATs…*, and the way to the list (Import › DAT files, which has
*Update DATs…* too). The dialog asks which systems (those with a DAT, the default, or every
system Game Repo knows, so those without get one) and from where (Redump, libretro or both,
both ticked). Redump's own DATs come first, for the disc systems it has; libretro's copies
(No-Intro's for the cartridge systems) for the rest, and for a disc system Redump gives none
for (one only for people signed in there). Arcade systems are left out: their DATs come with
MAME's and FBNeo's releases. A version already imported is kept as it is, so updating often
costs only the downloads. What came is said once: the systems with a new DAT, how many had
the newest already, those that keep a version chosen by hand, where libretro's copy came
instead of Redump's, and which neither has. The library keeps when (`dats_updated`).

**D173 Older versions are kept to go back to.** Every version stays in `_library/dats/<system>/`
until it's removed. The DAT list shows the version in use for each DAT, with its others
folded under it (*N older versions*), each with *Use this version* and *Remove…*, and
*Remove them…* for all but the one in use. A version chosen by hand is marked *Chosen* and
stays whatever comes later, with *Use the newest* beside it; choosing the newest (either way)
goes back to using each newer one as it comes.

**As built (2026-10-23).** `datupdate.rs` (`systems`, `update`, using `redump::get` then
`starter::get`), the `dats_update_info` and `dats_update` commands, and `dat_remove` taking
`ids`. `dat::newest` and `dat::list`'s `newest`, in the order `update_current` weighs them;
`use_version` drops the choice when given the newest. `UpdateDatsDialog` is in
`web/ui/addsystem.js`, `runUpdateDats` and `removeOlder` in `games.js`, Settings › DATs
(`DatUpdatesSection`) and the folded versions (`lineages`) in `settings.js`.

### Games on several discs as one (D174–D176)

Jerred, 2026-10-23: a game on several discs should be one item in the Library; adding it to a
collection takes every disc, and the same for updates and DLC. He agreed with how exports lay
them out (D94). For converting to CHD he chose one CHD per disc kept together with an `.m3u`
playlist of them (a CHD holds one disc, and chdman and the emulators work that way). D174–D176
are Claude's defaults for the rest, followed unless he says otherwise. One pull request.

**D174 One game in the Library.** A DAT's discs of one game (Redump's `(Disc 1)`, `(Disc 2)`…,
by `platforms::disc_of`, two or more of them) are one row: the first disc's, titled without
the disc, with a *2 discs* badge. It's had when any disc is, in part unless every disc is
whole; its size and updates are all its discs'; its details and picture are the first any
disc has. Its other discs are rows of their own that the Library never lists (`addon`
"disc", `base` the first disc's key), so a disc opened from Audit has a page that links its
game. The game's page lists the discs, had or missing, and every disc's files. One per title,
of the games you have, picks one had whole over one had in part. Convert from the Library or a
game's page converts every disc. Audit still lists each disc, as the DAT does.

**D175 Collections take every disc, and updates and DLC go with their game.** A game on
several discs is in a collection when any of its discs is, by the rules or added by hand; 1G1R
picks it by its first disc (of the games you have, one with every disc over one without); it's
left out and put back by its first disc, and counted once. *With their updates and DLC* (on
by default) already took the updates and DLC you have with each game, added by hand too;
adding an update or DLC now adds its game, and a collection lists them with their game when
the Library's *Updates and DLC with their game* is unticked. Exports are as they were (D94):
for ES-DE a game's discs here go in a `<name>.m3u/` folder with its playlist.

**D176 A CHD per disc, with a playlist.** Converting a game on several discs to CHD makes one
CHD per disc and, when two or more of its discs are CHDs in one folder after the change and
one of them is new, writes `<game>.m3u` beside them listing them in order, which RetroArch,
DuckStation and the other emulators open as one game and change discs from. Converted into a
folder with a folder per game, the discs share one folder named for the game. A playlist that's
there already is left as it is, Undo takes a new one away, and a playlist is never listed as
a file no DAT knows.

**As built (2026-10-23).** `browse::disc_sets` folds a DAT pass's discs (the `discs` column,
migration `disc_sets`), `where_of` hides `addon = 'disc'` always, `game` gives `set` (its
discs) and `disc_of`. `collection::set_of` (with `export::disc_sets`) in `group_systems`,
`Game.set`, `Worked::discs_of` for `leave_out`, `counted` for the summary, `candidates`
offering a game once; `export::only_these` keeps a game's discs; `browse::collection_keys`
adds the updates and DLC. `convert::plan` widens the games picked to their discs and
`playlists` writes the `.m3u` as a `text` step; `audit::UNMATCHED` leaves `.m3u` out. The
page: the badge in `browse.js`, `discsLine`, the Discs section and `inKey` in `gamepage.js`.

### The October 2026 review's fixes, convert on import and tool downloads (D177–D178)

The review of v0.5.52 (2026-10-24, "UI/UX review and bug hunt": no Critical or High
findings, six Medium, nine Low, a table of UI observations and ranked feature ideas) was
followed by Jerred's ask the same day: fix the findings and the UI improvements, build one
of the features, *convert on import*, with them, and add a download button for the tools
Game Repo needs. Asked whether the app should download the tools itself, revising D14, he
chose *Download and verify (Tesseract: page)*.

**D177 Convert on import.** Settings › Preferred formats gets *Convert games to these
formats as they're imported* (library.json `convert_on_import`, off until ticked, read by
the app as `library.convert_on_import`). Import › From a folder…'s preview ticks *Then
convert them to their systems' preferred format* as the setting says, and the tick can be
changed for one import; it's offered only when the import brings in games a DAT knows
(files no DAT knows are left as they are). The import's change runs and its games are
scanned as before; then each DAT's games brought in (`Plan.brought`: game name and DAT id,
recorded by `subset::bring_plan`) are planned and run through `convert::plan` in place with
the system's preferred format (`convert::after_import`), one change per DAT, so History
lists and undoes each on its own; the message says what was converted, and its Undo puts
the conversions back first, then the import. A conversion that can't be planned (RVZ without
dolphin-tool, a system audited only, a game with only some of its files) is reported in the
message, not an error: the games are in the library either way. Games already in the
format count as in place and make no change.

**D178 Tools downloaded by the app (revises D14).** *Get it…* in Settings › Tools downloads
one pinned release per tool (`tools::DOWNLOADS`): dolphin-tool from Dolphin 2609a's Windows
build (x64 and ARM64, dl.dolphin-emu.org) and innoextract 1.9 from its GitHub release
(Windows, 520,705 bytes). The download goes to the app's `tools/` folder as a job with
progress by bytes, and is checked before anything is kept: the address is fixed in the
code, the archive's size must match where it's known, its SHA-256 must match once one is
pinned, the archive must open and hold the program (DLLs beside it come too), and the
program must run (its version is shown when it says one); otherwise nothing is kept. The SHA-256 of what was
downloaded is shown in Settings and kept in `tools/<tool>.json`, so a release can pin it:
the Windows page test downloads both for real and prints them, and from its first run the
x64 Dolphin archive's and innoextract's are pinned (the ARM64 Dolphin archive's isn't yet,
as no ARM64 runner has fetched it). Dolphin's `DolphinTool.exe` needs the Qt6 DLLs beside
it in the archive, which come with it. A path set by hand for the tool is cleared, so the downloaded one is used. Tesseract
has an installer of its own, so its button opens the download page (UB Mannheim's build on
Windows); on Linux, where the package manager has all three, every button opens the page
and the app downloads nothing. BIOS files are still never downloaded.

**As built (2026-10-24).** The review's fixes: M1 container queries on the command bar
(views' words go at 1150 px of bar, Group's at 900, the bar wraps at 760); M2 `Dialog`'s
`working` prop, set by `ConfirmDialog` while its work runs; M3 `undoable`'s `confirm`
question, asked by Ctrl+Z (not the message's own Undo button, a deliberate click) for a
change of more than ten steps, a move or a conversion; M4 `Shelf` draws 200 items and *Show more* / *Show all*; M5 undoing a move whose
source holds another file reports the step kept; M6 Audit subscribes to `scanning`. L1
Collections asks for a remembered collection only once the list has it; L2 About's DONE and
NEXT; L3 72 px under the Library's last row; L4 Videos' button in a row; L5 folder paths
clamp to two lines; L6 preferences flushed on `pagehide` and when hidden; L7 `api::lock`
takes a poisoned lock's guard; L8 the auto-scan poll stretches from 2 s to 15 s while
nothing happens; L9 History's badges share a width. Home's Next shows six and *and N more*;
a game's detail label gets a pencil on hover; PC tiles without a cover show the title's first
letter; the backlog's Completed column narrows while empty; Layouts' lead is one line. Left
as they were: the Settings index already follows the section in view; Documents' *Its page*
already sits by the group's name; Metadata opening on the system with most to scrape waits
for counts the summary doesn't carry yet.

### Setting up Tailscale on the Steam Deck (D179)

Jerred chose Tailscale for reaching the library away from home in 9d, with the Unraid server
as its way into the home network (Cloudflare Tunnel was turned down). On 2026-10-24 he agreed
that Game Repo Go on the Steam Deck should set Tailscale up itself ("yes go ahead"), as Claude
suggested in the project chat. On 2026-10-25 he asked for it to be built now, with the script
in the app: "Can you incorporate the script into the app and update if necessary". The
community `deck-tailscale` script ("Tailscale on the Steam Deck") has no licence, so it can't
be copied into Game Repo, which is MIT; Go has an installer of its own instead, which does the
same job in its own way and is kept up to date in Game Repo. The details are Claude's
defaults, followed unless he says otherwise.

**D179 *Set up Tailscale* in Game Repo Go on the Deck** (revised 2026-10-25: built into Go, not
fetched). Go's Settings on the Steam Deck gets a *Tailscale* section with *Set up Tailscale*.
SteamOS has no Tailscale package of its own and replaces its system files with every update,
so Go's installer puts Tailscale where SteamOS's updates leave it.
- **Built into Go.** The installer (`desktop/device/tailscale/setup.sh`, MIT) is part of Game
  Repo Go, written out and run when the button is pressed; nothing of it is fetched, so a newer
  installer reaches the Deck with Go's own updates (D134).
- **What it installs.** The newest stable Tailscale, downloaded from Tailscale's own server
  and checked against the SHA-256 Tailscale publishes beside it (a mismatch installs nothing).
  Its programs go in `/opt/tailscale`, Tailscale's own service in `/etc/systemd/system`,
  pointed at them, and those files are listed in `/etc/atomic-update.conf.d`, which SteamOS
  keeps through an update. An older install as a system extension is taken away first.
  Pressed again, it puts the newest Tailscale over the one there, keeping its settings and
  sign-in.
- **A password first.** The install needs administrator rights (`sudo`), and a Deck has no
  password until one is set with `passwd`. When `passwd -S` says there's none, Settings says
  so, and the set-up asks for one first, saying why.
- **In a terminal window.** The set-up runs in Konsole, where the user types the password and
  sees every step; Go never sees the password or keeps it. Settings says beforehand what the
  window will ask for. Konsole is a Desktop Mode window, so in Game Mode the button waits and
  Settings says to switch to Desktop Mode for this once.
- **Signing in.** After the install the Deck's own user is made Tailscale's operator (so it
  turns Tailscale on and off, and Go reads it, without the password), and the set-up signs in.
  While the set-up runs Go watches Tailscale and opens its sign-in page in the browser once
  Tailscale gives one; Settings has *Sign in to Tailscale…* too while Tailscale waits. Once the
  Deck is on the tailnet, Settings shows its name and address, and Go reaches the server
  through the Unraid server as on the home network (9d).
- **When it's gone.** A big SteamOS update can still take Tailscale away. Go remembers that
  Tailscale was there, and when it starts and in Settings it says Tailscale has gone and offers
  *Set up Tailscale again*.
- **Kept up to date.** A weekly workflow (`deck-tailscale.yml`) compares `deck-tailscale`'s
  files with the commits Game Repo last looked at (`desktop/device/tailscale/watched`) and
  opens an issue when they've changed, since that usually follows a change in SteamOS or
  Tailscale; Go's installer is changed to match where it needs to be, and the change reaches
  the Deck with Go's next update.
- **Elsewhere.** On another Linux PC, Settings says to install Tailscale from the
  distribution's packages; one installed another way is shown and left as it is. Tailscale has
  apps of its own for Windows and Android, so Go there only says where to get it.

**As built (2026-10-25).** `gamerepo_device::tailscale`: `status` (the installer's
`tailscale` or one on the PATH, `status --json` read by `parse_status`, SteamOS by its
`os-release`, `passwd -S` by `password_state`, the terminal found), `set_up` (the script
written to `tailscale/setup.sh` in Go's data and started in Konsole, else gnome-terminal,
xfce4-terminal or xterm, without the AppImage's own libraries in its surroundings), `watch`
(every two seconds for half an hour at most, the sign-in page opened once with `xdg-open`, the
page told with a "tailscale" change), `open`; `tailscale.json` keeps that Tailscale was set up,
when a set-up started and the page last opened. The commands `tailscale`, `tailscale_set_up`
and `tailscale_sign_in`; `TailscaleSettings` in `web/client/settings.js`, and the start-up note
in `client.js`. `gamerepo-cli client-ui --root` stands a folder in for `/`. Tests: the
installer into a folder from a stand-in server, again over itself, refusing a download that
doesn't match, and the whole set-up in order (`tailscale.rs`); Settings › Tailscale in Game
Mode and Desktop Mode, Konsole started with the installer, the sign-in page opened, Tailscale
on, and gone after an update (`tests/client_page.py`). Not tried on a real Steam Deck here.

### Save sync and the Devices page (D180–D191)

Jerred asked on 2026-10-26 for "a per device sync ability. It should allow for backing up and
cross device syncing of saves from multiple devices with version control. Saves and save states
(where possible) should automatically be synced with the host app and distributed out to other
go clients when they connect. Additionally, there should be an itunes-like device section in
the main app that can read an SD card or device over USB/wifi and view it's current games and
upload/delete existing games. Once a device is connected, it's contents should be cached and the
app should allow for making changes to the devices games and they will sync on next connect. In
most cases I assume this will require the go app to be opened but I'm open to a background
process." The decisions below are Claude's defaults for that ask, followed unless he says
otherwise; D190 was put to him, and he chose Claude's recommendation (2026-10-26).

It is two features that share one idea: a device Game Repo has seen is remembered in the
library, with what it holds, its saves and the changes waiting for it, and whenever the device
is back (Game Repo Go reaching the server, a card or drive plugged in) the two are brought into
step. It also covers the roadmap's "handhelds with no app" (muOS and the like): their cards
become devices on this page.

**D180 What is synced.** A game's *saves* (battery saves, memory cards made per game, a
console's save data for its title) are synced for every device and system that has a save
profile (D182). *Save states* are synced too, but only between devices that use the same
emulator (the same RetroArch core, or the same standalone emulator), since a state from another
emulator, or often another version, doesn't load; a state is offered to a device only when its
emulator's name matches, and the state's emulator and version are shown beside it. States can
be turned off per system or for every system in Settings › Saves (on by default, as asked).
Screenshots a state keeps beside it (RetroArch's `.png`) go with it. Memory cards shared by every
game (PCSX2's `Mcd001.ps2`, a Dreamcast VMU, Dolphin's single card file) are synced whole, as a
save of the emulator rather than of a game, and the save profile suggests the per-game form
where the emulator has one (PCSX2's folder cards, Dolphin's GCI folders).

**D181 Where saves are kept, and the server writes them.** Saves are part of the library, so
they are backed up with it and make sense without the app: `Saves/<system>/<Game name>/` beside
the games, holding the newest of each save as ordinary files (what a user would copy to an
emulator by hand), and `.versions/<when> <device>/` under it with every version, each with a
`version.json` (the device, the emulator and its version, the files with their sizes and
SHA-1s, the version it was made from, and whether it is a conflict). A save that belongs to no
game (D180's shared cards) goes in `Saves/<system>/~<emulator>/`. Versions are only ever added,
under names no two writers can share, so Game Repo and Game Repo Server can both write here
without a lock; the newest files are made again from the versions by whichever wrote last. This
**revises D85 and D90**: Game Repo Server still never changes the games, DATs or anything else,
but now writes in two places in the library, `Saves/` and `_library/devices/` (D187), and nowhere
else.

**D182 Save profiles.** Where each emulator and frontend keeps its saves and states is a *save
profile*, a JSON file like an export layout (D36, D37): built-in ones compiled in
(`desktop/wire/saves/*.json`, so Game Repo Go has them), the user's own in
`_library/saves/profiles/`, copied and changed in Settings › Saves when an emulator moves its
folders. A profile names the folders to look in for each OS (with the frontend's own settings
read first where it has them: RetroArch's `retroarch.cfg` `savefile_directory`,
`savestate_directory` and its sort-by-core and sort-by-content settings), the systems it covers,
the file patterns of a save and of a state, and how a file is tied to a game (D183). The first
built-in profiles are those ES-DE starts on the devices Go runs on, as plain installs and as
EmuDeck and RetroDECK set them up (D116): RetroArch (every core), Dolphin (GameCube GCI folders
and Wii saves), PCSX2 and AetherSX2/NetherSX2, DuckStation, PPSSPP, melonDS, Citra and its
successors (Lime3DS, Azahar), Ryujinx and the yuzu successors, Cemu, RPCS3, Vita3K, mGBA and
Flycast; and for cards with no app, muOS, Knulli, ROCKNIX and Batocera, each of which keeps
RetroArch's saves in a folder of its own. Others are added as profiles, without a new release.

**D183 Which game a save is.** A save is the library's game when it can be told for sure, else it
is kept as found and shown under *Saves not matched*, to be given a game by hand (as Unknown
files are, D119). In order: a save named after a game file Game Repo Go put on the device (its
record, D93, names the file and the game's key); a save named after a game file the device holds
that Go or Game Repo identified by hash (C18); a title ID or serial in the save's own path (Wii,
Wii U, 3DS, Switch, PSP, PS3, Vita, read the way D160's title IDs are) matched to the library's
game; and last, the file's name matched to a DAT game's name exactly. A save is moved to another
device under the name that device's game file has there, so `Game (USA).srm` on one device can be
`Game (USA) (Rev 1).srm` on another only if the user ties the two games together on the game's
page (*Same save as…*); otherwise saves go only between copies of the same DAT game.

**D184 Versions and conflicts.** Every upload is a version and none is dropped by a sync. Each
device remembers, for each save, the version it last had (`saves.json`), so a sync tells three
cases apart: only the device's copy changed (it's uploaded and becomes the newest); only the
library's changed (the newer one is written to the device, the device's old copy first kept as
a version); both changed since that version (a *conflict*). In a conflict nothing on a device
is overwritten: the device's copy is uploaded as a version marked as a conflict, the newest is
the one whose files were written last, and both Game Repo (the game's page, the Devices page)
and Game Repo Go show *Two saves differ* with each one's device, time and size, and *Use this
one*, which writes it everywhere at the next sync. Any version can be put back from a game's
page in Game Repo (*Put this version back*, itself a new version, so it can be undone). Versions
are kept without limit for saves and the newest ten of each state slot; Settings › Saves can set
both and shows the room saves take. A device's sync is written down in `.versions` only when a
file really changed (same SHA-1, no version).

**D185 Never while it's being played.** A save is read once it has been still for 30 seconds
and is written to a device only when none of the emulators its profile names is running there
(Windows and Linux by their processes; on Android, Go writes only while it is in front). A write
waits and is tried again rather than racing an emulator. A save that came down to a device but
was never played there isn't sent back up.

**D186 When Game Repo Go syncs.** Go syncs saves when it reaches the server (each start, each
time it finds the server again) and, while it's open, every five minutes and whenever a save
changes. It can also sync **in the background**, on by default (Settings › *Sync saves in the
background*):
- Windows: Go starts with Windows hidden by the clock (as it already hides there while
  downloading), syncing only, with nothing else open.
- The Steam Deck and Linux: a systemd user service runs the AppImage's sync alone
  (`--sync-saves`, like the Steam helper, D108), so saves follow in Game Mode with Go closed.
- Android: a periodic background job (Android's WorkManager, every 15 minutes at the most
  Android allows, on Wi-Fi), plus a sync each time Go is opened; Android decides the moment, so
  Go says *Open Game Repo Go before you play to be sure you have the newest save*.
In the background Go also takes the Devices page's waiting changes (D188) but starts no
download over mobile data.

**D187 The Devices page.** Game Repo gets a *Devices* page in the menu, iTunes-like: every device
it knows down the side, each with its picture by kind (phone, Deck, PC, handheld, card), when it
was last connected and its free space; the device chosen shows its games by system as the
Library shows games (its pictures, sizes, last played), its saves, and the changes waiting for
it. *Add games…* (from the Library, a collection or a search) and *Remove* queue changes; the page
shows the room they need against the device's free space; *Apply now* when the device is
connected, otherwise they wait and are applied the next time it connects, and the device's line
says *3 changes waiting*. Each device's record is kept in the library, `_library/devices/<id>/`:
`device.json` (its name, kind, layout or ES-DE folders, free space, last seen), `contents.json`
(what it held when last connected, rewritten each time), `queue.json` (the changes waiting,
written by Game Repo) and `done.json` (what became of each, written by whoever applied it), so
each file has one writer and the page works from any computer and from the server on a NAS
(9d). The Library's game page says which devices hold a game.

**D188 Devices with Game Repo Go.** A paired Go device is a device on the page from its pairing.
Each time it reaches the server it sends what's on it (*On this device*'s rows, with the games no
DAT knows) and its free space, which become its `contents.json`, then fetches its queue: added
games go into its download queue with the media kinds it last chose (D99), and removals are
made as *On this device*'s are (set aside, then finished, D101), without asking again on the
device, since the user chose them in Game Repo; Go says what it did. Removing a game the user
added on the device by hand is allowed, as on the device (D88).

**D189 Cards, drives and shares.** An SD card in a reader, a handheld or phone that shows itself
as a USB drive, an external drive, or a network share (Knulli's and Batocera's `share`, a NAS
folder) is a *folder device*. *Add a device…* asks for its folder and its layout (the device
export layouts, D36: ES-DE on a card, muOS, Knulli, ROCKNIX, or a copy of one) and writes a small
marker, `.gamerepo/device.json` at its root, with the device's id, so Game Repo knows it again
whichever letter or path it comes back on. Game Repo looks for known devices when it starts and
every few seconds while it runs (new drives on Windows, a share's path reachable); when one
appears it reads what's there through its layout (games told by hash, as a scan does, with each
file's size and time remembered so a second read is quick), syncs its saves (D182's profiles for
its layout), and applies its waiting changes as an Organise change (the export's copy steps for
added games, with the gamelists or catalogue entries; removals deleted from the card, since the
library has them), with History and Undo, and a note of what it did. *Eject* closes it safely.

**D190 Android phones over USB (Jerred, 2026-10-26).** A phone plugged into a PC over USB isn't a
drive: Windows reaches it only through MTP, which is slow, can't be read like a folder and
breaks on large copies. Claude's recommendation is that phones and the Deck are reached over
Wi-Fi through Game Repo Go (D188), which already runs there and does the work on the device, and
that a phone's SD card in a card reader is a folder device (D189); MTP is left out. Jerred chose
this ("Wi-Fi through Go, no MTP").

**D191 Saves in Game Repo.** A game's page gets a *Saves* section: the newest save and each
state with their device, emulator and time, the versions under it, *Put this version back*,
*Download* (the files, to use by hand) and *Two saves differ* with *Use this one*. The Devices
page has a device's saves; Settings › Saves has the profiles, states on or off, how many
versions are kept and *Saves not matched*. Game Repo Go's game page shows the save it has and
when it was last synced, and its Settings has *Sync saves now* and the background setting.

**Build order.** Each a pull request, released as it's done:
1. The save store and its sync: `Saves/` and versions (D181, D184) in `gamerepo-wire` so both
   sides share them, save profiles with RetroArch's first (D182), matching (D183), the server's
   save routes (`/v1/saves…`), and Game Repo Go syncing while it's open (D185, D186's first
   part), with Settings › Saves and a game's *Saves* in Game Repo (D191).
2. The rest of the built-in profiles (the standalone emulators, the handheld firmwares).
3. The Devices page with Game Repo Go devices (D187, D188): contents, queue, applied on connect.
4. Folder devices: cards, drives and shares (D189), with their saves.
5. Background sync (D186): Windows and the Steam Deck, then Android.

### Save sync notes, part 1: saves and RetroArch (built 2026-10-26)

What the first pull request built, from the build order above:
- `gamerepo-wire`'s `saves.rs`: `Unit` (key, format, slot; a state's format is
  `retroarch:<core>`), `SaveFile` with `{name}` for the game's own file name, `Version`,
  `UnitState` (`conflict`, `against`: the versions the newest differs from), the requests, and
  `Profile`, with RetroArch's built in (`wire/saves/retroarch.json`: its settings files on
  Windows, Linux and Android, the save suffixes, `.state{slot}` with its `.png`, and the core
  ES-DE starts each system in).
- `gamerepo-core`'s `saves.rs`: the library's `Saves/` as D181 says. Each save's folder is
  `Save (<format>)` or `State <slot> (<format>)` with `save.json` (the save and its newest
  version); versions are `.versions/<made ms>-<device>/`. A device's save whose base isn't the
  newest is a conflict (`differs`), and `behind` when it was played earlier than the newest.
- Game Repo Server: `/v1/saves`, `/v1/saves/blob/<sha1>` (each file sent first, checked by its
  SHA-1, up to 512 MB), `/v1/saves/versions`, `/v1/saves/file`.
- Game Repo Go: RetroArch found from its `retroarch.cfg` (or the one set in Settings ›
  Saves), its folders read for the games held (sorted by content or by core as the settings
  say; a state's core from its folder, else the system's usual core), and synced after each
  read of the library, every five minutes and with *Sync saves now*. A save is sent once it's
  been still for 30 seconds; nothing is written while RetroArch runs; a device whose last
  version is a side of a conflict keeps its own (D184).
- Game Repo: a game's Saves section and Settings › Saves (states on or off, the folder, the
  profiles). Saves not matched (D183's last two ways, title IDs and names alone) come with the
  standalone emulators in part 2, which need title IDs anyway.
- Tests: the store's versions and conflicts (core), RetroArch's settings and folders (device),
  two devices syncing a save and a state through the server, with a conflict and *Use this one*
  (`serve/tests/client.rs`), the game page and Settings › Saves (`desktop_page.py`, its own
  home), and Go's Settings › Saves (`client_page.py`). Not tried with a real RetroArch on a
  device yet.

### Save sync notes, part 2: the Devices page with Game Repo Go devices (built 2026-10-26)

Built second, ahead of the other emulators' profiles, since those need title IDs and the
paths checked on real installs (the build order's 2 and 3 swapped).
- `gamerepo-wire`'s `devices.rs` and `gamerepo-core`'s `devices.rs` (`Records`): the records of
  D187 in `_library/devices/<id>/`. A change queued for a game already waiting isn't queued
  twice; adding a game waiting to be removed (or the other way round) takes that one back.
- Game Repo Server: `PUT /v1/device/contents` writes `device.json` and `contents.json` from
  what Go sends; `GET /v1/device/queue` gives the changes waiting; `POST /v1/device/done` adds
  their outcomes (`taken`: in Go's downloads; `done`; `failed`, tried again next time).
- Game Repo Go: after each read of the library, `take_changes` (added games into the
  downloads, removals made as *On this device* makes them, without asking again) and then
  `tell_contents` (*On this device*'s rows and the free space).
- Game Repo: the *Devices* page in the menu (after Backlog's group), a device's games by
  system with Remove, its changes with Cancel, Add games…, Forget this device; a game's page has
  Devices (which hold it, Send to a device…). An added game shows as done once the device
  reports it.
- Tests: the records (core), a Go device sending its contents, taking an add and a removal
  from the queue at its next connects (`serve/tests/client.rs`), and the page
  (`desktop_page.py`, its own home "devices").

### Save sync notes, part 3: cards, drives and shares (built 2026-10-26)

- `gamerepo-core`'s `devices.rs`: *Add a card or drive…* (`add_folder`) writes the marker
  `.gamerepo/device.json` (the device's id, its name and the library's id) and the record
  (`by: folder`, `kind: card`, its layout, where it was) with `folder.json` (the layout and
  the export that placed its games). Only a layout that asks for one folder lays out a device
  (`export::device_place`: ES-DE on a card, Knulli, ROCKNIX, muOS, Pegasus, LaunchBox,
  Playnite, a plain folder).
- Found again (`present`): each drive letter on Windows, `/media/<user>`, `/run/media/<user>`,
  `/media`, `/mnt` and `/Volumes` elsewhere, and wherever each was last (a share's path), a
  folder there with a marker of this library's.
- Read (`read_folder`): the library's games are those its export placed (the export's record
  says which, so an Undo is followed); every other file in a system's games folder with one of
  the system's extensions (or zip, 7z, m3u, cue, gdi, iso and its formats) is a game from
  elsewhere. Not told by hash yet: a game from elsewhere the library has is still "not from
  the library".
- Its changes (`plan_folder`, `folder_done`): its games are an export of their own
  (`export::device_plan`, collection `device:<id>`, kept out of Export's list) updated with
  the games added and removed, so a removed library game is set aside as an export's update
  sets one aside, gamelists and all; a game from elsewhere removed is set aside on the device.
  It's one change, *Changed the games on <name>*, in History with Undo; set-aside files stay
  on the device until emptied in History.
- Game Repo looks for its cards every 5 seconds while it's open (`lookForDevices` in
  `web/ui/devices.js`); one that's just come with changes waiting gets them at once (a job
  marked `auto`). A connected one's page has *Make the changes now* and *Read it again*.
- Not yet: a folder device's saves (they need the handheld firmwares' profiles, part 4), and
  *Eject* (Windows' safe removal); the games told by hash.
- Tests: the core (`a_card_is_known_again_read_through_its_layout_and_changed_with_undo`) and the
  page (`desktop_page.py`, own home "card").

### Save sync notes, part 4: emulators of their own (built 2026-10-26)

Jerred (2026-10-26): "PPSSPP, Dolphin, ARMSX2, and the other popular emulators. It would also
be good to allow directories to be user editable from Go". The build order's 2, for the
standalone emulators; the handheld firmwares' profiles come with a folder device's saves.

**D192 Emulators of their own.** A save profile of kind `folders` names the emulator's own
folder on each system (`roots`, first found that holds one of `look_for`), the systems it
plays and where in its folder (or beside the game, `beside`) each game's saves and states are
(`spots`): paths with `*`, `?`, `**` and the game's names: `{id}` its disc's ID, `{id_compact}`,
`{id4}`, `{id4_hex}`, `{region}`, `{tid_low}`, `{name}` (its file's), `{title}` (the
library's) and `{slot}`. The disc's ID is read by the library (`gamerepo-core`'s `gameid.rs`,
from ISO, a CD's .bin, CHD, CSO/ZSO, RVZ/WIA, WBFS or .3ds: PlayStation and PlayStation 2
serials from SYSTEM.CNF, PSP from UMD_DATA.BIN, GameCube and Wii from the disc's header, 3DS
title IDs from the NCSD header), served by `POST /v1/ids` and kept by Go in `saves.json`. A
save's files are kept by their path in the emulator's folder, so they're written back where
the other device's copy of it looks (with `{name}` only where the name is the game's file's).
A state's format is the emulator's own (`pcsx2:ARMSX2`), so one goes only to the same
emulator; saves of one family share theirs (`pcsx2` for PCSX2, AetherSX2, NetherSX2 and
ARMSX2; `citra` for Azahar, Citra and Lime3DS). Built in: PPSSPP, Dolphin (GCI folders, raw
cards, Wii saves), PCSX2, AetherSX2/NetherSX2, ARMSX2, DuckStation, Azahar, Flycast, melonDS,
mGBA and DraStic. What each device last had is kept by emulator and save
(`dolphin>gc/…|dolphin|`), so two emulators with the same save don't mix theirs up. Not yet:
Switch, Wii U, PS3 and Xbox emulators (title IDs from other formats), and the paths are
from the emulators' documentation, not yet tried on real installs.

**D193 Each emulator's folder set in Go.** Game Repo Go's Settings › Saves lists the emulators
of their own for its system, each with where it was found and a folder you can set
(`save_folders` in its settings, by profile; a folder that isn't one is refused). Android 11
and later keep an app's own `Android/data` folder from other apps, so an emulator that keeps
its saves there is found only if it's been moved (ARMSX2 asks for a folder when it first
starts; AetherSX2, DuckStation and others can be moved in their settings).

**D194 Memory cards every game shares.** A spot that's `whole` (PCSX2's `Mcd001.ps2`,
Dolphin's raw cards, DuckStation's shared card, Flycast's VMUs) is one save for every game of
the system, kept under `<system>/Memory cards` and synced on a device that holds one of the
system's games. Two devices that both played on it before syncing are a conflict like any
other (the card isn't merged). Game Repo's Settings › Saves lists them, with their versions
and *Use this one*.

- Tests: reading IDs from made-up images (core `a_discs_id_is_read_from_its_image`), the
  patterns and each kind of spot (device), two devices syncing DuckStation's card by the
  disc's serial, a state and its shared card through the server with a folder set in Settings
  (`serve/tests/client.rs`; the test library's PlayStation disc now has a SYSTEM.CNF), Go's
  Settings › Saves (`client_page.py`) and the memory cards in Game Repo's (`desktop_page.py`).

### Save sync notes, part 5: in the background on Windows and the Steam Deck (built 2026-10-31)

Jerred (2026-10-31): "Go ahead and start" on what's left, background sync first. D186 as
planned, with one change on Windows: rather than Go starting with Windows and staying by the
clock, Task Scheduler starts it every five minutes to sync and end, so nothing stays open
(the same as the Steam Deck's timer).
- `gamerepo-device`'s `background.rs`: the command (`<program> --sync-saves <data folder>`),
  a Task Scheduler task for the user (`schtasks /SC MINUTE /MO 5`, *Game Repo Go saves*) on
  Windows, and a systemd user timer and service (`game-repo-go-saves`, every five minutes,
  two after boot) in `~/.config/systemd/user` on Linux and the Steam Deck, the AppImage's own
  path in it. Set up each time Go starts, and again when pairing, unpairing or Settings ›
  Saves change it (`App::set_background`); taken away when saves aren't synced, it's turned
  off or Go isn't paired.
- `App::open_with(…, alone)` opens the backend with no downloads and nothing on a timer, and
  `sync_saves_now` syncs once; the program's `main` runs that for `--sync-saves` with no
  window. One sync at a time across both programs: `saves.lock` in the data folder.
- Settings › Saves: *Sync them in the background too, with Game Repo Go closed* (on by
  default), with how often and how, or what went wrong setting it up.
- Not yet: Android (WorkManager, part 6); in the background Go doesn't take the Devices
  page's waiting changes yet (they need its downloads).
- Tests: the timer's units written and taken away (device), the backend opened alone syncing a
  save and not syncing once turned off (`serve/tests/client.rs`), Settings › Saves turning it
  off and on with its timer (`client_page.py`, the stand-in writes the units only). Task
  Scheduler and systemctl themselves are only asked on a real install.

### Save sync notes, part 6: in the background on Android (built 2026-10-31)

D186's Android side: a job of WorkManager's rather than a service of Go's own, so nothing
stays running and Android chooses when (it puts background work off in Doze and for apps it
thinks rarely used; periodic jobs are fifteen minutes apart at the most often).
- The Kotlin plugin's `SavesWorker.kt`: unique periodic work *Game Repo Go saves*, every
  fifteen minutes with a network and the battery not low, Go's data folder in its input. Set
  up (`ExistingPeriodicWorkPolicy.UPDATE`, so Go starting again keeps its next time) or
  cancelled through the plugin's `savesBackground`, which the Rust shell asks for through a
  `background::Scheduler` (`App::set_background_by`), the same moments as on Windows and
  Linux.
- The job unseals the pairing itself (`Secrets.kt`), lists the storage volumes (`Volumes.kt`,
  shared with the plugin's `volumes`), loads Go's Rust library (`libgamerepo_client_lib.so`,
  already there when the app's open) and calls `SavesNative.sync` (JNI, the `jni` crate Tauri
  uses), which is `android.rs`'s `sync_alone`: `App::open_with(…, alone)` with the pairing
  given, `sync_saves_now`, and the pairing back when the library was found at another
  address, which the job keeps. `saves.lock` keeps it from syncing beside the app's own.
- Android doesn't say which app is running, so the job only sends: it brings nothing, which
  could be written under an emulator playing (D185); what changed elsewhere comes when Go's
  opened (`Here::busy`). Settings › Saves on Android says it runs about every fifteen minutes
  when Android lets it, so open Go before playing to be sure of the newest save.
- Tests: the scheduler set on and off with saves, background saves and pairing
  (`serve/tests/client.rs`); on the emulator, the job set up once paired, run with
  `cmd jobscheduler run -f`, syncing a RetroArch save to the library, and gone once turned
  off in Settings (`client_android.py`).

### Save sync notes, part 7: a card's saves, and Eject (built 2026-10-31)

D189's saves for cards and the handhelds with no app: RetroArch's, where each firmware keeps
them, synced each time the card's connected, in Game Repo itself (no server needed).
- The layout says where (`saves` in a device layout, D36): `files` and `states`, paths with
  the system's tokens; one ending in `/{core}` is sorted by core, an empty `files` is beside
  the game. Built in, from each firmware's own settings: muOS `MUOS/save/file/{core}` and
  `MUOS/save/state/{core}`; Knulli (Batocera's configgen) `saves/{folder}` for both; ROCKNIX
  saves beside the game and states in `roms/savestates/{folder}` (its `setsettings.sh`). A
  copy of a layout can change them; `layout::check` reads them.
- `gamerepo-device`'s sync is reused (`saves::Library`, done for Game Repo Server by
  `Server` and for the library's own folder by `devices::OwnSaves`): `devices::sync_folder_saves`
  makes one `Here` for each system on the card (`only`, its folder of the ROMs folder, with
  its own folders) for the library's games on it, never busy, what it last had of each kept
  on the card in `.gamerepo/saves.json` and the last sync in the device's record
  (`saves.json`, shown on its page). Versions are the card's (its id and name).
- `devices_folder_sync` syncs them after the games' changes, and Game Repo does that for each
  card as it comes (`lookForDevices`), not only one with changes waiting.
- *Eject* on a connected card's page (`devices_folder_eject`, `devices::eject`), when it's a
  drive of its own (`can_eject`: a drive letter that isn't the system's on Windows, a mount
  under `/media`, `/run/media`, `/mnt` or `/Volumes` elsewhere), and not while a change runs:
  on Windows its volume is locked (refused while something has a file open on it),
  dismounted and ejected (`FSCTL_LOCK_VOLUME`, `FSCTL_DISMOUNT_VOLUME`,
  `IOCTL_STORAGE_EJECT_MEDIA`); elsewhere `gio mount --eject`, `udisksctl unmount` or
  `diskutil eject`. A share or a folder has none. Untested on a real card reader.
- Fixed with it: a RetroArch whose saves and states are in one folder had each file counted
  twice, so the save was sent again at every sync.
- Not yet: the firmwares' standalone emulators (PPSSPP, DraStic and the like on Knulli and
  ROCKNIX), ES-DE on a card (Android's RetroArch keeps saves on the phone, reached through Go),
  and the games from elsewhere on a card (not told by hash yet).
- Tests: `devices::tests::a_cards_retroarch_saves_go_to_the_library_and_come_back_where_its_firmware_keeps_them`
  (Knulli sends a save and a state and brings another device's, muOS's by core, ROCKNIX's
  beside the game, a plain folder none).

### Save sync notes, part 8: saves not matched (built 2026-10-31)

**D195 Saves not matched.** D183's last step: a save that can't be tied to a game for sure is
kept as found and shown under *Saves not matched*, to be given a game by hand.
- Which: RetroArch's saves (its save suffixes, not states) in its saves folder that no game
  the device holds is named like (`saves::loose_retroarch`): a game from elsewhere, or one
  the library has under another name. Not looked for when saves are beside the games (every
  file there would be a stranger's), nor yet for the emulators of their own.
- Sent once each (by the file's SHA-1, `Kept::loose`), after the sync, once it's been still a
  while: its file as a blob, then `POST /v1/saves/loose` (`LooseAsk`, `Loose`: the format,
  the emulator, the file, the game's name it was saved under and the suffix). A library too
  old for it is asked again a day later. A card's go straight in (`OwnSaves::loose`).
- Kept in `Saves/.not matched/<sha1>/`, the file under its own name and `found.json` (the
  device and when, `saves::LooseKept`).
- Settings › Saves in Game Repo lists them (`saves_settings`'s `loose`) with *Give it a
  game…* (a search of the Library, one game, `saves_loose_give`, `Store::give`: a version of
  the game's save from the device it came from, based on the newest so it's the newest, and
  gone from the list) and *Throw away* (`saves_loose_drop`). Its next sync brings it to each
  device with the game, under that device's name for the game.
- Tests: `serve/tests/client.rs` (found, sent once, given Alpha and brought under Alpha's
  name), `desktop_page.py` (listed in Settings › Saves and given a game).

### Save sync notes, part 9: Switch, Wii U and PlayStation 3 emulators (built 2026-10-31)

**D196 Switch, Wii U and PlayStation 3 saves.** Three more profiles of their own (D192), from
the emulators' docs and untested on real installs, for Jerred to try:
- *Eden (and yuzu, Citron, Sudachi, Suyu)* (`wire/saves/eden.json`, format `yuzu`): a
  game's save is `nand/user/save/0000000000000000/<user>/<title ID>/`, every file in it.
  The user's folder is a number each install makes, so a pattern's `{user}` part is each
  device's own: what's found is kept without it (the save's names start at the title ID),
  and a save from elsewhere goes to the user folder changed last; none yet (the emulator's
  never saved), and it waits. Ryujinx isn't one: it keeps saves by numbers of its own in a
  database (`imkvdb.arc`), not by title ID.
- *Cemu* (`cemu.json`): `mlc01/usr/save/00050000/<the title ID's last eight letters>/`,
  every user's (`user/80000001/…`) in the one save. An MLC kept elsewhere is set as its
  folder in Go's Settings › Saves.
- *RPCS3* (`rpcs3.json`): each folder in `dev_hdd0/home/00000001/savedata/` starting with the
  game's ID without its `-` (`BLUS30443-AUTOSAVE`), as one save. Windows has no fixed place
  (it runs where it's unpacked), so a few likely ones are tried and the folder can be set.
- None of the three has states (Eden and Cemu have none; RPCS3's load only in the build
  that made them).
- The IDs (`core::gameid`): a Switch NSP's or NSZ's from its ticket's name in its file
  list (an update's or DLC's is its game's), a WUA's from its top folder's name
  (`0005000010101c00_v0`, in the names ZArchive's footer points to), a PlayStation 3
  package's from its content ID and a disc's from `PS3_DISC.SFB` or `PS3_GAME/PARAM.SFO`;
  else from the file's name (`[0100F2C0115B6000]`, `[BLUS30443]`), as XCIs, WUDs and most
  shared files are named (`gameid::of_name`).
- Tests: `device/src/saves.rs` (each found by its ID, a Switch save placed in another
  device's own user), `core/src/gameid.rs` (each ID read).

### Cheats and patches (D197–D206)

Jerred, 2026-10-31 11:47: cheats and patches. Cheats live with the other content (pictures,
videos) and have a view of their own like Documents; cheat data is gathered for each game
automatically, and `.cht` files are added by hand for games that have none, or edited where
they do. Patches are mods, hacks, translations and texture packs; each kind installs
differently and may want a view of its own: translations and romhacks are diff files
applied to the game, texture packs are loaded by the emulator, and every PC game's mods are
their own.

D197–D206 are Claude's defaults, followed unless Jerred says otherwise. D201 (a patched
game kept as a variant) is Jerred's choice on the card (2026-10-31 12:17). Built in five pull requests, in this order:
cheats kept, gathered, listed and edited (D197–D199); cheats taken to exports, devices and
cards (D200); ROM patches and patched copies (D201–D203); texture packs (D204); PC mods
(D205).

**D197 A game's cheats are files in its folder.** Each game's folder (D13, D32,
`_library/games/<system>/<Game>/`) gets `cheats/`, beside `media/` and `docs/`, and a PC
game's is in its `_library/games/pc/…` folder. `cheats/cheats.json` keeps each file's
format, emulator, title, source (`libretro`, `user`, or the file it was imported from),
when it was fetched, its SHA-1 then, and `edited` once changed here; a file it doesn't list
is guessed from its extension and contents. Formats:
- RetroArch's `.cht` (`cheats = N`, then `cheatN_desc`, `cheatN_code`, `cheatN_enable`
  and the memory-search keys kept as they are): the usual one, and the one the editor
  shows as a list (D199).
- The emulators' own, kept as they are and edited as text with the codes listed where the
  format is plain: PCSX2's `.pnach` (`[name]` blocks of `patch=` lines), PPSSPP's CWCheat
  `.ini` (`_C0 name` then `_L` lines), Azahar's `.txt` (`[name]` blocks), Eden's and yuzu's
  `.txt` (`[name]` blocks, for one build ID), DuckStation's `.cht` (`[name]` blocks with
  `Type`/`Activation` keys), Dolphin's game `.ini` (`[ActionReplay]`, `[Gecko]` and the
  `_Enabled` sections only), melonDS's `.mch` (as text).
- A PC game's cheats are notes (console commands, codes typed in the game) as text or
  Markdown, or a trainer kept as a file (never run by Game Repo).
A variant (D122) uses its original's cheats until it has its own. Cheats aren't a game's
documents: they're not on the Documents page nor searched with them.

**D198 Cheats gathered from libretro's database.** *Get cheats…* (the Cheats page, a
system's ⋯ menu there, a game's Cheats tab) fetches RetroArch's own cheat pack, the one its
Online Updater uses (`cheats.zip` from libretro's buildbot, the `cht/` folder of
libretro-database, CC BY-SA 4.0, credited in About and the Cheats page), into
`<data dir>/cheats-cache/` with its date, once a week at most (*Get the newest* forces it);
when the buildbot can't be reached, the same files are read from libretro-database on
GitHub (raw files, by the folder's list). It's never shipped. Each system's folder in it is
named as libretro names the system (`Nintendo - Super Nintendo Entertainment System`,
`platforms`' libretro name), each file after a No-Intro or Redump game. Matched for the
games you have only: the DAT game's name exactly is *sure*; else the title without its
tags compared as D120 does, the region order breaking ties, is *likely*. Sure ones are
copied into the games' `cheats/` folders (source `libretro`); likely ones wait in a review
list (*Cheats found by a close name: 12*), each with *Take it*, *Choose another…* (search
that system's cheat files) or *Not this game*. It runs as a job (with Stop), as one change
with Undo. Getting them again replaces a libretro file not edited here when libretro's has
changed, and leaves an edited one, offering libretro's newer copy beside it (*libretro has
a newer copy: Compare…*, which shows both lists side by side with *Use libretro's* and
*Keep mine*). The emulators' own formats aren't gathered (their databases come with the
emulators); a game's file can be made in them by hand or imported. A choice in the Cheats
page's ⋯: *Get cheats for new games as they're added* (off by default).

**D199 The Cheats page.** A page of its own under Library in the menu, beside Documents and
Videos, on `shelf.js` (the Library's ribbon of systems, views, groups, search and bulk
actions, as Documents is, D156). Each item is a game with cheats: its picture, name,
system, how many cheats, the formats, the source, *Edited*. *Show* has *Games with cheats*
(the default), *Games without cheats* (the games you have with none, to add to) and
*Edited by you*. Search covers games' names and the cheats' names. Ticked games: *Get
cheats…*, *Remove cheats…*. Opening one shows its cheat files in the panel on the right:
- A `.cht` (or a plain format) is a list: each cheat's name, its code (one or several
  lines), and *On at start* (`cheatN_enable`), with *Add a cheat*, edit in place, remove,
  and drag to reorder; *As text* shows the whole file to edit as it is. Codes are checked
  for the shape the system's usual codes take (Game Genie, Pro Action Replay, GameShark,
  raw addresses), a warning only.
- *New cheat file…* (format chosen from those the system's emulators read, RetroArch's
  first), *Import cheats…* (files or a folder, paired with games as documents are, D30:
  by name, sure or likely, with a review, then one change with Undo), *Show the file*,
  *Remove*.
- Saving writes the file (to a temporary file, then in its place) and marks it `edited`;
  the version before goes to `cheats/.versions/<when>/` (the last twenty kept), and
  *Versions…* lists them with *Go back to this one*.
A game's page gets a *Cheats* tab (the same editor) with the count on it.

**D200 Cheats go where the emulator looks, and only what Game Repo put there is changed.**
- Game Repo Go puts a game's cheats on the device with it (Settings › Cheats, on by
  default), for the emulator the save profiles (D192) find for it: RetroArch's go to
  `<cheat_database_path>/<core>/<the game's file name>.cht` (from `retroarch.cfg`; the
  core named as the profile's `cores` names it), which RetroArch loads when the game
  starts (its *Auto-Apply Cheats During Game Load* turns on the ones marked *On at
  start*); the emulators of their own get their own formats where they look, a new
  `cheats` spot in each profile (PCSX2 `cheats/<CRC>.pnach`, PPSSPP
  `PSP/Cheats/<ID>.ini`, Azahar `cheats/<title ID>.txt`, Eden
  `load/<title ID>/Game Repo/cheats/<build ID>.txt`, DuckStation `cheats/<serial>.cht`,
  Dolphin `GameSettings/<ID>.ini`, merged into the sections it uses so the user's own
  settings in that file stay). A file that's there and wasn't put there by Go is left
  alone, and Go says so on the game.
- A card or drive (D188) gets RetroArch's under the firmware's cheats folder (the layout's
  new `cheats` entry: muOS, Knulli and ROCKNIX keep RetroArch's), with the games.
- An export's *What it carries* (D30) gets *Cheats*: for a RetroArch target the `.cht`
  files in a `cheats/<core>/` folder beside the games, for a plain folder beside each game.
- Cheats changed on a device aren't sent back (they're the library's, as pictures are).

**D201 ROM patches are kept with the game, and applied to a copy that's a variant.** A
game's `patches/` folder (beside `cheats/`) keeps its patch files as they came, with
`patches/patches.json`: each patch's kind (*Translation*, *Hack*, *Fix* (bug fixes and
improvements), *Restoration*, *Other*), title, author, version, language (a translation's),
where it came from (a web address), notes (its readme, kept beside it), the format, and the
file it's for. The formats are IPS (and IPS32), UPS, BPS, PPF (PlayStation) and xdelta
(VCDIFF), read and applied in the core, so no tool is needed; an xdelta file that uses
secondary compression asks for `xdelta3` (Settings › Tools, D178's *Get it…*). *Apply*
makes a patched copy and never changes the game's file: the result is written beside the
game in its system's folder, named after the game with the patch's tags (*Final Fantasy V
(Japan) (English Translated) (RPGe v1.1).sfc*, zipped as the system's format says, D177),
and added to the system's custom DAT (D119) as a variant of the game (`cloneof`) with the
tags D121 keeps (*English Translated*, *Hack*, *Bug Fix*, *Restoration* and the patch's
name), so it's a game in the Library under its original, in collections, exports, devices
and save sync like any other, with the original's details and pictures until it has its
own (D122). Its `game.json` records the patches applied, in order, and the original's
SHA-1. Several patches can be applied in an order (a translation, then a fix for it). It's
one change with Undo (the copy goes, the custom DAT goes back). *Apply again* after a
patch's new version makes the new copy and sets the old one aside.

**D202 Bringing patches in.** Dropping patch files (or a download's zip with its readme) on
a game, *Add a patch…* on its page, or *Import patches…* on the Patches page for a folder.
Each patch is paired with a game: a BPS's or UPS's own source CRC32 (and PPF 3's block)
against the library's files is *sure* and picks the very release; else the name compared
as D120 does, *likely*, the system from the folder's names or asked. The kind and language
are guessed from the name and readme (*T-En*, *Translation*, *Traducción*, *Hack*,
*Improvement*, *Fix*, *Restoration*), the version and author from the readme's first
lines; the review list shows each with its game, how sure, its kind, and *Test*, which
applies it in memory and says whether it fits (BPS and UPS check the result's CRC32 too;
IPS can only say it didn't write past the end). Then it's one change with Undo, the
patches copied into the games' `patches/` folders; *Apply now* is ticked for sure pairs.
A disc game's patch is for one file of it (PPF and xdelta patches usually name a track or
the image): the game's CHD is read out to its tracks for the patch, and the patched copy
is made a CHD again (or kept as the format the system prefers). Romhacking.net and
similar sites have no way for an app to ask them, so nothing is gathered automatically;
each patch's web address is kept to find it again.

**D203 The Patches page, with a view for each kind.** One page under Library, *Patches*,
with three tabs, since each kind is put to use differently: *ROM patches* (D201–D202),
*Texture packs* (D204) and *PC mods* (D205). Each is a shelf (`shelf.js`), its items the
patches, grouped by system and game, with the ribbon of systems and search across titles,
authors and games. ROM patches show the kind, language, version, and *Applied* (with a link
to the variant) or *Not applied*, with *Apply…*, *Remove…*, *Edit details…*; a filter by
kind and language (*English translations*). A game's page gets a *Patches* tab listing
its patches of every kind, and a variant's page names the patches it was made with.

**D204 Texture packs are installed by the emulator.** A texture pack is kept in the game's
`patches/textures/` as it came (an archive or a folder; they're often gigabytes, so it's
never copied twice: moved in on import if asked, and hard-linked on the same drive), with
its title, author, version, size, the emulator it's for and, in `patches.json`, the game's
ID the emulator wants (the disc's ID, serial or title ID, `core::gameid`). Each save
profile gets a `textures` spot saying where the emulator loads them: Dolphin
`Load/Textures/<game ID>/`, PCSX2 `textures/<serial>/replacements/`, PPSSPP
`PSP/TEXTURES/<game ID>/`, DuckStation `textures/<serial>/`, Azahar `load/textures/<title
ID>/`, Eden `load/<title ID>/<pack>/`, Cemu `graphicPacks/<pack>/`, RetroArch's Mesen
`system/HdPacks/<game file name>/` and Mupen64Plus-Next's `system/Mupen64plus/cache/`
(`.hts`/`.htc`). Installing:
- On a Game Repo Go device: *Texture packs* on the game in Go, and the Devices page's
  *Add texture packs…* (a queued change like games, D186), off by default since they're
  big; Go unpacks it there and says which setting turns it on (Dolphin's *Load Custom
  Textures*, PCSX2's *Load Textures*, PPSSPP's *Replace textures*, and so on).
- On a card or drive: the same, where the firmware's RetroArch looks.
- On this computer: *Install into an emulator…* asks for the emulator's folder (kept per
  emulator in Settings › Emulators) and unpacks it there as a change with Undo.
Only the files Game Repo put there are removed by *Remove from the device*.

**D205 A PC game's mods are each its own.** A mod is kept in the game's `patches/mods/` (its
archive or folder as downloaded, its readme), with its title, author, version, web address
and how it goes in, one of: *Into the game's folder* (unpacked over it; the files it
replaces kept to put back), *Into a folder of the game's* (a path like `Mods/` or
`Data/Plugins/`, unpacked there), *A file to run* (an installer or patcher: Game Repo never
runs it, and says to), or *By hand* (only kept, its readme shown). Mods have an order. They
go in where the game is installed, never into the library's copy: Game Repo Go applies the
game's ticked mods after installing it (Windows, the Steam Deck), in order, keeping what
each replaces in `.gamerepo-mods/` in the game's folder, so *Remove the mod* puts the
files back and a reinstall applies them again; and Game Repo, for a PC game pointed at
where it's installed on this computer (Phase 4), *Install the mod* there, as a change with
Undo. A mod is shown with the game it's for; Steam Workshop and Nexus mods are brought in as
their downloads are (no sign-in to either).

**D206 What's left out for now.** Gathering the emulators' own cheat databases (PPSSPP's
`cheat.db`, DuckStation's, Dolphin's codes); soft-patching (a `.bps` beside the game for
RetroArch to apply as it loads) in exports, which a patched variant makes unneeded;
mod managers' formats (Vortex, Mod Organizer) and load-order files; texture packs on
Android cards beyond RetroArch's; cheats sent back from devices.

### Cheats notes, part 1: kept, gathered and edited (built 2026-10-31)

D197–D199 in `desktop/core/src/cheats.rs` and `web/ui/cheats.js`:
- The index keeps each game folder's cheat files (`cheats`, read again by the folder's
  stamp in `cheat_folders`, a schema step of its own), synced with `meta::sync`.
- `Pack` reads RetroArch's `cheats.zip` (kept in `<data dir>/cheats-cache/`, a week at most;
  `config.json`'s `cheats_source` gives a stand-in), its folders matched to systems by their
  DAT names; when the buildbot can't be reached, GitHub's contents and trees API lists each
  system's folder and the files for the games you have are fetched raw.
- `find` pairs them: the DAT game's name *sure*, the same title (most tags in common)
  *likely*; a file of the user's of that name is kept, an edited libretro file too (its
  newer copy shown on the game, *use libretro's instead*). `plan` brings them in as an
  Organise change (`kind` cheats) with Undo, making a game's folder when it has none.
- Saves keep the file before in `cheats/.versions/<when>/` (twenty a file); Remove keeps the
  file there and lists it under *Taken away*.
- The page: games with cheats, without, or edited (`#cheats-show`); the panel, and
  `#/cheats/<key>` above the list, edit a `.cht` as rows and other formats as text. The
  emulators' own formats are listed as text in this part (D197's code lists are for later).
  A game's page has a *Cheats* section with the count and a link.
- Tests: `cheats.rs` (a `.cht` read and written back, the formats named, the pack fetched
  from a stand-in, matched, brought in, edited, kept and taken back, files paired and
  undone); `desktop_page.py`'s `cheats` part (`--only cheats` runs it alone).

### Cheats notes, part 2: on devices and exports (built 2026-10-31)

D200 for RetroArch:
- A layout's new `cheats` entry (`layout.rs`; tokens: the game's and `{core}`, which is
  the RetroArch profile's `cores` name for the system, `cheats::core_of`) says where a
  game's `.cht` goes. ES-DE's (version 3) has an optional place *RetroArch's cheats
  folder* (`{cheats}/{core}/{stem}.cht`), RetroArch's (version 2)
  `{retroarch}/cheats/{core}/{stem}.cht`, the plain folder's (version 2) beside the game
  (`{out}/{dat_name}/{stem}/{stem}.cht`, no core needed). `cheats::retroarch_file` picks
  the file: an edited one, then libretro's, then any `.cht`.
- *What it carries* has *Cheats* (`Carry.cheats`, `#carry-cheats`); collections carry it.
- Game Repo Go: `PlanAsk.cheats`; Settings › Saves has *Cheats* (`#set-cheats`, on by
  default), and the place `cheats` is RetroArch's `cheat_database_path` from
  `retroarch.cfg`, else `cheats/` beside it (`saves::RetroArch.cheats`). `keep_theirs`
  leaves a cheat file Go didn't put there alone and says so in the plan's notes.
- Not in this part: the emulators of their own (PCSX2, PPSSPP, Azahar, Eden, DuckStation,
  Dolphin; they need D197's code lists turned into their formats) and the cards (Knulli,
  muOS, ROCKNIX: where their RetroArch keeps cheats isn't checked yet, so their layouts
  have no `cheats` entry).
- Tests: `export.rs` (a game's cheats go in its core's folder, named after its file);
  `device` (a cheat file Go didn't put there is kept); `saves.rs` (the cheats folder read
  from `retroarch.cfg`).

### Patches notes, part 3: ROM patches (built 2026-10-31)

D201–D203 for ROM patches, in `desktop/core/src/rompatch.rs`, `patches.rs` and `web/ui/patches.js`:
- `rompatch`: IPS (an `EOF` that's really an offset is read as one; the size to cut to),
  IPS32, UPS (both ways), BPS, PPF 1–3 (the block check, undo data skipped, `FILE_ID.DIZ`
  kept as its words) and VCDIFF with RFC 3284's default code table and address cache, the
  windows' Adler-32 (xdelta3's) checked. `info` gives the sizes and CRC32s a patch says
  it's for; `apply` refuses another file. A patch made for a ROM without its copier header
  is applied after the header (`patches::apply_all`), which is put back.
- `patches`: the index's `patches` and `patch_folders` (a schema step), synced with
  `meta::sync` as cheats are. `read_files` takes files, folders and ZIPs (taken out into
  `<data dir>/patch-import/`), pairs each by its source CRC32 (or headerless CRC32) with a
  file you have (*sure*), else by the patch's or the ZIP's name (*likely*), and guesses the
  kind, language, version and author (`guess`). `plan` (kind `patches`) copies them and
  their readmes (`<patch>.txt`) into the game's `patches/` with `patches.json`.
- *Apply* (`apply_plan`, kind `patch`): the patches applied in memory first, then an
  Organise op `patch` (the source, read from its ZIP when it's in one; `names[0]` the
  member when the copy is zipped, the rest the patches in order) writes the copy beside the
  game; `patches::after` adds it to the custom DAT with `variants::add` (`cloneof` the
  game) and writes `patched` (original, its SHA-1, the patches) in its `game.json`; Undo
  removes the copy and takes it out of the custom DAT. The original's `patches.json` lists
  the copy under `applied`. `variant_name` composes the name: the game's, then
  *English Translated* / *<Language> Translated* / *Hack* / *Bug Fix* / *Restoration*, then
  the patch's title and version.
- The page: tabs *ROM patches*, *Texture packs*, *PC mods* (the last two say they're to
  come); the shelf lists patches (filter by system, game, kind, language, applied), the
  panel and `#/patches/<key>` show the game's patches with *Apply…* (several in an
  order, the copy's name), *Edit details…*, *Remove* (kept in `patches/.removed/`). The
  game page has a *Patches* section.
- Not in this part: a disc game's patches (a track of a CHD: they say so), xdelta patches
  with secondary compression (kept, not applied: no `xdelta3` step yet), *Apply again*
  for a patch's new version, dropping patches on a game's page.
- Tests: `rompatch.rs` (each format, both CRCs, another file refused, the code table, a
  VCDIFF of every instruction and cache mode), `patches.rs` (guessing, naming, a header,
  and a patch paired, brought in, applied as a variant and undone); `desktop_page.py`'s
  `patches` part.

### Patches notes, part 4: texture packs (built 2026-10-31)

D204 on this computer, in `desktop/core/src/textures.rs` and `web/ui/textures.js`:
- Each save profile (`desktop/wire/saves/*.json`) has `textures`, by system or `*`, with
  the tokens `{id}` (the game's ID from `gameid`), `{id_nodash}`, `{stem}` (the game's
  file name) and `{pack}`, and `textures_setting`, the setting that turns packs on as the
  emulator names it. RetroArch's are NES (Mesen's `system/HdPacks/{stem}/`) and N64
  (`system/Mupen64plus/cache/`); `emulators_for` lists a system's.
- *Add a texture pack…* (`import_plan`, kind `textures`): an archive (ZIP, 7z, RAR) or a
  folder into the game's `patches/textures/`, hardlinked or copied (`link`), or moved;
  a game with no library folder gets one (`patches::folder_for`). `patches.json`'s
  `textures` keeps each pack's title, version, the emulator it's likely for and the
  game's ID.
- *Install into an emulator…* (`install_plan`, kind `textures_install`): an archive is
  unpacked into `<data dir>/textures-staging/<id>/` (kept a day, for the planned change
  to run from), its lone top folder dropped (`pack_files`), and each file
  linked into the emulator's folder at the expanded path; Undo removes them. The
  emulator's folder is asked in the dialog and kept in config.json `emulator_dirs`
  (Settings › Emulators, as D204 says, is not built: the dialog is where it's set).
  `patches.json` records where it went (`installed`).
- The page's *Texture packs* tab is a shelf of every game's packs (filter by system,
  game, installed); the panel and `#/patches/<key>` show a game's packs with *Install
  into an emulator…* and *Remove* (kept in `patches/textures/.removed/`).
- Not in this part: packs on Game Repo Go devices and cards (D204's first two points),
  removing what was installed other than by Undo, and Eden's and Cemu's packs that need
  their own folder layouts checked against real packs.
- Tests: `textures.rs` (each emulator's path, a pack brought in, installed into a
  RetroArch folder and undone); `desktop_page.py`'s `textures` part.

### Patches notes, part 5: PC mods (built 2026-10-31)

D205 on this computer, in `desktop/core/src/mods.rs` and `web/ui/mods.js`:
- A PC game's mods are in its metadata folder, `_library/games/pc/<id>/patches/mods/`
  (not the game's own `PC/` folder, whose files `game.json` lists), each with a readme
  found beside it kept as `<mod>.readme.txt`. `patches.json`'s `mods` keeps each one's
  `Details` (title, author, version, url, notes, `how`, `folder`, `inside`, `on`), its
  `order`, and where it was installed.
- *Add a mod…* (`import_plan`, kind `mods`): how it goes in is guessed (an archive or a
  folder into the game's folder and ticked; an `.exe`, `.msi`, `.bat` a file to run; else
  by hand), and an archive's lone top folder named like it is `inside`, left out of where
  its files go. *Edit details…* and the panel change them at once (not a change); a
  folder of the game's must stay inside it.
- *Install the ticked mods…* (`install_plan`, kind `mods_install`): only where the PC
  game's `game.json` `installed` says (set from the tab with `pc_update`), never the
  library's copy. Archives are unpacked into `<data dir>/mods-staging/` (kept a day);
  each place gets the last mod's file in the order; a file already there gets an `aside`
  step first (set aside in the install's `.gamerepo-set-aside/<change>/`), so Undo puts
  the game back as it was. Files to run and mods by hand are said in the preview, not
  done.
- Not in this part: Game Repo Go applying a game's ticked mods after installing it, with
  `.gamerepo-mods/` (D205's device half), and texture packs on devices and cards (D204):
  part 6. Steam Workshop and Nexus mods come in as their downloads do.
- Tests: `mods.rs` (a mod and an installer brought in, guessed, ordered, installed over
  the game and undone, then into a folder of the game's, removed); `desktop_page.py`'s
  `mods` part.

### Patches notes, part 6: on devices (built 2026-11-01)

D204 and D205 on Game Repo Go, in `desktop/serve/src/plans.rs`, `desktop/device/src/app.rs`
and `desktop/core/src/{textures,mods}.rs`:
- `PlanAsk` has `textures` (the emulators whose folders the device knows) and `mods`.
  Go's Settings has *Put each game's texture packs here with it* (`textures`, off: they're
  big) and, for PC games, *Install PC games with their ticked mods* (`mods`, on). With
  `textures` on, each built-in profile with `textures` gives the device a place
  `textures-<id>`: its folder from Settings › Saves (`save_folders`), else where it
  usually is (`saves::folder_of`), RetroArch's beside its settings file.
- The server (`plans::textures`) adds each game's packs (`textures::device_packs`) for the
  emulator its details name, else the first the device has: a folder's files as they
  are, an archive unpacked by the `Unpacker` as PC games' are (its lone top folder left
  out, `strip_lone_top`; the game waits while it's unpacked), at the profile's path
  (`textures::device_path`, the game's file name on the device for `{stem}`, its ID from
  `gameid`). Role `texture`, with the game's key, so they go when the game is removed.
- A PC game's ticked mods that go in by themselves (`mods::device_mods`, in order) are
  laid over its files in the plan: a mod's file takes the place of the game's at the same
  path (`mods::device_path`: `inside` left out, `folder` in front). So the device writes
  the modded game once; a mod is taken off by installing the game again with it unticked
  (`.gamerepo-mods/` backups weren't needed for this).
- The server now serves a game folder's `patches/` (`files::library_allows`).
- Not in this part: texture packs on cards and drives (an export layout's own `textures`
  place, with the archive unpacked by the export), mods on a game already installed.
- Tests: `serve/tests/client.rs`
  `texture_packs_go_into_an_emulators_folder_and_pc_games_get_their_ticked_mods`.

### Mods on installed games, putting a game back, FOMOD and Nexus Mods (D207–D213)

Jerred, 2026-11-01 11:47, after part 6: how would mods go onto a game that's already
installed, and does ModDB or Nexus Mods have a format for it? Then, 11:51: yes, plan it,
keeping in mind that most mods have no FOMOD and no plain "copy over the game's folder" step
and are installed by hand, and being able to put an installed game back as it was, after
mods put in by hand or by Game Repo, would be a nice feature.

Neither site has a format of its own: a mod is an archive (zip, 7z, rar) or, on ModDB, often
an installer. The one common standard is FOMOD (`fomod/ModuleConfig.xml`, with `info.xml`),
an installer's steps, choices and file lists, which Vortex and Mod Organizer 2 both follow.
Nexus Mods has an API (a personal key; direct downloads for Premium members, the site's
*Mod Manager Download* button and an `nxm://` link for the rest); ModDB has none.
Thunderstore (Unity games through BepInEx) has `manifest.json` and an open API.

D207–D213 are Claude's defaults, followed unless Jerred says otherwise. The core idea:
Game Repo already knows every file of an installed game as it was installed (Game Repo Go's
record has each one's size and SHA-1, D93; the library's copy is the original), so it can
tell what changed, whoever changed it, and put the game back from the library without
having kept a backup of anything. Built in five pull requests, in this order: putting a game
back (D207–D208); mods on an installed game (D209); mods by hand, recorded (D210); FOMOD and
the common layouts (D211); Nexus Mods (D212).

**D207 Check a game against how it was installed.** On Game Repo Go (Windows, the Steam
Deck), an installed PC game's page gets *Check the game's files*: each file is compared with
the record (size first, then SHA-1 when the size and time say it may differ), and the game is
shown as *As installed*, *With mods from Game Repo* (every change is a ticked mod's, D209),
or *Changed* with three lists: files changed, files added, files missing. Each file changed
or added by a mod Game Repo put in is named with that mod. Folders a game writes to as it's
played are left out: the save profiles' PC paths (D180) and a game's own list of them
(`keep`, below), plus logs, `*.log`, shader caches and crash dumps, so a game that's only
been played reads *As installed*. On this computer, a PC game pointed at where it's
installed (Phase 4, `game.json` `installed`) is checked the same way against the library's
copy.

**D208 Put the game back.** *Put the game back as it was installed…* shows the three lists,
each file ticked, and then:
- a file changed or missing is fetched again from the library (Go asks the server for the
  game's plan with no mods, D205 part 6, and takes only the files whose SHA-1 differs);
- a file added is moved into `.gamerepo-mods/put-aside/<when>/` in the game's folder, never
  deleted, so a save or a setting the game made that wasn't left out above can be had back
  (*Put aside* lists them, *Empty* deletes them, and anything there more than 30 days is
  offered for deleting);
- an unticked file stays as it is, and is remembered as the game's own (`keep` in
  `.gamerepo-mods/state.json`), so it isn't listed again.
Mods Game Repo put in are unticked on the game after this (they can be ticked again, D209).
On this computer it's an Organise change with Undo: changed files set aside and copied from
the library, added files set aside. A game Steam or GOG Galaxy installed, not Game Repo,
has no record: its page offers *Take a record now* (the files as they are, the baseline from
then on) and points to Steam's *Verify integrity of game files* or Galaxy's *Verify / Repair*
to get the files themselves back.

**D209 Mods on a game already installed.** On Go, an installed PC game's page lists its
mods from the library (the same order and ticks as Game Repo's Mods tab, the ticks this
device's own). *Apply* works out what the folder should be, the game's files with the ticked
mods laid over them in order (the server's plan, as part 6 builds it), and changes only what
differs: a file a ticked mod gives is fetched, a file only an unticked mod gave is taken
away (or brought back from the library, if the game had one there). `.gamerepo-mods/state.json`
keeps which mod last wrote each file, so the page says which mod a file is from. A file that
was changed by hand since (its SHA-1 not the record's or a mod's) is never overwritten
without asking: *Changed since: replace it, or keep yours?* When a game's update (Steam,
GOG, or a new copy in the library) replaces files, Go sees the record and the folder differ
on the next check and offers *Apply the mods again*. On this computer, *Install the ticked
mods…* (part 5) gets the same: unticking a mod and installing again takes its files off.

**D210 Mods put in by hand, recorded.** Most mods need steps a person follows (a readme, a
patcher to run, files moved into several places, an `.ini` line changed). Game Repo doesn't
guess those. A mod whose how is *By hand* or *A file to run* gets, on Go and on this
computer:
- its readme and notes shown beside the game's folder, with *Open the game's folder* and
  *Open the mod* (the archive unpacked into a folder of its own to copy from);
- *I've installed it*: the game is checked (D207) and what changed since the last check is
  recorded as that mod's: its files changed, added and taken away. From then on the check
  names that mod for them, *Put the game back* can take off only that mod (its files back
  from the library or the mod before it, its added files put aside), and removing it is as
  safe as removing one Game Repo put in;
- *Keep these files in the library* (optional, per mod): the recorded files are sent to the
  library as a mod of its own (`how` *Into the game's folder*, its source the hand-installed
  mod), so other devices get it with D205/D209 and no steps. Go sends them as save sync sends
  saves (D181, the server writing what a device sends with its token), Game Repo copies them from the folder.
  Everything else stays by hand.
A mod changed by hand later (a setting edited) is recorded again with *I've changed it*.

**D211 FOMOD, and the layouts that are common.** When a mod brought in has
`fomod/ModuleConfig.xml`, *Add a mod…* reads it: its install steps, groups and options
(*Required*, *Recommended*, *Optional*, *Not usable*), each option's picture and text, its
files and folders with destinations and priorities, condition flags, and installs that
depend on flags or on files in the game's folder. Its choices are asked once in a dialog
like the installer's, kept in the mod's details (`fomod`), and the files to put in are worked
out from them, so the mod becomes *Into the game's folder* with its own file list; *Change
the choices…* asks again. Conditions on another plugin being active (Bethesda games) are
asked as a question, not looked up. Without a FOMOD, the guess (part 5) learns the common
layouts: an archive whose top folder is `Data/` (Bethesda games), `BepInEx/` or `plugins/`
(Unity games, BepInEx's own loader included), `MelonLoader/`, `Mods/` or `mods/`, `bin/`, a
lone `.pak` or `.esp`, and files named like files already in the game's folder (they go where
those are). A mod none of these fits stays *By hand* (D210). `info.xml`'s name, author,
version and web address fill the details.

**D212 Nexus Mods.** Settings › Sources gets a Nexus Mods personal API key (kept with the other
sources' keys, D8; tested with *Check*). With it:
- a mod's web address from Nexus (pasted, or in its details) fills its title, author,
  version, summary and picture, and the mod is checked for a newer version each week (shown
  on the game and in the Mods tab, never fetched by itself);
- *Get it from Nexus…* lists the mod's files; a Premium member's key downloads one straight
  into the game's mods; for the rest, Game Repo opens the file's page and takes the download
  the site's *Mod Manager Download* hands over, as the `nxm://` link handler on Windows
  (Settings asks before taking that link from Vortex or Mod Organizer);
- Nexus asks apps that use its API to be registered: Game Repo asks for its own
  application name before this is built, and until then, Nexus mods come in as downloads do.
*Left out (Jerred, 2026-11-01, on the decision card): Nexus Mods' API isn't built. Nexus mods
come in as other downloads do, and a FOMOD in one is read as D211 says.*
ModDB has no API: a ModDB address is kept with the mod, *Open on ModDB* goes to it, and its
files come in as downloads do. Thunderstore is left for later (below).

**D213 What's left out for now.** Mod managers' own setups (Vortex's deployment, Mod
Organizer 2's virtual folders and profiles) and load-order files (`plugins.txt`, LOOT);
running a mod's installer or patcher (Game Repo never runs one, D205); Steam Workshop items
(Steam installs those); Thunderstore and r2modman's profiles; putting back a game on Android
(no PC games there); and checking a game while it's running (Go says to close it first).

### Mods on installed games notes, part 1: checking a game and putting it back (built 2026-11-01)

D207–D208, in `desktop/wire/src/gamefiles.rs` (the check both apps use),
`desktop/device/src/pcfiles.rs` (Game Repo Go), `desktop/core/src/mods.rs` (Game Repo) and
the pages `web/client/game.js` and `web/ui/mods.js`:
- `gamefiles::check` walks the game's folder (Game Repo's own `.gamerepo-*` folders left
  out) and compares it with the files as installed, paths ignoring case: a size that
  differs is a change; the same size is read for its SHA-1, kept in
  `.gamerepo-mods/state.json`'s `seen` with the size and time (nanoseconds) and when it
  was read, so a later check reads again only what changed (and a file read within two
  seconds of its time, as a change in the same tick of the clock keeps its time). Files the game makes as it's played aren't listed
  (`made_by_playing`: logs, crash dumps, shader caches, `.tmp`; counted as `played`);
  files in `keep` are counted as `kept`, whether added, changed or gone.
- Game Repo Go: an installed PC game's page has *Its files*: *Check the game's files*
  (`pc_check`, against the record) and *Put it back as it was installed* (`pc_put_back`,
  with the unticked files as `leave`). Putting back asks the server for the game's plan
  with no mods; the changed files' SHA-1s are cleared in the record so they're fetched;
  the files left are taken out of the plan and kept; what was added, and a file only a
  mod gave, are moved into `.gamerepo-mods/put-aside/<when>/` (`put_file_aside`); *Empty*
  (`pc_empty_aside`) deletes them. Removing the game takes `state.json` with it, and
  leaves what was put aside, as the user's.
- Game Repo: the PC mods panel has *Check the game's files…* (`mods_check`) once the game
  is installed on this computer, against the library's unpacked copy (`extracted/`, its
  lone top folder left out when the installed folder doesn't have it; the library's
  files' SHA-1s kept in `state.json`'s `library`); *Put it back…* (`mods_put_back`) is an
  Organise change, kind `pc_put_back`: a changed file set aside and copied from the
  library, a gone one copied, an added one set aside, so Undo puts it as it was. A game
  with only an installer in the library is asked to be unpacked first.
- Not in this part: telling a mod Game Repo put in from a change by hand (part 2, D209);
  *Take a record now* for a game Steam or GOG installed (Game Repo checks against the
  library's copy, which serves the same end when the library has one); the 30-day offer
  to empty what was put aside.
- Tests: `wire` `gamefiles` (a check: changed, added, gone, played, kept, put aside),
  `serve/tests/client.rs` `an_installed_pc_game_is_checked_and_put_back_as_the_library_has_it`,
  `core` `mods` `an_installed_game_is_checked_against_the_librarys_copy_and_put_back_with_undo`,
  `client_page.py` (Zeta's files) and `desktop_page.py`'s `mods` part.

### Mods on installed games notes, part 2: mods on a game already installed (built 2026-11-01)

D209, in `desktop/device/src/pcfiles.rs`, `desktop/serve/src/{plans,lib}.rs`,
`desktop/core/src/mods.rs` and the pages:
- The server's game details (`GET /v1/games/<key>`) list a PC game's mods in order
  (`mods::all_mods`: name, title, version, how, ticked, `goes_in`). `PlanAsk.mod_picks` gives
  a device's own mods for a game in place of the library's ticks; each file a mod gives
  carries its name in the plan (`File.from`).
- Game Repo Go notes what mods each PC game has as its files go in (`note_mods`, in
  `.gamerepo-mods/state.json`: `mods` in order, `owners` each file's mod), so the page
  shows *In it now* without reading the files (`pc_mods_in`). *Its mods* on an installed
  PC game's page ticks them for this device, and *Apply* (`pc_apply_mods`) asks for the
  game's plan with them and lets `add_planned` fetch only what differs from the record;
  files no mod gives any more are taken away (one changed by hand and replaced is put
  aside instead). A file changed by hand since, that the mods would change or take away,
  stops it until it's answered (`ask`: *Keep mine* or *Replace it*); a kept file is the
  game's own from then on, and neither *Apply* nor *Put it back* touches one.
- Game Repo: an installed mod has *Take it off…* (`mods_uninstall`, an Organise change):
  its files set aside, and each file it had replaced put back from another installed mod
  earlier in the order, else the library's unpacked copy, else the game's own file the
  install set aside (the first kept); a file a later mod gives too is left as it is.
- Not in this part: telling, on a check, that a game's update (Steam, GOG, a new copy in
  the library) replaced modded files, to offer *Apply* again (*Apply* puts the mods back
  in whenever it's pressed).
- Tests: `serve/tests/client.rs` (the put-back test goes on to apply a mod, keep a file
  changed by hand, take the mod off), `core` `mods` (taken off from a folder of the game's
  and from the game's folder, then undone), `client_page.py` (Zeta's mod ticked on the
  device) and `desktop_page.py`'s `mods` part.

### Mods on installed games notes, part 3: mods put in by hand, recorded (built 2026-11-01)

D210, in `desktop/wire/src/gamefiles.rs`, `desktop/device/src/pcfiles.rs`,
`desktop/core/src/mods.rs`, `desktop/serve/src/saves.rs` and the pages:
- `.gamerepo-mods/state.json` now holds only what the user did (`keep`, the mods, `hand`);
  what a check reads (`seen`, `library`) is in `seen.json` beside it, so `state.json`
  changes only on a press and Game Repo's Undo can put it back.
- *I've installed it* (`pc_record_hand` on Go, `mods_record` here) records what differs from
  the files as installed, with the other recorded mods laid over them, as the mod's
  `Footprint` (`hand` in `state.json`: its files changed or added with their SHA-1s, those
  it took away, when). A check lays every footprint over the files as installed, so they
  aren't changes, and names the mods (`hand`; a changed file of one, in `owners`). *I've
  changed it* records it afresh. Recording when nothing changed is refused.
- *Take it off* is *Put it back* with `only` (the mod's name): a check without that
  footprint (`check_without`), its paths alone put back. On Go the game's plan is asked with
  the mods Go put in (`state.json`'s `mods`), so only the mod's own files are fetched; here
  it's an Organise change (kind `pc_put_back`) whose last step writes `state.json` without
  it. Putting the whole game back takes every recorded mod with it. *Apply* (D209) asks
  before changing a file a recorded mod gave, and one replaced leaves its footprint.
- *Keep these files in the library*: here the files are copied from where the game is
  installed (`keep_hand`); Go sends each to `/v1/saves/blob/<sha1>` as saves are, then
  `POST /v1/mods/keep` (`KeepAsk`, answered without the index), and the server copies them
  in. Either way `mods::keep_recorded` writes them as `<mod> (as installed)` in the game's
  mods folder, *Into the game's folder*, not ticked, its notes saying where and when. A
  file changed since it was recorded stops it (*I've changed it* first).
- Game Repo's check now lays the mods it installed (`installed.to` this folder) over the
  library's copy, so they aren't changes either; *Put it back…* here leaves them in (their
  own *Take it off…* takes them out, D209), unlike Go's, which puts the game back with no
  mods (D208). A file whose source isn't there (a recorded mod's, its own copy not kept)
  is left and listed as `skipped`.
- The pages: a mod *By hand* or *A file to run* gets its notes and readme, *I've installed
  it*, then *I've changed it*, *Take it off* and *Keep these files in the library*; Game
  Repo adds *Open the game's folder* and *Show the mod*. Go shows the game's folder's path
  (it has no file browser to open); the server's game details give each mod's readme (its
  first 20,000 characters). On Go's page the ticks list only mods that go in by themselves.
- Not in this part: Go fetching a mod to copy from (*Open the mod*): a mod by hand is
  copied from the library's own folder or a download; the PC mods tab's *Installed* column
  still counts only mods Game Repo installed.
- Tests: `wire` `gamefiles` (recorded, then no change), `core` `mods` (recorded, kept,
  taken off and undone), `serve/tests/client.rs` (recorded on Go, sent to the library,
  taken off, then the kept copy applied), `client_page.py` (Hand Patch) and
  `desktop_page.py`'s `mods` part.

### Mods on installed games notes, part 4: FOMOD installers and the common layouts (built 2026-11-01)

D211, in `desktop/core/src/fomod.rs` (new), `desktop/core/src/mods.rs`,
`desktop/serve/src/{plans,lib}.rs` and the pages:
- `fomod.rs` reads `fomod/ModuleConfig.xml` (UTF-16 with or without its mark, or UTF-8;
  its XML declaration left out) into steps, groups, options, required files and
  conditional files, with the `order` each has (Ascending by name unless Explicit), and
  `info.xml`. `Fomod::resolve(choices, here)` works the choices through in order: a step is
  shown when its `visible` conditions hold with the flags set so far; each option's type is
  fixed or the first pattern whose conditions hold; a group's picks are those chosen (a
  Required option always, a Not usable one never), else the defaults (Required and
  Recommended; the first usable for *pick one* and *at least one*; every option for *all*);
  the picked options set their flags and give their files; then the conditional files
  whose conditions hold. Files are sorted by `priority` (then as given), so a later one
  wins. A file's destination that's empty or ends in a slash takes the file's own name.
  Conditions on another mod's file (`fileDependency`) are the questions the page asks
  (*There and active*, *There, not active*, *Not there*), answered by default from whether
  the file is in the game's folder; game and mod manager versions are taken as met.
- A mod's details keep `fomod` (it has one, in its `inside` folder), `choices` (none: not
  chosen yet, so it doesn't go in) and `files` (the `Put`s the choices give). `device_paths`
  maps each of the mod's files through them (`fomod::places`: a file, or a folder and
  what's in it), with a rank; the install here (`mod_files`) and the server's plans put the
  files in rank order, so the later one wins where two land on one place. A FOMOD that
  asks nothing has its files worked out on *Add a mod…*.
- *Add a mod…* (`import_plan`) looks at the mod's files (`layout`): a FOMOD (its folder,
  `info.xml`'s name, author, version, web address and description into the details; into
  the game's `Data/` when it names Bethesda plugins or archives or the game has
  `Data/*.esm`); else folders the files are wrapped in are left out (a lone top folder that
  isn't one of the layouts' own), and the top says where it goes (`guess_tops`): `Data/`,
  `BepInEx/`, `MelonLoader/`, `Mods/`, `bin/` into the game's folder; `plugins/` into
  `BepInEx/`; Bethesda plugins and archives, or only `textures/`, `meshes/` and the like,
  into `Data/`; `.pak` files into the folder with the game's own (`~mods` in a `Paks`
  folder); files named like the game's into the folder they're in; anything else *By
  hand* (it was *Into the game's folder* for any archive before).
- The page: a mod with a FOMOD says so on its card, unticked until *Choose its options…*
  (`mods_fomod`, `mods_fomod_choose`) has been answered: a dialog with the questions, then
  each visible step's groups (radio buttons for *pick one*, ticks for the rest; Required and
  Not usable fixed), each option's description, type and picture (read out of the archive
  once into the mods folder's `.fomod/<mod>/`, served from the library), Back and Next,
  each change worked through again by the backend. *Change the choices…* asks again.
  Game Repo Go lists such a mod as one to choose in Game Repo first.
- Not in this part: FOMOD C# scripts (`script.cs`, never run); `fileDependency` read from a
  game's load order (asked instead); a mod's FOMOD read on Go (the choices are the
  library's, made in Game Repo).
- Tests: `core` `fomod` (read in UTF-16, defaults, a step shown by a flag, an option's type
  by a file's state, priorities, where files go), `core` `mods` (a FOMOD mod brought in,
  chosen and installed into `Data/`, and the same places for a device; the common layouts)
  and `desktop_page.py`'s `mods` part (Better Sky chosen in two steps and installed).

### Maps and Guides: Atlas packs (D214–D223)

Jerred, 2026-11-19 01:08: build Game Repo's side of the *Atlas pack contract for Game Repo*
(draft 1, 2026-11-18, a claude.ai doc written by the Atlas project:
https://claude.ai/artifact/JdjydkxKuTJiENzxAJeYbB; the plan it comes from, *Atlas and Game
Repo: integration plan*, is https://claude.ai/artifact/TdjsAN7ZLTqTjXCn8UWmCA). Atlas shows a
game's maps, guides and wiki pages; Atlas Importer reads them from a site and writes a
`.atlaspack` file per game and site. The two families of apps meet at that file only.
Game Repo keeps packs, shows a card for each, links each to a game and sends them to
devices. It never opens a map and never changes a pack.

The contract marks each part by how firm it is. The pack file as it is today (format 6) is
fixed; format 7 (names, small map pictures, the game a pack is for), the published pack
code, the Importer keeping packs up to date in Game Repo's folder, and putting a pack into
Atlas's packs folder on Windows and Linux have an agreed shape; the Android hand-over,
starting Atlas on a game, guidebook packs and your data beside a pack are draft or open.
D214–D223 build what's fixed or agreed, and read every field leniently so a renamed field
in format 7 costs one line. They're Claude's defaults for Jerred's ask, followed unless he
says otherwise.

**D214 What's built now, in two pull requests.** Part 1, the Maps and Guides section in
Game Repo (the plan's G1): the pack reader, the folder and its record, noticing packs that
change, linking a pack to a game with the file moved to match, importing packs, the page
with a card for each, a game's packs on its page, and *Open in Atlas*. Part 2, packs on
devices (G2) for Windows and Linux (the Steam Deck included): Game Repo Server's plan gains
a game's packs, and Game Repo Go puts them into Atlas's packs folder. Left for later, each
until its part of the contract is final: guidebooks (G3, Atlas block A8), starting Atlas
beside a game on a device (G4, A7 and trial T3), your data beside a pack (G5, A10), and
handing a pack to Atlas on Android (trial T2) (D223).

**D215 The pack reader, in place of Atlas's pack code until it's published.** The contract
asks Game Repo to read packs with Atlas's own `atlas-pack` crate (block A3, a git dependency
pinned to an Atlas release tag). It isn't published yet, so `desktop/core/src/atlaspack.rs`
is a small reader with the surface the crate will have, and is replaced by the crate when A3
tags a release (the crate's `docs/pack-file-format.md` is then the reference for names; the
tag goes into `vendor.yml`'s vendored crates too):
- `FORMAT` (`atlas-pack-file`), `NEWEST` (7, the newest format it knows), `EXTENSION`
  (`atlaspack`);
- `read_description(path)`: the first entry must be `atlaspack.json` (stored or deflated;
  refused when it's larger than 4 MB unpacked), read from the front of the file only, never
  the whole archive. Every field is optional and unknown fields are kept, so a card falls
  back to `title`, `source.importer.title` and `contents` for a format 6 pack. `version`
  absent is read as 1;
- `read_preview(path, name)`: one small picture named in the description (`cover`, a map's
  `preview`), found by walking the entries right behind the description, else through the
  archive's central directory; only names the description gives and under `preview/`, at
  most 4 MB, JPEG only;
- three plain sentences for a file that's wrong, shown as they are: *This isn't a pack
  file.* / *This pack needs a newer Game Repo: it's format N, written by <exportedBy name
  and version>; this Game Repo reads up to format 7.* / *This pack's description is
  damaged: <what>.* A pack that can't be read is never deleted or changed: its card says
  why, it stays where it is, and it's still sent on as it is (the Atlas on the device may be
  newer).
Nothing inside a pack is unpacked to disk by its own names: a preview is cached under a
name of Game Repo's own (the pack's file, size and time hashed) in the computer's cache,
not the library.

Revised 2026-11-19 ("Maps and Guides notes, part 3"): Atlas published the crate in block
A3, and the contract now says Game Repo needn't wait for a release: `atlas-pack` is a git
dependency of `gamerepo-core` pinned to commit `5b94dc04d87902442216b49ef255eb136f24f9f8`
of Atlas's main branch, moved to a release tag when Atlas makes one. `atlaspack.rs` is now a
thin layer over it, and the stand-in's surface above is history. The crate's names are
`read_header` and `read_preview`, `FORMAT`, `VERSION` (7) and `EXTENSION`; its errors are
its own sentences (*This file is not an Atlas pack file.*, *This pack file was made by
<app> <version> in a newer format (version N). Install a newer version of Atlas to open
it.*, *This pack file's description is damaged: <what>.*), shown as they are; it takes a
description only with every field a pack always has (`packVersion`, `detail`, `exportedBy`,
`pack`, `source`, `contents`, `images`, `files`, `bytes`), `version` 1 or more, and a small
picture only by a safe `preview/<name>.jpg` name the description lists, right behind the
description, at most 512 KB (not 4 MB).

Revised 2026-11-19 again ("Maps and Guides notes, part 4"): the pin is commit
`60b466624c8601a2b23d26ed3c8c856a0e4999cc`. The crate refuses with a `Refusal` (a sentence
and a kind: `NotAPackFile`, `NewerFormat`, `Damaged`, `CannotOpen`, `NoSuchPicture`); the
newer-format sentence now names no app (*… in a newer format (version N). A newer version
of this app is needed to open it.*), still shown as it is; and a description whose
`packId` isn't 1 to 64 lower case letters, digits, `-` and `_` from a letter or digit is
refused as damaged (*This pack file names a game id that cannot be used.*), so Game Repo's
own "no packId" sentence is gone.

Revised 2026-11-19 a third time ("Maps and Guides notes, part 5"): Atlas released 0.23.0, and
`atlas-pack` is now taken by its release tag, `tag = "v0.23.0"` (commit
`e8b42006efb55a4031848cdd73add25514254eea`; the crate's code is the same as at 60b4666).
Game Repo Go's crate takes it too, for D222's revised rule.

Revised 2026-11-19 a fourth time ("Maps and Guides notes, part 7", D224): Atlas released
0.24.0, and both crates take `tag = "v0.24.0"` (commit
`dcf9e54944471267e53c4d4165f66fc4e3a083a9`); the crate's code is the same as v0.23.0's, the
format still 7.

Revised 2026-11-21 a sixth time ("Maps and Guides notes, part 11", D241, the contract's
revisions 44–48): Atlas released 0.26.0, and both crates take `tag = "v0.26.0"` (commit
`0dd1869e5fcc6ed414d00f4c5782bd018a34db0f`). The crate's `VERSION` is 9 (routes, and a map's
own icons kept for the person's own use), with `Counts::type_pictures` and
`MineFacts::routes`; its dependencies are as v0.25.0's, so only the lock's source line moved.
`atlaspack::READER` names the release, and the index's descriptions are read again once.

Revised 2026-11-23 a seventh time ("Maps and Guides notes, part 12", D245, the contract's
revision 49): Atlas released 0.29.0, and both crates take `tag = "v0.29.0"` (commit
`78b74dd2ccc84e6d5f008138fe87049ef8f3c4c7`). The crate's `VERSION` is 10 (a magazine's issues,
`write_magazine_pack`, `Origin::Magazines`); its dependencies are as v0.26.0's, so only the
lock's source line moved. `atlaspack::READER` names the release.

Revised 2026-11-20 a fifth time ("Maps and Guides notes, part 9", the contract's revision
42): Atlas released 0.25.0, and both crates take `tag = "v0.25.0"` (commit
`23a883c3808e6fed17fa72f2f3174c6b7bb1b96a`). The crate's `VERSION` is 8 (packs of
guidebooks), it has `Header::origin` and `source.origin`, writes packs of guidebooks
(`write_guidebook_pack`), and needs flate2 1.1.11 (the lock's flate2 moved from 1.1.10,
nothing else). `atlaspack::READER` names the release, and the index's descriptions are read
again once when it changes.

**D216 The folder and the record.** Packs live in the library's `Maps and Guides/` folder,
laid out as the contract says:
```
Maps and Guides/
  <Game title>/
    <Game title> - <Source>.atlaspack
    Guidebooks/                         (D232: published guides, PDF, CBZ or CBR)
  No game yet/
    <Title> - <Source>.atlaspack
  packs.json
```
This folder is the one Atlas Importer's *Keep packs for Game Repo up to date* points at.
`packs.json` is Game Repo's record, keyed by `packId`: each pack's games (Library keys,
`<system>/<name>` or `pc/<id>`; a map serves every version of a game, so a pack can be
linked to the same game on several systems), the picture chosen for it, the file where it
was last seen (a path inside the folder), and when it was added and linked. Which game a
pack belongs to is this record, never the folder; the folder follows the record. The index
keeps each pack file's description (its path, size, modified time, `packId`, the
description, or why it can't be read), so only a file whose size or time changed is read
again.
- Every `.atlaspack` in the folder and the folders inside it is a pack, wherever it is and
  whatever it's named; a file whose name ends in `.part` is a pack still being written and
  is left alone; hidden folders and `Guidebooks/` are skipped. (2026-11-19: Atlas
  Importer's own unfinished file is `<name>.atlas-importer.part`, never shown, read, moved
  or removed, and a title's folder holding one is never removed; "Maps and Guides notes,
  part 4".)
- A pack moved or renamed by hand is found again by its `packId`, and the record's file is
  updated.
- Two files with the same `packId`: the one with the later `pack.updated` is the pack
  (`exportedAt` decides a tie), and the other is shown on the page as *Another copy*, with
  *Remove it…* (set aside, with Undo).
- A pack's game folder is the linked game's title as the Library shows it, its tags left
  out, made safe for Windows; a pack linked to several games stays in the first one's
  folder. A title's folder emptied by a move is removed.

**D217 Noticing packs that change.** Atlas Importer writes packs into the folder in place at
any time. The folder is read again when the app starts, when Maps and Guides is opened, by
*Look again*, and while the app is open by the folder watcher when the library is on a
local drive. A pack whose size or time changed has its description read again and its card
refreshed; its link holds, as it's keyed by `packId`. A pack that disappears drops from the
page; its record stays, so a pack put back is linked again (the contract: a pack removed in
Game Repo stays removed in the Importer).

**D218 Linking a pack to a game.** A pack in `No game yet` (put there by the Importer, or
imported, D220) is matched by `game.title` (format 7), else `title`, compared with the
Library's titles as videos are (D145's titles, D120's comparison), with `game.system` only
narrowing a choice, never proof. A sure match (one title, on one system or several) is
linked and the file moved into the game's folder at once, as one change in History with
Undo (*Linked 3 packs to their games*). Anything else goes on the page's *To review* list
with the closest games offered: pick one and *Link*, or leave it in `No game yet`. Any card
can be linked to another game, linked to a second one, or taken off a game; the file moves
to match, as one change with Undo, and a pack taken off its last game goes back to
`No game yet`. A move on the same drive is a rename; to another drive the file is copied
under a `.part` name and renamed when it's whole, then the old one removed.

**D219 The page.** *Maps and Guides* in the menu under the Library, beside Magazines and
Videos, laid out on the Library's shelf (`web/ui/shelf.js`) as Videos is: grouped by game
title, with search. A card: the cover (`cover`'s picture from the pack, else the picture
chosen for it, else a plain card with a map, guide or wiki mark), the game's title, the
source (`source.name`, else `source.importer.title`), the counts of maps, locations and
guide and wiki pages, the detail (overview, standard, full), the size, how old the content
is (`source.newestPageAt`, *Read 3 days ago*), when it last changed (`pack.updated`), its
games, and *For your own use* when `personalUse` is set. Opening one shows its maps by name
with their small pictures and sizes, and its guides and wikis with their page counts
(format 7; a format 6 pack shows its counts), plus *Open in Atlas*, *Link to a game…*,
*Take off the game*, *Choose a picture…*, *Show in folder* and *Remove…* (set aside, with
Undo). Game Repo never draws a map. A game's page lists its packs (*Maps and guides*), each
with *Open in Atlas*. Packs are never put anywhere public: they're not in exports to a
folder or card, nor in any web page outside the app.

**D220 Importing packs.** The Import page takes `.atlaspack` files too (dropped, or
*Maps and guides…*): each description is read, and the pack is copied (or moved, as the
import's mode says) into `No game yet` under its own name if it has none of the contract's
shape (`<game.title or title> - <source.name or source.importer.title>.atlaspack`), written
as `.part` and renamed, then matched as D218 says. A pack whose `packId` is already kept
replaces it only when it's newer (`pack.updated`, then `exportedAt`), the old file set
aside with Undo; an older or equal one isn't brought in, and the review says why. A pack
that can't be read is still brought in with its sentence (a newer format is not an error
to clean up).

**D221 Open in Atlas.** On this computer Atlas reads packs where they lie, so *Open in
Atlas* starts Atlas with the pack's path: the program set in Settings › Tools (*Atlas*),
else the program Windows opens `.atlaspack` files with (Atlas registers the type). Without
either, the button says Atlas isn't installed. There is no third copy. (Revised
2026-11-19: Atlas takes exactly one argument, the pack's path, and only its Windows
installer registers the type, so elsewhere, with no Atlas set, it says to set it in
Settings › Tools.)

**D222 Packs on devices (part 2).** Game Repo Server adds a game's linked packs to its
plan as files of their own (`role` `pack`, with their size and SHA-1, hashed once and
remembered by size and time) and to its catalogue (each pack's title, source, size, counts
and `personalUse`), for paired devices only, as every file is. A pack Game Repo can't read
is sent as it is. Game Repo Go, on Windows and Linux (the Steam Deck):
- Settings: *Maps and guides for Atlas* (off at first, as packs can be large) and the
  packs folder: `%LOCALAPPDATA%\Atlas\Packs` on Windows; on Linux
  `$XDG_DATA_HOME/Atlas/Packs` (`~/.local/share/Atlas/Packs`) until Atlas block A9 fixes it
  (it can be changed there). Go may make the folder: Atlas finds what's there at its first
  start. Revised 2026-11-19: on Linux Atlas's packs folder is
  `$XDG_DATA_HOME/atlas/packs` (`~/.local/share/atlas/packs`), all lower case, as Atlas's
  block A1 built it (the contract's answer 5); 0.5.72's guess is another folder there, so
  a saved setting of it is taken as the usual folder and the packs Go delivered into it are
  moved ("Maps and Guides notes, part 4").
- A game's page lists its packs with their sizes, each with a tick (all ticked at first);
  installing a game with the setting on brings its ticked packs.
- A pack is downloaded and checked like a game's file, written into the packs folder under
  a name ending in `.part`, and renamed to end in `.atlaspack` (a rename refused while a
  file is held open tried again for about seven seconds, revised 2026-11-19). Go's record of what it
  delivered (`packId`, file name, size, SHA-1, game) lets it replace a newer file of the
  same pack over the old one, and remove the old file once the new one is in place when the
  name changed. Go touches only the pack files it delivered; any other file in the folder
  (Atlas's own index or your data beside a pack) is Atlas's or yours.
- Removing a game from a device leaves its packs (taking them off is an open point of the
  contract, to be agreed by both projects). Android doesn't offer packs until trial T2's
  result is in the contract.

Revised 2026-11-19 ("Maps and Guides notes, part 5"; the contract's new rule for Go, block
A6): Atlas can change a map made in it and write its pack file again where it lies, so a
pack on a device can be newer than the library's. Before Go replaces a pack file on a
device (a newer delivery over its old file, under the same name or another, or in the
folder used before), it reads both descriptions with Atlas's crate and never puts an older
pack over a newer one: `pack.updated` first, then `exportedAt`. The file on the device newer
or as new: it's kept, the download dropped, and Go's record follows it (its size and SHA-1,
and the library's SHA-1 it was kept over, so it's not fetched again); the game's page says
*Newer on this device: kept*, and unticking never takes it out. The one coming newer: it
replaces the file there, even one written again since Go delivered it (a pack Atlas rewrote
is expected now). Either one that can't be read as the pack: the rules above (Go replaces
only a file it delivered, unchanged). Revised again 2026-11-19 ("Maps and Guides notes, part
6"): a newer file on a device stays there and nothing travels back to the library (Jerred's
decision, for now; the contract says first if that changes). And before Go fetches a pack it
doesn't have, a copy of it in the packs folder that Go didn't deliver, as new as the
library's or newer, means Go's isn't fetched (Atlas would show that copy); that copy is never
replaced, moved or removed.

**D223 What's left out for now.** Guidebooks (the `Guidebooks/` folder under a title, their
text, and the guidebook pack Game Repo would make with the crate's writer: draft, block A8;
built 2026-11-20 as D232–D240, "Maps and Guides notes, part 10"),
starting Atlas in the background on a device's game (`--show-pack`, `--show-game`,
`--background`: draft, block A7 and trial T3), the file of your own data beside a pack
(block A10), handing a pack to Atlas on Android (trial T2), a small file of Game Repo's
details beside a pack (not designed), and a lighter copy of a pack for a small device (not
scheduled). Nothing is fetched on account of a pack: the addresses in `source.pages` are
never requested, for a picture, a title or anything else. A newer pack on a device is never carried back
to the library (Jerred, 2026-11-19: nothing to build, for now). Revised 2026-11-19 (D224,
"Maps and Guides notes, part 7"): Atlas 0.24.0 takes the start options, and Game Repo Go's
*Show in Atlas* (`--show-pack`, in front) is built; starting Atlas by itself beside a game,
`--background` and `--show-game` stay out (Jerred's decision and trial T3). Revised
2026-11-21 (D241–D243, "Maps and Guides notes, part 11"): starting Atlas beside a game is
built on Linux, through the game's Steam launch options (the contract's line, with
`--background`), as Jerred decided after trial T3.

### Maps and Guides notes, part 1: the section (built 2026-11-19)

D214–D221 and D223, in `desktop/core/src/atlaspack.rs` (the reader), `desktop/core/src/maps.rs`
(the folder, the record, matching, the changes, the page's data), `api.rs` (the commands, the
job and the watcher), the CLI's `maps` and the page `web/ui/maps.js`:
- `atlaspack.rs` is the stand-in for Atlas's `atlas-pack` crate (D215), with its surface:
  `FORMAT`, `NEWEST` (7), `EXTENSION`, `read_description(path) -> Result<Description,
  PackError>`, `read_preview(path, name)`, and `PackError`'s three sentences (`NotAPack`,
  `Newer { version, by }`, `Damaged(what)`). The description is read from the front of the
  file: the first local header must be `atlaspack.json` (stored or deflated, its CRC
  checked, at most 4 MB), else the central directory is asked only to find that first
  entry's size when the header has a data descriptor. `Description` keeps every field
  optional and the whole JSON in `raw`; `newer()` compares `pack.updated`, then
  `exportedAt`, as instants. A small picture is read only by a name the description gives,
  under `preview/`, JPEG, at most 4 MB. The module says it's replaced by the crate once
  Atlas tags a release.
- `maps.rs`: the folder (`Maps and Guides/`, `No game yet/` made when the page first opens,
  so the Importer can be pointed at it), `packs.json` (`Record`, keyed by `packId`: each
  pack's `games` ({key, title, platform}), `picture`, `file`, `added`, `linked`, and two of
  Game Repo's own, `by_hand` (its link was decided by hand, or an automatic one undone, so
  it's never linked again on its own) and `left` (*Leave it in No game yet*, or taken off
  its last game: off To review); unknown keys kept, written with `config::write_json`).
  The index keeps each file's description (migration "atlas packs", `atlas_packs`: path,
  size, time, `packId`, description or error), so `read_folder` reads only files whose size
  or time changed, and a file gone from one place with one of the same size and time in
  another is taken as moved without reading it again. `sync` makes the `State`: one `Pack`
  for each `packId` (the newer file wins, the others are its `copies`), the files that
  can't be read (with their sentences; a pack without a `packId` is "damaged: it has no
  packId"), and the record brought up to date (a pack moved by hand gets its new `file`;
  written only when it changed and the library is writable).
- Matching (D218): `matches(ix, title, n)` finds the Library's games by their words (every
  word, else any, so a pack titled with an edition still offers the game), one a system,
  compared as videos' titles are (`variants::alike`, now `pub(crate)`); `sure` is the games
  you have whose title is the pack's word for word, `game.system` only narrowing them. A
  sure match is linked by `auto_link_plan`, one Organise change (kind `maps_link`, its
  `dat` the packs and `auto`) moving each file into `folder_for(games)` (the first game's
  title without its tags, made safe for Windows) and writing `packs.json` as a `text` step,
  so Undo puts both back. `link`, `unlink` and their second-game form are the same change
  by hand; a pack taken off its last game goes back to `No game yet`. `after` (called by
  `organise::run` and `undo` for kinds starting `maps_`) removes the title folders a move
  emptied and marks a pack whose link was undone `by_hand`. A move on the same drive is a
  rename; to another drive `organise`'s copy now writes a pack under `<name>.part` (the
  contract's "still being written") and renames it when whole.
- Import (D220): `read_items` reads each `.atlaspack` picked (folders walked; files already
  in the folder left out) into `Item`s, each new, newer (it `replaces` the kept file), the
  same or older (not brought in, said why); a file that can't be read comes in with its
  sentence. `import_plan` (kind `maps_import`) copies (hardlinked on the same drive, or
  always copied, or moved) into `No game yet` under the contract's name when the file's
  own isn't of that shape, and a newer file in place of the kept one, which is set aside
  first. After it runs, `organise_run` links the sure matches as a second change
  (`r.linked`), and the page's Undo undoes that first.
- `api.rs`: `maps` (the page: every card with its games' details, `review` and
  `suggestions` for a pack with no game, the files that can't be read, the folder, `atlas`),
  `maps_sync` (a job, *Reading Maps and Guides*: `sync`, then the sure matches linked as a
  change unless another change is running; read again up to five times while the watcher
  says the folder changed meanwhile), `maps_items` (a job), `maps_plan`, `maps_link`
  (`also` for a second game), `maps_unlink`, `maps_leave`, `maps_picture`, `maps_remove`
  (a pack or another copy set aside, kind `maps_remove`), `maps_open`. The folder watcher
  (D217): `ensure_maps_watch` watches the folder (not on a network drive, not in a library
  that's read only, as the folders with games are watched) and starts `maps_sync` as an
  `auto` job when it settles; `followAutoScans` (`games.js`) refreshes the page and says
  what it linked, with Undo. A pack's small pictures are served as
  `library://~atlas/<n>/<packId>/<its library path>` (n = 0 the cover, n ≥ 1 its n-th map),
  found by `packId` where `packs.json` has it now (a card drawn before its pack moved still
  finds it), read once into `<data>/thumbs/<library id>/atlas/<hash>.jpg` by
  `preview_file`.
- Open in Atlas (D221): `open_in_atlas` starts the program set in Settings › Tools (*atlas*,
  a tool with no download and no version; never one found on the PATH, as another program
  may be called atlas) with the pack's path; without one, the page opens the pack with the
  system's program for `.atlaspack` files (`open_path`). On Windows, when no program is
  registered for `.atlaspack` (`reg query HKCR\.atlaspack`), it says Atlas isn't installed.
- The page (D219): `web/ui/maps.js` on the shelf, grouped by game, filtered by Is (linked,
  To review, left with no game, can't be read, for your own use, has another copy), Game,
  System, Site, Has (maps, guides, wiki pages) and Detail. A card: the picture chosen for
  it, else the pack's cover, else a plain card with a map, guide or wiki mark (the chosen
  picture first, unlike D219's order, so *Choose a picture…* shows on a pack with a cover
  too; it's kept in the folder's hidden `.pictures/`, named by its hash). The panel: its
  facts (site, counts, detail, size, *Read N days ago*, when it changed, *For your own
  use*), the actions, To review's suggestions (*Link*, *Another game…*, *Leave it in No game
  yet*), its games (each with *Take off*), its maps with their small pictures and sizes,
  its guides and wikis with their page counts (a format 6 pack: its counts), its other
  copies (*Another copy*, *Remove it…*), and its file, format and what wrote it. *Look
  again* and *Show the folder* are under ⋯. A game's page has *Maps and guides*
  (`browse::game`'s `maps`), each with *Open in Atlas*. The Import page has a *Maps and
  guides* card (*Maps and guides…*, *A folder…*), and dropped `.atlaspack` files are taken
  for packs. Help, About (DONE, NEXT, the library's layout) and Settings › Tools say so.
- The CLI: `maps [list]`, `maps sync`, `maps import <paths> [--move] [--always-copy]
  [--dry-run]`, `maps link <pack id> <game key> [--also] [--dry-run]`, `maps unlink <pack
  id> [<game key>]`, `maps remove <path below the folder>...`.
- For part 2 (D222), Game Repo Server takes `maps::linked(ix, lib)` (every pack linked to
  a game: `Linked { pack_id, path, size, games, description }`, the folder read again
  first) or `maps::packs_of(ix, lib, key)` (one game's).
- Not in this part: guidebooks (`Guidebooks/` is passed over), packs on devices (part 2),
  and the rest of D223. Undo of a link after `packs.json` was changed by another change
  keeps the newer `packs.json` (as `videos.json` is kept), so the moved file goes back but
  the record holds the later link until the folder is read again.
- Tests: `core` `atlaspack` (a format 6 pack read from its front; format 7's names and
  pictures; not a pack, a wrong first entry, format 8 with its sentence; a description over
  4 MB; a first entry with a data descriptor; the newer of two files), `core` `maps`
  (`packs_are_kept_found_again_and_linked_to_their_games`: format 6 and 7, `.part` files and
  `Guidebooks/` left alone, format 8's sentence, the sure match linked and its file moved,
  a pack moved by hand found again, two files of one pack (the other removed with Undo), a
  picture read into the cache, a second game, another game, taken off to No game yet; `an_automatic_link_undone_goes_to_review_and_packs_are_imported`),
  `tools` (Atlas only where it's set), and `desktop_page.py`'s `maps` part (packs written
  as the Importer would, auto-linked with Undo, To review and Link, linked to another game
  and taken off, the game's page, import with a newer file, the watcher, a pack renamed by
  hand, Open in Atlas with a stand-in program, a pack that can't be read removed).

### Maps and Guides notes, part 2: packs on devices (built 2026-11-19)

D222, in `desktop/serve/src/packs.rs` (the server's side), `desktop/device/src/packs.rs`
(Game Repo Go's), `gamerepo-wire` (`File.pack`, `PlanAsk`'s `packs`, `packs_only` and
`packs_left`, `api::Pack`), `desktop/device/src/app.rs` and `lib.rs`, and the pages
`web/client/packs.js`, `settings.js`, `add.js`, `big.js` and `queue.js`:
- The server: `maps::linked` now also gives a pack linked to a game whose file can't be read
  (a newer format, say: `Linked.error`, its description empty), so it's still sent as it
  is. `packs::of_game` lists a game's packs in `/v1/games/<key>` (`packs`: packId, title,
  source, file, size, maps, locations, guide pages, wiki pages, detail, updated,
  `personal_use`, `error`), reading the folder only when `packs.json` links one of the
  game's keys. `packs::add` puts the asked games' packs in the plan as files of their own:
  place `atlas`, role `pack`, `pack` the packId, the path the file's own name, its size, and
  its SHA-1 from the hashes kept by size and time (`Hashes::known`; one not known yet is
  hashed in the background, as a game's file is). A pack two asked games share is one file
  (`needed_by`); the packs a device unticked (`packs_left`) are left out. Paired devices
  only, as every plan and file is.
- Game Repo Go: Settings › *Maps and guides for Atlas* (`atlas_packs`, off at first) and
  *Atlas's packs folder* (`atlas_folder`; empty is `packs::default_folder`:
  `%LOCALAPPDATA%\Atlas\Packs` on Windows, `$XDG_DATA_HOME/Atlas/Packs` or
  `~/.local/share/Atlas/Packs` on Linux, taken from the environment only when it's the
  device's own user's), with *Use the usual folder*. With it on, the device has the place
  `atlas`, so every plan asks for packs (`ctx`, `prepare`); Go may make the folder.
- A pack comes as a game's file does (resumed, checked against its size and SHA-1), into
  `<name>.atlaspack.part` in the packs folder, its ETag in Go's data (`packs-coming/`, so
  nothing but the pack is written in Atlas's folder), then renamed by `put_in_place`. Go's
  record is `<data>/packs.json`: each `Delivered` pack (packId, file, folder, size, SHA-1,
  games, when) and each game's unticked packIds (`left_out`). A newer file of a pack Go
  delivered is renamed over the old one; when its name changed, the old file is removed once
  the new one is in place, and only if it's still as Go left it. A file of that name Go
  didn't put there is never written over: the pack takes `<name> (2).atlaspack`. Packs are
  put in place after the game's record is saved, so a pack that fails fails the download
  (said in Downloads) and the game stays recorded. Packs are left out of the device's
  `Held` record and On this device, so removing a game leaves its packs.
- A game's page (`packs.js`; on the big screen the panel *Maps and guides…*) lists its packs
  with their sizes and counts, each ticked (all at first), *In Atlas's packs folder* for one
  that's there, *For your own use only*, and a pack Game Repo can't read said so. Ticking
  one on a game the device has queues its packs alone (`pack_tick`, a queue `Item` with
  `packs_only`, `/v1/plans` with `packs_only`); *Download its ticked packs* asks the same
  (`packs_get`). Unticking one takes it out of the folder (`take_off`) when Go delivered it,
  no other game on the device still wants it, and it's unchanged. Download… adds the ticked
  packs to its sum and says where they go (`prepare`'s `packs`); Downloads says *Maps and
  guides for Atlas* for a packs-only download.
- Android: `packs_offered` is false on Android (the build or the shell's kind), so there's
  no place `atlas`, `pack_tick` and `atlas_packs` are refused, and the page hides the
  setting and the list.
- Different from D222 as written: the server lists a game's packs in its details
  (`/v1/games/<key>`), not in the catalogue every device reads in full, as a game's media
  and files are; and it adds them to a plan only when the device asks (`PlanAsk.packs`), so
  a Game Repo Go from before this part, which doesn't know the place `atlas`, gets the plans
  it got before. Ticking and unticking work on a game already installed, too. Start
  downloads… doesn't count packs in its sizes (as it doesn't cheats or texture packs).
  Exports carry no packs (part 1 added none).
- Tests: `core` `maps` (`a_linked_pack_rewritten_in_a_newer_format_is_still_sent_as_it_is`),
  `device` `packs` (`packs_go_into_atlass_folder_whole_and_a_newer_file_replaces_only_gos_own`:
  `.part` then renamed, a newer file under another name replacing the old, a file Go didn't
  put there kept and a pack changed by hand not removed; `atlass_packs_folder_is_where_the_contract_says`),
  `serve` `files` (a pack's file is served, `.pictures/` isn't), `serve` `tests/client.rs`
  (`a_games_packs_of_maps_and_guides_go_into_atlass_packs_folder`: the plan's `pack` file
  with its SHA-1 and none unless asked, the game's packs listed, nothing with the setting
  off, an unticked pack left out, ticked later and unticked on an installed game, a newer
  library file under another name replacing the old, Atlas's own files untouched, removing
  the game leaving its packs), and `client_page.py`'s 13b (Settings off at first with the
  contract's folder, the folder changed, the game's page listing a pack, nothing with the
  setting off, *Download its ticked pack* bringing it whole beside Atlas's own files, untick
  taking it out, Download…'s sum, the big screen's panel, hidden on Android). Made-up packs
  only.

### Maps and Guides notes, part 3: Atlas's own pack code (built 2026-11-19)

The contract changed on 2026-11-19: Atlas's block A3 is merged, with its `atlas-pack` crate
and `docs/pack-file-format.md`, and Game Repo may take the crate before an Atlas release, as
a git dependency pinned to a commit of Atlas's main branch. So the stand-in reader (D215)
is replaced by the crate (D215's revision):
- `desktop/core/Cargo.toml`: `atlas-pack = { git = "https://github.com/DrFlGd/Atlas", rev =
  "5b94dc04d87902442216b49ef255eb136f24f9f8" }`, only in the core (Game Repo Server and Go
  read no pack themselves: the server takes `maps::linked`, and Go copies files it doesn't
  open). `Cargo.lock` takes `zip` 9.7.1 (the crate asks for 9.5.1 or later, with
  `deflate-flate2-zlib-rs`); flate2 keeps C zlib wherever the core has it, so TorrentZips'
  bytes don't change. Game Repo Go's APK and AppImage don't have the core; CI fetches the
  crate from GitHub as it fetches crates.io (the Windows app, and `gamerepo-cli` for the
  tests in every job), and `vendor.yml` vendors it for offline builds (its
  `[source."git+…"]` section in `vendor-config.toml`, checked there). The pinned commit
  moves to a release tag when Atlas tags one.
- `atlaspack.rs`: `read_header(path) -> Result<Description, String>` and
  `read_preview(path, name) -> Result<Vec<u8>, String>` call the crate's and pass its
  sentences on as they are (Game Repo shows the sentence, it doesn't guess); `FORMAT`,
  `VERSION` and `EXTENSION` are the crate's. `Description` stays Game Repo's view of the
  crate's `Header` (made from it as JSON, every field optional, the JSON what the index
  keeps), so a card, the import review and the server read the same fields as before; with
  `newer`, the contract's file name, `is_pack_name` and `card`. The stand-in's own ZIP
  reading (local headers, data descriptors, the central directory, CRC32) and its error
  type are gone, with the tests that tested only them. A description with an empty
  `packId` (the crate takes one) is Game Repo's *This pack file's description is damaged:
  it has no packId.* in the crate's words.
- As built in block A3, followed: `guides` holds one entry at most, and a type the crate
  doesn't know is read as `other`, shown as a guide (on the page, a card's kinds and the
  server's guide pages); `cover` is the first map that has a small picture, so a card's
  cover is found by the name `cover` gives, never taken to be the first map's; nothing is
  keyed on `version` (only a pack with small pictures is version 7, and one without keeps a
  lower number with the other new fields: its maps and pages are shown, its cover and map
  pictures absent); a small picture is at most 512 KB, at most 1,024 listed, read only by a
  safe name the description lists (the crate's checks); `source.name` is the site's name or
  its host name, `game.title` the title the packs were put under, as before.
- Set aside, never where the Importer looks: the Importer reads only pack files, skips
  folders whose names begin with a dot, and knows a pack by its `packId`, so a copy Game
  Repo sets aside must be outside `Maps and Guides/` or in a dot folder. Checked: *Remove…*,
  *Another copy*'s *Remove it…* and an import replacing an older file set the file aside
  into `Maps and Guides/.gamerepo-set-aside/<change>/` (organise's `set_aside` for a file of
  a folder that isn't a folder with games: at its top), a dot folder; a link and its Undo
  are renames, and a move to another drive is written beside its target as `<name>.part`
  (the contract's own "still being written") and renamed; other temporary names end in
  `.gamerepo-tmp` or `.gamerepo-rename`, which aren't pack files. Nothing needed changing;
  a test now holds it.
- Trial T1 settled that Atlas writes no index file beside a pack; Game Repo Go still
  touches only the pack files it delivered.
- Part 1 shipped in 0.5.71 with the stand-in reader, so the index's step *atlas packs read
  again* empties `atlas_packs`, and every pack's description is read again with the crate.
- Tests: `core` `atlaspack` (a pack from before block A3 falling back to its title, site
  and counts, and read back from the index the same; block A3's names and pictures, a
  picture that isn't a JPEG or is over 512 KB, a lower version with the new fields and no
  pictures; a guide type it doesn't know and a name that isn't safe; the crate's sentences
  for not a pack, another format, version 8 and a damaged description; the newer of two
  files), `core` `maps` (the crate's sentences on the page,
  `a_pack_set_aside_is_never_where_atlas_importer_looks`: Remove…, another copy, an import
  replacing an older file, then their Undo, with only the packs themselves outside dot
  folders; `the_cover_is_the_first_map_with_a_picture_and_pages_of_a_type_not_known_are_a_guide`),
  `serve` `tests/client.rs` (a guide pack and a wiki pack), and `desktop_page.py`'s and
  `client_page.py`'s packs, all now written as `docs/pack-file-format.md` says (every field
  a pack always has, one entry of pages, version 7 only with pictures). Made-up packs only.
- For the Atlas side: the crate's sentence for a newer format says to install a newer
  Atlas, which in Game Repo means a newer Game Repo (one with a newer crate); and the
  Importer clearing a `.part` left behind could meet one Game Repo is still writing in a
  move to another drive.

### Maps and Guides notes, part 4: the contract's answers (built 2026-11-19)

The Atlas project answered Game Repo's eight questions (contract rev 31, 2026-11-19) and
merged blocks A1, A2, A4 and A5; the pack code hasn't changed since A1. What changed here:
- The pin: `atlas-pack` at commit `60b466624c8601a2b23d26ed3c8c856a0e4999cc`
  (`desktop/core/Cargo.toml`, `Cargo.lock`'s source line only, `THIRD_PARTY.md`).
  `vendor.yml` names no commit (it vendors whatever the lock pins), so it's unchanged.
- Refusals (answers 1–3): `atlaspack::read_header` and `read_preview` return the crate's
  `Refusal`; Game Repo shows its sentence as it is (the newer-format one now names no app,
  which settles part 3's first question) and keeps its kind beside it: `kind_of` gives
  `not-a-pack-file`, `newer-format`, `damaged`, `cannot-open` or `no-such-picture`, kept in
  the index (`atlas_packs.error_kind`, the index's step *atlas packs refused by kind*, which
  also empties the table so every pack is read again with the new crate), in `Found`, an
  import's `Item` and the page's unreadable files (`error_kind`). A file that can't be
  opened (`cannot-open`: held by another program a moment) isn't remembered by its size and
  time, so it's read again next time. The crate refuses a description without one of the
  fields every pack has (answer 2's list) and a `packId` `is_pack_id` refuses, so Game
  Repo's own *it has no packId* check and sentence are gone: such a pack is still shown as
  damaged, in the crate's words. Packs in the tests carry every always-present field and
  valid packIds; a test removes each such field in turn and tries ids that can't be one.
- Atlas Importer's unfinished files (answer 4, A5's (1)): `<name>.atlas-importer.part`
  (`atlaspack::IMPORTER_PART`, `is_importer_part`). Checked: the folder's walk reads only
  `.atlaspack` names (so neither the sync, *Look again*, the import of a folder or a file
  picked, nor *Remove…*, which takes only pack names, ever meets one); a link's or Undo's
  moves and set-asides move pack files only; "remove an emptied title folder" (`after`)
  and Undo's own folder clean-up remove only empty folders, so a title folder holding one
  stays; the watcher ignores a settled change made only of such files; the automatic link
  waits for a pack in `No game yet` that the Importer is writing again beside it; and
  Game Repo Server never serves one (`files::library_allows`). Game Repo's own
  cross-drive `.part` is safe (answer 4: the Importer clears only its own ending).
- Atlas's packs folder on Linux (answer 5): `packs::default_folder` is
  `$XDG_DATA_HOME/atlas/packs`, else `~/.local/share/atlas/packs`. `old_default_folder` is
  0.5.72's `.../Atlas/Packs` (Linux only): a saved `atlas_folder` equal to it counts as the
  usual folder (`packs_folder_usual`, Settings' *default*), and as Go starts
  (`App::move_old_packs`, in a thread of its own) `packs::move_from` moves each pack in Go's
  record that's in the old folder as Go put it into the folder Go uses now: a rename, else
  a copy as `<name>.part` beside the new file renamed into place and the old one removed; a
  name taken there by a file that isn't Go's gives `<name> (2).atlaspack`. Nothing else in
  the old folder is touched, and the folder itself is left (it may be yours).
- Renames tried again (A5's (3) and the answers' last note): `gamerepo_device::packs::patiently`
  runs a rename (or a removal) again while it fails as a held file's (access denied, a
  sharing or lock violation on Windows, a busy file) for about seven seconds (`PATIENCE`),
  with sleeps from 50 ms doubling to 1 s; any other error returns at once, so tests don't
  wait. Used by Go's delivery and replacement (`put_in_place`, the old file's removal, now
  no longer able to fail a delivery once the new file is in) and the move above, and in the
  core by `organise::rename_file` for a pack: a link's move and its Undo, the cross-drive
  `.part` renamed into place, a pack set aside and put back.
- Open in Atlas (A2): Atlas is started with the pack's path as its one argument (as before;
  the page test now checks there's exactly one). Off Windows nothing registers
  `.atlaspack`, so without Atlas set in Settings › Tools `open_in_atlas` says to set it
  rather than handing the page a path for the system's opener.
- Checked against the rest, nothing to change: Game Repo opens a pack only for each read
  (the crate opens and closes it; Game Repo Server reads one only while sending it to a
  device or hashing it); a pack can grow between versions (it's known by `packId`, and
  Game Repo Server's SHA-1, kept by size and time, and Go's record follow the new file);
  two files of one `packId` are told apart by `pack.updated`, then `exportedAt`, as the
  Importer and Atlas do (answer 6), the other shown as *Another copy*; `NAME (2).atlaspack`
  is fine (answer 6); removing a game from a device leaves its packs (answer 7).
- Tests: `core` `atlaspack` (each kind with its sentence, the newer-format sentence as it
  is, each always-present field missing, packIds that can and can't be), `core` `maps`
  (the kinds on the page and read back from the index, a packId that can't be one;
  `atlas_importers_unfinished_files_are_never_shown_read_moved_or_removed`: not on the
  page or in the index, an automatic link waiting, a title folder kept, Remove… and import
  refusing one, untouched throughout, Open in Atlas off Windows), `device` `packs` (the
  lower-case folder and 0.5.72's, `the_packs_go_put_in_the_old_folder_are_moved_into_atlass_own`,
  `a_rename_refused_while_a_file_is_held_is_tried_again_for_a_while`), `serve` `files`
  (no importer part served) and `tests/client.rs`
  (`go_on_linux_moves_the_packs_it_put_in_the_old_folder_into_atlass_own`: the old setting
  taken as usual, Go's pack moved, another file left), `desktop_page.py` (Open in Atlas
  with one argument, and asking for Atlas when it isn't set) and `client_page.py` (the
  usual folder on Linux). Made-up packs only.
- For the Atlas side: when the Importer replaces a pack where it lies while Game Repo is
  moving it to its game's folder, the Importer's rename lands in the old place and Game
  Repo sees two files of the pack (the newer kept, the other *Another copy* to remove);
  rare, and handled, but a word in the contract on whether the Importer looks the pack up
  again just before its rename would help. And does Atlas take a path ending in
  `.ATLASPACK` (upper case) as a pack's, as Game Repo does?

### Maps and Guides notes, part 5: Atlas 0.23.0 and maps made in Atlas (built 2026-11-19)

The contract changed again on 2026-11-19 (entries after rev 31): Atlas 0.23.0 is released
(tag `v0.23.0`, commit `e8b42006efb55a4031848cdd73add25514254eea`, blocks A1–A6; Atlas
Importer 0.23.0 is the first that writes format 7 packs and keeps them up to date in Maps and
Guides), and block A6 makes maps made in Atlas and by Atlas Map Maker pack files too, with a
new rule for Go. What changed here:
- The tag: `atlas-pack = { git = "https://github.com/DrFlGd/Atlas", tag = "v0.23.0" }` in
  `desktop/core/Cargo.toml` and now `desktop/device/Cargo.toml` too; `Cargo.lock`'s source
  line becomes `?tag=v0.23.0#e8b42006…` and the device crate lists `atlas-pack` (and `zip` for
  its tests), nothing else; `THIRD_PARTY.md` names the tag. The crate's code at the tag is
  the same as at 60b4666 (checked file by file). `vendor.yml`'s check for the git source
  (`git = "https://github.com/DrFlGd/Atlas"` in `vendor-config.toml`) still matches a
  `[source."git+…?tag=v0.23.0"]` section; it already vendors the device crate's
  dependencies, and a change to its `Cargo.toml` starts it.
- Packs from no site (A6 (1)): a map made in Atlas or by Atlas Map Maker comes into
  `No game yet` as `GAME TITLE.atlaspack`; its description names no site (`source.kind`
  `unknown`, no `source.name`, no importer) and says who wrote it in `pack.writtenBy`.
  `Description::made_in` is `pack.writtenBy.name`, else `exportedBy.name`, for a pack that
  names no site and isn't `web-pages` (replaced in part 6 by the contract's rule for the sort
  of a pack); the card, the panel, the import review, a game's page,
  the Site filter, Game Repo Server's game details (`api::Pack.made_in`) and Go's page say
  *Made in Atlas* (or *Made in Atlas Map Maker*) where a site's name would be. The import
  names such a file `<game title>.atlaspack` (`file_name` already left the site out when
  there's none; never "Title - .atlaspack"), and matching and linking go by the game's title
  as before.
- The maker's own things (A6 (2)): a pack of a map made in Atlas carries them under `mine/`
  and counts them in `mine` (lists, locations, types, areas, photos, pages, sections, notes,
  guide links, group). `Description.mine` keeps the counts and `own_things` says them
  plainly (*With your own locations and notes*), on the card's panel, the import review, a
  game's page, the server's game details (`api::Pack.own_things`) and Go's page. Nothing
  reads, strips or changes `mine/`: an import copies the file, a link renames it, the server
  serves the file as it is and Go renames it into place; tests now hold each byte for byte.
- Go's new rule (A6 (3), D222 revised): `gamerepo-device` takes the crate (its ZIP reading
  is pure Rust, `zip` with `deflate-flate2-zlib-rs`: `cargo tree --target
  aarch64-linux-android` shows no C zlib for Game Repo Go, and `cargo check --target
  aarch64-linux-android -p atlas-pack` builds here; the whole APK builds only in CI). In
  `packs::put_in_place`, before the `.part` is renamed, `compare` reads the `packId`,
  `pack.updated` and `exportedAt` of the `.part` and of the file Go delivered of the pack
  (wherever it is now, whatever was written in it since), and `gamerepo_wire::packs::newer`
  (the date comparison moved there from the core, so both decide alike) gives a `Verdict`:
  - `Here` or `Same` (the file there newer, or as new) with that file in the folder used
    now: it's kept, the `.part` and its ETag removed, and the record follows the file there
    (`size`, `sha1` hashed from it, `kept_over` the library's SHA-1, `newer_here` for
    `Here`). `packs::there` takes a plan's pack whose SHA-1 is `kept_over` as here while the
    file is (whatever Atlas writes in it later), so it's not fetched again: no download
    loop. The game's page says *Newer on this device: kept* (`packs_view`'s `newer_here`).
  - `Coming` (the one coming newer): it replaces the file there, renamed over it or the old
    one removed when its name changed, even when the file was changed since Go delivered
    it: a pack Atlas rewrote is expected now, and this one is older by its description. The
    record starts again (`kept_over` empty).
  - `Unknown` (either can't be read as the pack: a newer format, not a pack, another
    `packId`, gone): part 2's rules, Go replaces only a file it delivered that's unchanged,
    else the pack goes beside it as `<name> (2).atlaspack`.
  - The file Go delivered in the folder used before (another `atlas_folder`): the one coming
    goes into the folder used now, and the old one is removed only when it's older than
    that one, or unchanged and not newer.
  Part 2's "changed since delivered, not Go's to replace" stays for files Go can't compare,
  and for removal: `take_off` (unticking) removes a file only when its size and its SHA-1
  are as Go left it (Atlas may write a pack again at the same size), and never one kept over
  the library's, which stays in the record so ticked again it isn't fetched. The folder move
  of part 4 (`move_from`) never writes over a file (a taken name gives `(2)`), so it can't
  put an older pack over a newer one; it's unchanged. A file of the pack's name that Go
  didn't deliver is still never written over, nor compared.
- Not built, open in the contract: carrying a newer file on a device back to the library.
  The record keeps `newer_here` for when it's agreed. (Settled in part 6: nothing travels
  back, Jerred's decision.)
- Also: `atlas_importers_unfinished_files_are_never_shown_read_moved_or_removed` could fail
  when the Importer's file renamed into place had the same size and time as the one it
  replaced (the index remembers a file by both); the test now gives it a later time.
- Tests: `wire` `packs` (`pack.updated` first, then `exportedAt`, instants with offsets,
  a missing date earlier), `core` `atlaspack`
  (`a_pack_from_no_site_is_made_in_atlas_and_says_what_of_yours_it_carries`: made in Atlas
  and by Map Maker, `Title.atlaspack`, `own_things`' wording, a site's pack never "made
  in"), `core` `maps` (`a_map_made_in_atlas_comes_from_no_site_and_goes_whole`: the import
  review, named by its game, copied and linked byte for byte with `mine/`, the card, Game
  Repo Server's `linked`), `device` `packs`
  (`an_older_pack_is_never_put_over_a_newer_one_atlas_wrote_on_the_device`: delivered whole,
  Atlas's newer file kept over the library's of a later `exportedAt` but an older
  `pack.updated`, the record's size, SHA-1 and `kept_over`, not fetched again even after Atlas
  writes it again, never taken out by an untick, then replaced by a newer library file;
  `the_same_pack_updated_is_decided_by_exported_at_and_a_file_that_cant_be_read_by_the_rules_before`:
  a renamed pack kept and then replaced by `exportedAt`, both as new kept, a file that's not
  a pack and one coming in a format Go can't read by the old rules, the folder used before;
  and a file written again at the same size not removed by an untick), `serve`
  `tests/client.rs` (`a_map_made_in_atlas_goes_whole_and_one_atlas_wrote_newer_on_the_device_is_kept`:
  linked and delivered byte for byte, the server's `made_in` and `own_things`, Atlas's newer
  file kept with the page's `newer_here`, the record, the plan's pack not in `to_fetch`, then
  a newer library file replacing it), `desktop_page.py` (a map made in Atlas linked by the
  watcher, whole, its card and panel saying *Made in Atlas* and *With your own locations and
  notes*) and `client_page.py` (a pack Atlas wrote again on the device kept, *Newer on this
  device: kept*, and left by an untick). Made-up packs only.
- For the Atlas side: should Go's `made_in` follow `pack.writtenBy.name` (Atlas Importer's
  own build may write a made map's manifest as "Atlas Importer"), or will the description
  say which of the three sorts a pack is? And when Go keeps a newer file on a device, is
  there anything Atlas wants Go to do with the library's older copy beyond leaving it?

### Maps and Guides notes, part 6: the sort of a pack and copies Go didn't deliver (built 2026-11-19)

The contract's entries after rev 33 (rev 35, 2026-11-19) answer part 5's questions; Atlas
didn't change and the tag stays `v0.23.0`. What changed here:
- The sort of a pack, by Atlas's rule (its answer 1, safe to build on for 0.23.0's packs):
  `source.kind` `web-pages` is a pack read from a site; `pack.writtenBy.name` exactly
  "Atlas Map Maker" one made by Map Maker; `source.kind` `unknown` with another writer a map
  made in an Atlas app (Atlas Importer writes its own maps' manifests as "Atlas Importer",
  so `writtenBy` alone can't say it); `source.kind` `app` a pack that came with an app.
  Never by `writtenBy` alone, and never by `mine` (a pack exported by hand can carry your
  own things whatever its sort). In `atlaspack.rs`: `Sort` (`Site`, `MadeInAtlas`,
  `MapMaker`, `App`, each with its one `word`: site, made-in-atlas, map-maker, app) and
  `Description::sort`, the rule in one place, in the order above (a pack that's
  `web-pages` is a site's whoever wrote it); `made_in` is now "Atlas" or "Atlas Map Maker"
  from the sort (never "Atlas Importer", and no longer `exportedBy.name`); `site` is the
  site's name only for a site's pack or one whose sort isn't said; `from_words` is what a
  card says: the site's name, *Made in Atlas*, *Made in Atlas Map Maker* or *Came with an
  app*, nothing for any other kind with no site's name. The card JSON gains `sort`, `site`
  and `from`; the desktop page (cards, panel, Site filter and column, a game's page, via
  `packFrom`) and the import review (`maps::Item.from`) show `from`. Game Repo Server's
  `api::Pack` gains `sort` (its one word), `source` is `site`, and `made_in` follows the
  rule; Go's page says *from <site>*, *made in Atlas*, *made in Atlas Map Maker* or *came
  with an app*. *With your own …* stays a line of its own. `file_name` still names a pack
  by `source_name` (the contract's naming). Atlas plans an optional field naming the sort
  in one word (site, made-in-atlas or map-maker; its name to be announced in the contract
  first): `Description::sort` is where it's read first, with `Sort::from_word`, the rule
  staying for files without it.
- Copies Go didn't deliver (answer 3, the saving Go may make): built, in
  `gamerepo-device`'s `packs.rs`. Game Repo Server's plan gives each pack's
  `pack.updated` and `exportedAt` (`gamerepo_wire::File.pack_updated`,
  `pack_exported_at`). In `to_fetch`, a pack Go doesn't have here (`packs::there` false)
  is looked for once more just before it would be fetched: `theirs_instead` lists the
  packs folder's `.atlaspack` files as far as Atlas reads (`pack_files`: 4 folders down,
  1,000 files, shallower folders first, by name; never a `.part` or
  `.atlas-importer.part`, a hidden name or a link), leaves out the files in Go's record,
  reads each one's description with Atlas's crate, and takes the newest of the same
  `packId`; when it's as new as the library's or newer (`gamerepo_wire::packs::newer`, the
  plan's dates), Go's isn't fetched. The record notes it (`Record.theirs`: the pack, the
  library's dates, the copy's path, size and time it was last changed, and whether it's
  newer), and `there` takes the plan's pack as here while the library's dates are the same
  and the copy is unchanged, so the folder isn't read again on every sync and there's no
  download loop; a copy that changes or goes, or a library file that changes, is looked
  at again. A plan without the dates (an older server) fetches as before. The copy is never
  replaced, moved or removed (`take_off` touches only Go's own), and a delivery clears the
  note. The game's page says *A newer copy* (or *The same version*) *is in Atlas's packs
  folder already (<file>), one Game Repo Go didn't put there. Atlas shows that one, so Go
  leaves it as it is and doesn't download its own.*, and doesn't offer to download it.
- Jerred's decision (answer 2, 2026-11-19 12:15): a pack changed on a device stays on the
  device for now. When Go keeps a newer file there, it leaves it, and leaves the library's
  older copy as it is; nothing travels back into the library, by itself or on a press.
  Nothing to build; the contract will say first if that changes. D222 and D223 now say so,
  and carrying a newer pack back is no longer listed as work waiting for the contract.
- Tests: `core` `atlaspack`
  (`the_sort_of_a_pack_is_told_by_the_contracts_rule`: a site's pack, one that names no
  site, made in Atlas, made in Atlas Importer (*Made in Atlas*, never *Atlas Importer*),
  one with a site's name and kind `unknown`, Map Maker by its exact name only, a pack that
  came with an app (its own things on their own line), other kinds, a writer alone, each
  word read back), `core` `maps` (the import review's and the card's `from` and `sort`),
  `serve` `packs` (`a_device_is_told_the_sort_of_a_pack_by_the_contracts_rule`: the
  server's `source`, `made_in` and `sort` for each sort), `serve` `tests/client.rs` (the
  plan's pack dates; a newer copy put in the packs folder by hand means the library's next
  file isn't fetched, nothing there changes, and the page's `theirs`), `device` `packs`
  (`a_copy_go_didnt_deliver_as_new_or_newer_isnt_fetched_over_and_is_never_touched`:
  `.part` and `.atlas-importer.part` files, one five folders down, another pack, a file
  that isn't a pack and an older copy not counted; the same version four folders down
  counted and noted, taken as there without the SHA-1, an undated plan fetched, the copy
  changed and read again, a newer library file delivered beside it, Go's own file never
  taken as another's, never removed by an untick, gone and then fetched;
  `go_looks_for_copies_as_far_as_atlas_reads`: the depth, the names and the 1,000 files).
  Made-up packs only.
- Nothing asked of the Atlas side now; when the one-word field is announced, its name goes
  into `Description::sort`.

### Maps and Guides notes, part 7: Show in Atlas on Game Repo Go (D224, built 2026-11-19)

The contract's entries for Atlas 0.24.0 (tag `v0.24.0`, released 2026-11-19): Atlas's viewer,
on every desktop (not the Importer), takes three start options, `--show-pack <packId>`,
`--show-game <title>` (the value always the next argument, never joined with `=`; a title
at most 200 characters, matched without regard to case, surrounding space and punctuation
against a pack's title, its `game.title` or a title the person gave packs in Atlas) and
`--background` (no value). Each at most once; never both show options together, nor a show
option with a pack file's path; `--background` alone or with a path is fine. Nothing found,
or a request that's wrong: Atlas shows nothing and says nothing. One Atlas at a time: a
second start hands its options to the Atlas running and ends. Go can always bring Atlas
forward by starting it with `--show-pack <packId>` without `--background` (Atlas's own
hotkey is off by default, so it isn't counted on). Atlas 0.23.0 and older leave the options
out and simply start in front, harmless for a "show" button. The `atlas-pack` crate at the
tag is v0.23.0's code (checked file by file), format still 7.

**D224 Show in Atlas on Game Repo Go, and the tag v0.24.0.** Claude's default for Jerred's
ask, followed unless he says otherwise:
- The tag: `tag = "v0.24.0"` in `desktop/core/Cargo.toml` and `desktop/device/Cargo.toml`;
  `Cargo.lock`'s source line becomes `?tag=v0.24.0#dcf9e549…` (and the device crate lists
  `windows-sys`, below), nothing else; `THIRD_PARTY.md` names the tag. `vendor.yml` names
  no tag (its check matches any `[source."git+…?tag=…"]` section), and a change to either
  `Cargo.toml` starts it.
- Game Repo Go, on Windows and Linux (the Steam Deck included), not on Android (trial T2 is
  open): a game's page has *Show in Atlas* when at least one of the game's packs is in
  Atlas's packs folder on this device: one Go delivered, one Go kept there as newer than the
  library's (part 5), or a copy Go didn't deliver that Go left in place of its own (part 6),
  since Atlas reads that one as well. On the phone and PC page it's in the game's *Maps and
  guides for Atlas* section; on the big screen beside *Maps and guides…* (not again in its
  panel). The setting *Maps and guides for Atlas* needn't be on: a pack that's there is there.
- Which pack, when several are there: the newest by the file's own description
  (`pack.updated`, then `exportedAt`, by `gamerepo_wire::packs::newer`, as Atlas picks
  between two files of one pack), and of packs as new (or that can't be read), the first in
  the library's order (the order Game Repo Server lists a game's packs); one Go can read
  before one it can't. `packs::to_show`, given to the page as `packs.show`.
- Pressing it starts Atlas with exactly `--show-pack <packId>`, two arguments, never joined,
  the id checked first with the crate's `is_pack_id` (so nothing that could read as another
  option is handed on), and no `--background`, so Atlas comes forward with the game, or the
  Atlas running is handed the request. Go doesn't wait for Atlas: `lib.rs`'s `start_alone`
  spawns it on its own and a thread reaps it, on Windows with no console window
  (`CREATE_NO_WINDOW`; the device crate has no `tools::command`, so the flag is set there as
  its other spawns set it), on Linux without the AppImage's own surroundings (the helper
  Tailscale's terminal and the browser were started with, moved from `tailscale.rs`). The
  message says *Atlas was asked to show <pack title>.*, since Atlas says nothing when it has
  nothing for the id. The backend's command is `atlas_show` (`key`), which works the pack out
  again itself.
- Where Atlas is: the new setting `atlas_program` (Settings › Maps and guides for Atlas,
  *Atlas's program*; empty: found by Go), a file that's there; else, on Windows, the program
  registered for `.atlaspack`: `HKCR\.atlaspack`'s default value (the class; Atlas's
  installer names it `dev.atlas.desktop.atlaspack`), then that class's
  `shell\open\command`, read with `RegGetValueW` (UTF-16, not through `reg.exe`'s console
  code page; a `REG_EXPAND_SZ` read as it is and its `%NAME%`s expanded by `atlas::expand`),
  the program parsed out by `atlas::program_of_command` (the path in quotes, else up to the
  first `.exe` before a space or the end, else the first word), used when it's a whole path
  to a file. On Linux the `xdg-mime query default` step is skipped: the contract names no
  MIME type for `.atlaspack`, and Atlas's own README says its Linux bundles install none
  (Tauri's desktop entry has no `%F` either), so there's nothing to ask about; Go asks for
  the program to be set. A program called `atlas` on the PATH is never looked for. Not
  found: *Atlas wasn't found on this device: set where it is in Settings › Maps and guides
  for Atlas.* (on Windows *install it, or set where it is …*), with *Open Settings*; Settings
  says where Atlas was found, or that it wasn't.
- Left out (pending Jerred's decision and the contract's trial T3): starting Atlas by itself
  beside a game Go starts, and any use of `--background`. *Superseded 2026-11-21 by D242
  ("Maps and Guides notes, part 11"): trial T3 decided it, and on Linux Atlas starts with a
  game through the game's Steam launch options, the contract's line with `--background`.* `--show-game` isn't used either (Go
  always has the pack's id). Game Repo's own *Open in Atlas* (D221) is unchanged: the pack's
  path as the one argument.
- Tests: `device` `atlas` (`atlas_is_asked_to_show_a_pack_by_its_id_as_an_argument_of_its_own`:
  the two arguments, never joined, never `--background`, ids Atlas wouldn't take refused;
  `the_program_is_read_from_a_file_types_open_command`: quoted with `"%1"`, unquoted with
  spaces, `.EXE`, `.exe` inside a folder's name, no `.exe`, `%LOCALAPPDATA%` expanded,
  nothing usable; `variables_are_expanded_as_windows_does`;
  `atlas_is_the_program_set_else_its_said_where_to_set_it`;
  `atlas_is_started_with_the_pack_and_not_waited_for`: a stand-in that writes down its
  arguments and stays, the call back at once), `device` `packs`
  (`show_in_atlas_asks_for_the_newest_of_a_games_packs_that_are_here`), `client_page.py` 13b
  (no button before a pack is there; the button with the pack's id once Go delivered it; on
  Linux, pressed with no Atlas set, the message naming Settings; *Atlas's program* set to a
  stand-in that writes down its arguments, and pressed, the stand-in started with
  `--show-pack beta-example-maps`; gone once the pack is unticked and taken out; on the big
  screen beside *Maps and guides…* and not in its panel; not on Android). The registry
  reading (`class_default`, `registered`) builds for `x86_64-pc-windows-gnu` (checked in a
  scratch crate with `cargo check`) but has only met "nothing registered", in Windows CI's
  page test, never Atlas's installer. Made-up packs and stand-ins only, not Atlas itself.
- For the Atlas side: nothing asked now. If Atlas's Linux bundles one day install a MIME type
  for `.atlaspack` (and a desktop entry that takes `%F`), the contract can name it, and Go
  would ask `xdg-mime query default <type>` for the desktop entry and read its `Exec`.

### Maps and Guides notes, part 8: maps and guides on their own on Game Repo Go (D225–D229, built 2026-11-20)

The contract's revision 38 (Jerred, 2026-11-19): Game Repo Go offers every pack the library
holds, not only a game's, so maps of a game installed some other way (Steam's, say) can go
to Atlas too. Claude's defaults for the rest, followed unless he says otherwise.

**D225 Maps and guides, a page of Game Repo Go's own.**
- On Windows and Linux (the Steam Deck included), beside the games: *Maps and guides* in the
  menu after *Library* (the classic view's side or bottom bar, and a tab of the big screen's,
  where L1/R1 go through it). Not on Android: trial T2 of the contract, which says how a
  pack reaches Atlas there, is still open (the page leaves it out by the shell's kind, the
  backend by `packs_offered`, as for a game's packs, D222).
- Every pack the library holds, linked to a game or not (in `No game yet`), grouped under a
  title: the library's title of the first game it's linked to, else the `game.title` its
  description names, else its folder's name (`No game yet` for a pack with neither). The
  groups in order of that title, the packs in a group by their own title. A search box
  matches every word against the pack's title, the group's, where it's from, its system and
  its games' titles; Esc clears it.
- Each pack: its picture (its own cover, else the one chosen for it in Game Repo, else a map
  icon), its title, where it's from (as a game's page says it), its system, its size, what
  it holds, the maker's own things and *For your own use only* as on a game's page, and where
  it stands here: *In Atlas's packs folder* (with the games of this device that have it
  ticked), *Installed on its own*, *Newer on this device: kept*, a copy Go didn't put there
  (part 6), *Coming: see Downloads*, *The library has a newer copy*. *Install · size* when
  it isn't here; *Keep on its own* when it's here only for a game; *Remove* when it's
  installed on its own; *Show in Atlas* (by its packId, D224's rules) when it's here.
- The setting *Maps and guides for Atlas* doesn't gate it: that setting brings each game's
  ticked packs with the game, and Install is an ask of its own (the page says so when the
  setting is off). The packs folder is the one Settings names, as for a game's packs.
- The library's list is kept on the device (`packs-library.json`), so the page shows it with
  the library away, saying from when, with *Try again*. A library on a Game Repo too old for
  the list is named as such.

**D226 Game Repo Server's routes for packs on their own.**
- `GET /v1/packs`: every pack in the library's Maps and Guides section that Game Repo can
  read (`maps::sync`, as the section reads them), as `PackList { items: [LibraryPack],
  unreadable }` (`gamerepo_wire::api`): the pack as a game's list gives it (`Pack`), with
  `exported_at`, the group's title, its system, its games (`PackGame`: catalogue key, title,
  system) and its cover's address. One the server can't read (damaged, a refused format) is
  left out and counted, never offered on its own; a game linked to it still gets it as
  before. Only the file the section lists is offered (another copy of a packId isn't).
- `GET`/`HEAD /v1/packs/<packId>/file`: the file, with ranges, resume, `?sha1` and the
  download slots, through the same code as `/v1/files` (`send_file`, moved out of
  `files_route`). `GET /v1/packs/<packId>/cover?size=128|256|512`: the cover the section
  shows (`maps::preview_file`), else the picture chosen for it, as a JPEG; the address
  carries a mark of the file (`?v=`, its path, size, time and picture) so a changed cover is
  fetched again. An unknown or malformed packId is a 404.
- Planning: `PlanAsk.pack_ids` (with no games) plans just those packs (`packs::add_alone`),
  each a file placed `atlas` with role `pack`, its dates and `game` (the group's title), as a
  game's packs are planned (D222). No new switch on the desktop: the routes are part of
  *Serve to devices*.

**D227 Installed on its own: one file, kept whatever happens to the games.**
- Go's record (`packs.json`) gains `alone`, the packIds put there on its own. Install adds a
  Downloads item keyed `pack:<packId>` (`queue::Item.pack`), packs only, which plans the
  pack by id and puts it in place by the usual rules (part 5 and 6: a `.part` then renamed,
  never an older one over a newer, a copy Go didn't deliver left as it is and Go's left out),
  then marks it alone. A pack already there for a game is the same file: one entry in
  `delivered`, marked alone too, nothing fetched (*Keep on its own*).
- A game's pack unticked, or the game removed: the file stays while it's alone
  (`packs::take_off`). The game's page says *Installed on its own* beside its tick.

**D228 Remove.** The pack is no longer kept on its own (always), and its file is taken out
of Atlas's packs folder only when it's Go's and as Go put it: kept, and said so, when a game
this device has still has it ticked (*… on this device has it ticked*), when Atlas changed it
since (kept over the library's, or its SHA-1 changed), or when the copy there isn't Go's.
What's coming of it in Downloads is cancelled. `packs::remove_alone`, its answer
`removed`, `kept_for` (with the games), `changed`, `not_gos` or `gone`.

**D229 Newer copies.** After each read of the library (`start_sync`), a pack kept on its own
whose library copy is newer than the file here (`pack.updated`, then `exportedAt`, by
`gamerepo_wire::packs::newer`) comes again through Downloads and is put in place by the usual
rules, so never an older one over a newer one, and one Atlas wrote again here isn't touched.
A pack that's here only for a game still comes again only when the game is downloaded again
(as before, D222). No Wi-Fi-only rule: Go has none yet, and these go through the same queue.

Tests: `serve` `client`
(`maps_and_guides_on_their_own_are_listed_by_game_installed_and_taken_off_without_a_game`:
the list grouped by the library's game and by `game.title`, an unreadable pack counted and
left out, the cover, the file with a range and `?sha1`, a 404; then Go with the setting off:
Install, one file shared with a game's, unticking and removing the game keep it, Remove kept
for a game that has it ticked, then removed; Show in Atlas by packId; a newer library copy
fetched after a read, Atlas's newer one here left as it is and Remove saying it changed; the
list kept for when the library is away); `device` `packs`
(`a_pack_on_its_own_is_one_file_with_a_games_and_stays_while_a_game_here_wants_it`,
`the_librarys_copy_is_fetched_again_only_when_its_newer_than_the_file_here`);
`client_page.py` 13d (in the menu on Windows and Linux, not on Android; grouped by the
library's game and by `game.title`; the search; Install into Atlas's packs folder with the
setting off; the game downloaded and removed, the pack left; Remove takes it off; a tab of
the big screen's). Made-up packs only, not Atlas itself.

### Maps and Guides notes, part 9: Atlas 0.25.0, the packs folder chosen in Atlas and a pack's own sort (D230–D231, built 2026-11-20)

The contract's revision 42: Atlas 0.25.0 is released, and Game Repo can build against its
tag. What it brings for Game Repo: format 8 (a pack of guidebooks, published guides as PDF
or CBZ files, written by any app with the crate's `write_guidebook_pack`), `source.origin`
(a pack's sort in one word, written by every Atlas app from 0.25.0, read by
`Header::origin`), and `packsFolder` in Atlas's shared settings file (the packs folder the
person chose in Atlas; "Changing the packs folder" in Atlas's `apps/desktop/README.md`, read
in its `settings.rs`). Claude's defaults, followed unless Jerred says otherwise.

- The tag (D215 revised): `tag = "v0.25.0"` in both crates; `Cargo.lock`'s source line
  `?tag=v0.25.0#23a883c3…`, `"flate2"` added to atlas-pack's dependencies and flate2 moved to
  1.1.11 (the crate asks for `^1.1.11`; `cargo update -p flate2 --precise 1.1.11` changed
  nothing else); `THIRD_PARTY.md` names the tag. The crate's API only grew, so Game Repo's
  code built as it was.
- Format 8: the crate reads it, so a pack of guidebooks is no longer refused as a newer
  format. Game Repo's reader and cards take it as any pack (no field of Game Repo's own marks
  it damaged; its card has no maps or guides, and its sort is *Guidebooks*, below). The
  index's packs were read by the crate before, which kept a pack of guidebooks as refused
  and left `source.origin` out, so `maps::read_folder` reads every pack again once when
  `atlaspack::READER` differs from index_meta `atlas_packs_reader` (no new schema step: the
  next tag is one line). Showing guidebooks as such, and `Guidebooks/` folders (still passed
  over, D223), are another part's (built as part 10, D232–D240). The tests' "newer format" packs are now version 9.

**D230 The packs folder chosen in Atlas.** Atlas keeps the person's choice of packs folder as
`packsFolder` in its shared settings file, `%LOCALAPPDATA%\Atlas\settings.json` on Windows
and `$XDG_DATA_HOME/atlas/settings.json` on Linux (`settings.rs`'s `shared_dir`, beside the
usual `Packs`/`packs`), and asks another program that puts packs there to read it.
- Read as Atlas reads it (`gamerepo-device`'s `packs::atlas_says`): a file over 1 MB, not
  JSON, not of `format` "atlas-settings" and `version` 1, says nothing (Atlas takes its
  defaults); `packsFolder` absent or `null` says nothing; a value that isn't text, or text
  that's empty or blank, longer than 4,096 characters, with a NUL, not a full path, or with a
  `..` part, is unusable, and Atlas uses its usual folder, so Go does too. A byte order mark
  is allowed. Read afresh every time the folder is needed (`atlas_packs_folder`), as the
  person can change it in Atlas while Go runs. Not checked: the types of the file's other
  fields (Atlas refuses a whole file whose `locations` or `downloads` it can't read; Go reads
  only what it needs). Guessed to be rare.
- Which folder Go uses (`packs::choose_folder`, `App::packs_folder_from`): Go's own setting
  `atlas_folder` when one is set (0.5.72's guess on Linux counts as none, as before), else
  Atlas's `packsFolder`, else Atlas's usual folder. Every use of the folder goes through it
  (a game's packs, packs on their own, the pages, Show in Atlas, the status).
- Settings › Maps and guides for Atlas says where the folder comes from (`atlas.from`: go,
  atlas or usual): *Set in Atlas: …*, *Set here.* (with a warning naming the folder Atlas
  reads when it isn't that one), or Atlas's usual folder (saying when Atlas's own value can't
  be used, and why). *Use the usual folder* becomes *Use the folder Atlas reads* when Atlas
  has one chosen.
- A folder chosen in Atlas that isn't there is never made, as Atlas never makes it (its path
  would then be made on another drive): the device gets the place `packs::SET_IN_ATLAS` beside
  `atlas`, and `packs::part_of` refuses to start a pack there with a sentence saying so;
  Settings says the folder isn't there. The usual folder and one set in Go are made as before.
- When the folder changes, Go's packs follow it (the recommended choice):
  `App::follow_packs_folder` moves each of Go's delivered packs that's in another folder into
  the one used now with `packs::move_from` (renamed, or copied as a `.part` and renamed across
  drives, a taken name getting ` (2)`), as Go starts (this replaces the Linux-only move of
  0.5.73), after Settings change `atlas_folder` (on a thread of its own), before each
  download (`ctx`) and after each read of the library (for a change made in Atlas). Only the
  files in Go's record that are there as Go put them; never one Atlas wrote again (kept over
  the library's), nor anything else in the old folder. Never beside a newer copy: when the
  new folder already holds a copy of the same `packId` Go didn't put there that's as new as
  Go's file or newer (its description's `pack.updated`, then `exportedAt`), Go's stays where
  it is, its record unchanged (Atlas reads only the new folder, so the part 6 rule then takes
  that copy as there and fetches nothing). A folder chosen in Atlas that isn't there gets
  nothing moved. Alternatives not taken: leaving Go's packs behind (Atlas would lose them and
  Go would fetch them all again), or removing them (a change Atlas itself never makes).
- Game Repo on the desktop: checked, and it never looks in or writes into Atlas's packs
  folder. Its Maps and Guides section is the library's own folder (`Maps and Guides/`, where
  Atlas Importer's keeper writes), maps made in Atlas come in by *Import maps and guides…*
  (files the person picks), and *Open in Atlas* hands Atlas the pack's own path. Nothing to
  change there.
- Tests: `device` `packs` (`atlass_settings_file_is_read_as_atlas_reads_it`: where the file
  is, no file, a good path, a byte order mark, files Atlas wouldn't read, too large, absent and
  `null`, and each unusable value Atlas's own test has, with Go's reason;
  `go_uses_its_own_folder_then_atlass_choice_then_the_usual_one`: the order, a blank setting,
  0.5.72's guess, Atlas's choice taken back or unusable;
  `gos_packs_follow_a_new_folder_but_never_beside_a_newer_copy`: a folder chosen in Atlas
  that isn't there neither made nor downloaded into, one pack moved and one kept back by a
  newer copy, then moved once that copy is older); `serve` `tests/client.rs`'s Linux move
  test as before; `client_page.py` 13b (a `packsFolder` in Atlas's settings file is the
  folder Settings shows, *Set in Atlas*; then set in Go, *Set here.*).

**D231 A pack's own sort.** `Description::sort` takes the pack's own word first: the crate's
`Header::origin`, used when the file says `source.origin` with a word the crate knows (site,
made-in-atlas, map-maker, guidebooks) or carries guidebooks (`Description::origin`, worked out
once as the description is read, also from the index's JSON). Otherwise the contract's rule of
part 6 stays, not the crate's own guess for older files: that guess takes a pack exported by
an Atlas app as made in Atlas, which would turn a pack that came with an app (`source.kind`
`app`, *Came with an app*) into *Made in Atlas*. A word the crate doesn't know, or one that
isn't text, leaves the rule to tell it, and never makes the pack unreadable (the crate reads
it so).
- A new sort, `Sort::Guidebooks` (word `guidebooks`): a card says *Guidebooks* (`from`), no
  site and no app it was made in; Game Repo Server's `api::Pack.sort` is `guidebooks`, and
  `source` and `made_in` are empty; Go says *a pack of guidebooks*. A pack whose word is
  made-in-atlas but was read from web pages is *Made in Atlas* (its word wins), with no site.
- Filters: Maps and Guides has *Sort of pack* (Read from a site, Made in Atlas, Made in Atlas
  Map Maker, Came with an app, Guidebooks, else *Doesn't say*), as a filter and a grouping,
  beside *Site*; a pack with no picture of guidebooks shows a book. Game Repo Go's *Maps and
  guides* has a drop-down of the sorts the library's packs are of (*Every sort of pack*, …),
  shown when there's more than one, and its search matches the words a pack's sort is said in.
- Tests: `core` `atlaspack` (`a_pack_that_says_its_sort_is_taken_at_its_word`: each word read
  by the crate from a file, the word over the rule both ways, read back from the index's JSON,
  a word not known and one not text left to the rule, a pack that came with an app still one;
  `a_pack_of_guidebooks_is_read_and_its_sort_is_guidebooks`: a pack written by the crate's
  `write_guidebook_pack`, read at version 8, not refused, *Guidebooks*, and one without its
  word still guidebooks by what it carries), `core` `maps`
  (`a_pack_of_guidebooks_is_read_and_packs_are_read_again_with_a_newer_crate`: the pack of
  guidebooks not unreadable, its card; an index as the crate before left it, kept with the
  same reader and read again with another), `serve` `packs`
  (`a_device_is_told_the_sort_a_pack_says_itself_and_guidebooks`), `desktop_page.py` (the
  *Sort of pack* filter), `client_page.py` 13d (a pack whose word is made-in-atlas, said so,
  and the drop-down). Made-up packs only, not Atlas itself.
- Nothing asked of the Atlas side now.

### Maps and Guides notes, part 10: guidebooks (D232–D240, built 2026-11-20)

The contract's revision 42, block A8 (Jerred's ask): guidebooks, published guides you have
as one file, kept in the library and sent to Atlas, built on Atlas 0.25.0's crate
(`write_guidebook_pack`, `rewrite_guidebook_pack`, `guidebook_pages`). Claude's defaults
for the rest, followed unless he says otherwise. They take D223's guidebook part.

**D232 Guidebooks in the library.**
- A guidebook is one file: a PDF, a CBZ or a CBR. Its home is the contract's,
  `Maps and Guides/<Game title>/Guidebooks/`, beside the game's packs. There is one copy:
  nothing is copied elsewhere for Atlas.
- Game Repo's record is `Maps and Guides/guidebooks.json`, beside `packs.json`. It keeps
  each guidebook's title, when one is given, and when it came in, by its path below
  `Maps and Guides/`. It also keeps a title folder's games, from an import or *Link to a
  game…*. A guidebook not in the record is still found: its title is the file's name.
- A folder's game, in this order:
  1. the record's;
  2. the games of the packs `packs.json` keeps in that folder;
  3. the game you have whose title is the folder's, a sure match (D218).

  `No game yet` never has one. All of the folder's guidebooks share its game.
- The packs' walk passes over `Guidebooks/` (D223's `GUIDEBOOKS` constant), and the
  guidebooks' walk passes over hidden files and anything still being written (`.part`).
- In `desktop/core/src/guidebooks.rs`.

**D233 On the Maps and Guides page and a game's page.**
- On the Maps and Guides page, each guidebook is a card of its own among the packs. The card
  shows a book, *Guidebook · PDF* and the game, its pages and its size. It is grouped,
  searched and filtered as the packs are: *Has › Guidebooks*, and *Is › Left with no game*
  until it has one, never *To review*.
- Its panel has its facts (its file type, its pages, its size and whether its text is read),
  whether it goes to Atlas, and its game and how that was found. Its actions are *Open* (the
  system's viewer), *Read their text*, *Rename…*, *Link to a game…*, *Show in folder* and
  *Remove…*.
- The page's menu has *Import guidebooks…*. A game's page has a *Guidebooks* section with
  each guidebook's facts, *Open*, *Import guidebooks…* (for that game) and *Read their text*
  while one isn't read.
- In `web/ui/guidebooks.js`, which `maps.js` and `gamepage.js` use.

**D234 Import, rename, link, remove.**
- *Import guidebooks…* takes PDF, CBZ and CBR files picked, or the files directly in a
  folder picked. Other files are left out, and so is a file already in Maps and Guides. They
  go to a game: the page's, or the one the dialog finds.
- They are copied into the game's folder (the folder its guidebooks or packs are in, else a
  new one named as D217 names it) under `Guidebooks/`, each under a free name. This is an
  organise plan (`maps_guidebooks_import`), so it shows in History and Undo takes it back,
  record and all. Its text is then read, as a job (D235).
- *Rename…* sets the title Atlas shows, at most 200 characters, in the record; empty means
  the file's name again. The file keeps its name.
- *Link to a game…* sets the folder's game in the record.
- *Remove…* sets guidebooks aside, a plan (`maps_guidebooks_remove`) with Undo. Their text
  and record stay, so one put back is as it was.

**D235 Their text.** Read page by page as a magazine's is (`magtext::read`):
- the PDF's own text, else OCR by Tesseract when it's set;
- a CBZ's or CBR's pictures by OCR.

It is kept in `.text/<file>.json` beside the file. It's read as a background job, *Reading
guidebooks' text*: after an import, for those not read yet (quietly when there's nothing to
say), or for those picked with *Read their text*. Without Tesseract, a guide of pictures says
*Read: no text found* and the toast says where to set it.

**D236 The pack, made by Game Repo Server.**
- A game's guidebooks go to Atlas in a pack of their own (format 8, `source.origin`
  `guidebooks`, `game.title` the game's title), written by the crate with
  `pack.writtenBy`/`exportedBy` *Game Repo*.
- Its packId is `guidebooks-<game id>`. The game id is the library key of the folder's first
  game, made safe for the contract's id rule: its letters and digits in lowercase, joined by
  `-`, cut to 44, then 8 hex characters of the key's SHA-1. It is stable, never clashes and
  is never empty.
- The server makes the pack when a device asks for it, not on every change, into a cache of
  its own in its data folder (`<data>/guidebooks/<packId>/`, never the library). It is made
  on a thread of its own. Meanwhile:
  - the plan's file isn't ready and has no SHA-1 (`ready: false`, the size an estimate);
  - its address answers 202 with `Retry-After`, as made files do.
- It's kept with a ledger (`made.json`) of what went into it: each guidebook's file, title,
  size, time and text, and its entry in the pack. It's made again only when one of those
  changes or another set is asked for (D237).
- Each time it's made, the guidebooks unchanged since the newest pack are copied over as they
  are (`rewrite_guidebook_pack`), and only the new or changed ones are written. A CBR (or a
  `.cbz` that isn't a ZIP) is turned into a CBZ on the way, its pictures stored in page order
  as `0001.jpg`…, since Atlas never opens CBR.
- The newest two files of each pack are kept. Each one made is dated after every one made
  before it under that id: the crate dates to the second, so making waits for the next second
  when it must. A device that has any of them then takes the new one, by D222's rule.
- Text goes into the pack only when it was read on the desktop (D235), cut to the pages, and
  left out when it's empty or over 64 MB. Atlas reads a PDF's own text when there's none.
  The server never writes to the library.
- In `desktop/core/src/guidebooks.rs` (`Cache`, `wanted`, `make`) and
  `desktop/serve/src/guidebooks.rs`.

**D237 Every guidebook sent, with a tick each.**
- A game's pack of guidebooks is one of its packs in the game's plan (`role` `pack`, place
  `atlas`, named `<Game title> - Guidebooks.atlaspack`), and on the game's page. It lists
  each guidebook with its file type, pages, size and why it can't go, if it can't
  (`Pack.guidebooks`).
- A device's unticked guidebooks travel in the plan's ask (`PlanAsk.guidebooks_left`, by
  game). The pack sent is made of the others; untick them all and none is sent.
- `/v1/packs` lists the pack under its game, so Game Repo Go's *Maps and guides* page has it,
  and an install on its own (D225) takes the whole set.

**D238 On Game Repo Go.**
- A game's page lists each guidebook under the pack, with its file type, pages, size and a
  tick of its own (`guidebook_tick`, kept in `packs.json` as `guidebooks_left`). On a game the
  device has, with the setting on and the pack ticked:
  - unticking one brings the pack again with the rest;
  - ticking one brings it again with it;
  - unticking the last one takes the pack out, as Go put it there (`take_off`).
- The pack is delivered as every pack is (D222–D229): `.part` then renamed, and never an older
  one over a newer one.
- *Maps and guides* says it holds *2 guidebooks · 5 pages* and shows a book for it.

**D239 The contract's bounds.**
- A guidebook left out of the pack says why, on the game's page and in the plan's `left`:
  - an empty file;
  - one over 16 GB;
  - one whose pages can't be counted;
  - one of more than 100,000 pages;
  - one past the 100th of a game.
- Titles (the guidebook's and the game's) are cut to 200 characters. *Rename…* refuses
  longer ones.
- With none that can go, there's no pack.

**D240 What's left out.**
- No search of guidebooks' text: Documents' index doesn't take it yet.
- No CLI command: the page and the API (`guidebooks*`) only.
- Nothing travels back from a device.
- An edition's own file per game isn't kept apart: all of a folder's guidebooks go to the
  folder's first game.
- Android waits for trial T2, as every pack does.
- Part 9's work is used, not repeated. A game's pack of guidebooks takes D231's sort
  *Guidebooks* (`Sort::Guidebooks`, as the reader gives any pack of guidebooks), so it is
  one notion of sort. The guidebooks' own cards on Maps and Guides are of that sort too, under
  *Sort of pack*. Game Repo Go delivers the pack into the folder `choose_folder` gives
  (D230), as every pack, and its packs follow a new folder as the others do.

Tests: `core` `guidebooks`:
- `guidebooks_are_found_imported_renamed_and_removed_with_undo`
- `their_text_is_read_page_by_page_as_the_magazines_is`
- `a_cbr_is_made_a_cbz_with_its_pages_in_order`: a RAR 4 written byte by byte, since no free
  tool writes RAR.
- `a_games_pack_is_made_once_made_again_on_a_change_and_read_back_by_atlass_crate`: the
  pack read back with `read_header`, `guidebook_pages` and `parse_guidebook_text`. Kept
  guidebooks are copied, newer dates each time, and only the newest two files stay.
- `the_contracts_bounds_leave_out_what_cant_go`
- `a_games_pack_id_is_safe_stable_and_its_own`

`serve` `client`: `a_games_guidebooks_go_to_atlas_in_a_pack_of_their_own_with_a_tick_each`:
- the game's page and plan (202, then made, its SHA-1), and `/v1/packs`;
- Go: brought in, one unticked and newer, ticked again and newer still, then none and taken
  out.

`desktop_page.py`, part `guidebooks`: import for a game, a card each, the text read, the
panel, *Rename…*, the game's page, *Remove…* and Undo.

`client_page.py` 13b2: listed with ticks, brought in, one unticked, none. 13d counts the pack
of guidebooks too.

Made-up guidebooks only.

### Maps and Guides notes, part 11: Atlas 0.26.0, Atlas started with a game in Steam, and Exit (D241–D244, built 2026-11-21)

The contract's revisions 44–48: Atlas 0.26.0 is released (tag `v0.26.0`, format 9); the
entries of 2026-11-20 23:30 UTC and 2026-11-21 01:15 UTC give the Steam launch line, and
Jerred decided, after trial T3, that Atlas starts with a game through the game's Steam
launch options; on 2026-11-21 01:25 UTC he asked for "an exit button for repo go … on linux
(game mode) unless they already exist". This takes the place of D224's "left out" (and
D223's block A7 part) for starting Atlas beside a game, on Linux. Claude's defaults for the
rest, followed unless Jerred says otherwise.

**D241 Atlas 0.26.0 (format 9), and the launch line.**
- The tag (D215 revised): `tag = "v0.26.0"` in both crates; `Cargo.lock`'s source line
  `?tag=v0.26.0#0dd1869e…`, nothing else (the crate's dependencies are as v0.25.0's);
  `THIRD_PARTY.md` names the tag; `atlaspack::READER` is `atlas-pack v0.26.0`, so the index's
  packs are read again once (a pack of format 9 the crate before refused is then read).
- Format 9 adds routes (`routes.json`, and the person's own `mine/my-routes.json`, counted as
  `routes` in `mine`) and a map's own icons (types in `categories.json` that name a picture,
  the pictures in `pictures.json` with `shareable: false`, counted as `typePictures` in
  `contents`). The crate reads a version 9 file like any other. Game Repo: `Mine.routes`, and
  a card's *With your own …* says routes; `contents` keeps `typePictures` (a count only). A
  pack's own routes have no count in its description, so a card can't say them. A pack that
  carries the map's icons is for its owner's devices only (the format's words), so
  `Description::personal_use` is true for it too, and its card says *For your own use*.
- The contract's rule, never show or pass on a type picture outside Jerred's own devices,
  checked: Game Repo reads only the small pictures under `preview/` that a description lists
  (the cover and the maps', through the crate's `read_preview`, which takes no other name);
  nothing reads `pictures/` or `categories.json`. A pack leaves the library only whole, to
  his paired Game Repo Go devices (Game Repo Server's plans and `/v1/packs`, D222, D225);
  no export, layout, card or collection carries one. Nothing to change. The tests' "newer
  format" packs are now version 10.
- The line, exactly the contract's (`desktop/device/src/launch.rs`, `line`):
  `bash -c '"<AppImage>" --background & exec "$@"' -- %command%`.
- The path: `linuxAppImage` in Atlas's shared settings file
  (`$XDG_DATA_HOME/atlas/settings.json`), read with the rules Go already uses for
  `packsFolder` (D230: at most 1 MB, a JSON object of `format` "atlas-settings" and `version`
  1, a byte order mark allowed; `packs::atlas_settings`), and leniently as Atlas reads it: a
  value that isn't text, or `null`, says nothing. Read afresh each time. Absent: the usual
  `$HOME/Applications/Atlas.AppImage` with the person's real home folder
  (`~/Applications/Atlas.AppImage`), said to be the usual place, to change if Atlas is
  elsewhere.
- Never a line for a path holding `'`, `"`, `$`, a backtick, `\`, a line break or any other
  control character, or that isn't a full path (`why_not`): Settings says why instead, and
  asks for the AppImage to be moved to a folder whose path has none of them. Atlas's own
  format notes fall back to the usual path for such a value; Go doesn't, as the brief says,
  since a line for the usual path would most likely name a file that isn't there. A home
  folder the line can't hold gets no usual line either.
- Whether the AppImage is there is said (*It isn't there now.*), not required for the line
  shown to copy.
- Settings › Maps and guides for Atlas, on Linux: *Start Atlas with a game in Steam*, the
  line whole in a box with *Copy* (the web view's clipboard, else the line selected and copied
  the old way; else *Press Ctrl+C*), where its path comes from, and the setting below
  (D242). *Copy* is a button, so a controller reaches it in the big screen's Settings; the
  box itself is left out of the controller's stops (`tabindex -1`), as A on it would bring
  up Steam's keyboard.

**D242 Start Atlas with my games (G4).** Game Repo Go writes non-Steam shortcuts for the PC
games it installs on Linux (D109, D112: `steam.rs`'s `want`/`apply`, shortcuts.vdf, written
only while Steam's closed). The line goes in their launch options:
- A Go setting, *Start Atlas with my games* (`atlas_with_games`), Linux only. Not set, it's on
  when Atlas's AppImage is at the path the line names, otherwise off; set, it's as set. It
  can't be on without a line. Game Repo Go's own shortcut never gets the line.
- Each game's own switch on Go's game page (both views): *Start Atlas with this game*
  (`atlas_launch_game`, kept as `steam.json`'s `atlas_off`), on at first; shown for a PC game
  with a Steam shortcut of Go's here.
- What's written (`launch::resolve`), with each shortcut's launch options read back from
  shortcuts.vdf just before it's written (`gamerepo_steam::launch_options`):
  - Go's own options are the game's arguments from the library (empty for most), the same
    with Go's line in front (for any path the line can hold), or the game's arguments when
    Go last wrote them (`Written.launch`, so a change of them in the library is still Go's).
    These are replaced: with the line and the game's arguments after it, or without the line.
  - Anything else is the person's (they changed it in Steam): never written over. With the
    line wanted, plain words of theirs (letters, digits, `-_=.,/:+@` and spaces, no
    `%command%`), which mean the same to a shell as to Steam, are put after the line, and the
    page says so; anything else is left whole, and the page shows the line to copy. With the
    line not wanted, exactly Go's line is taken off the front of theirs.
  - Joined only where the result is certain: Go's line with the game's own arguments or the
    person's plain words after it. Game arguments that can't follow it for certain (quotes, a
    `%command%`) get no line, said with the line to copy.
- Taking it out: the setting off, or a game's switch off, removes exactly Go's line, and
  only while it's still exactly Go's line (a line changed by hand is the person's).
- A moved AppImage (`linuxAppImage` changed): Go's own lines are written again with the new
  path (`App::follow_atlas_line`, as Go starts, after Settings change, after each read of
  the library, and when Settings or a game's page shows it). A path the line can't hold
  means no line, so Go's lines are taken out and nothing is written with it.
- Writes happen only while Steam is closed, through the waiting and *Restart Steam* of
  D109: a change made while Steam runs waits (Settings › Steam, Downloads), and `waiting`
  counts a shortcut whose launch options aren't yet as they should be.
- Windows: none of this (the line is bash's, and the trial is the Deck's). Android: none.
- Alternatives not taken: writing over whatever a game's launch options hold (the contract
  forbids it); asking before each game (the setting and the switch are the asking).

**D243 Steam's own games.** Changing a store game's launch options (`localconfig.vdf` under
`userdata/<id>/config/`, apps › `<appid>` › `LaunchOptions`) needs the game's Steam appid,
and Game Repo Go doesn't know one: the library sends none for a game, and Go doesn't list
the store games Steam has. So it isn't built: a store game is left to *Copy*, which Settings
says, and `localconfig.vdf` is never read or written. If the library one day sends a game's
Steam appid, it would be a press on that game's page, only while Steam is closed.

**D244 Exit Game Repo Go.** Checked first: there was none. The window's close button ends
Go elsewhere, and the tray icon's *Quit* shows only while the window's hidden during
downloads, outside Game Mode; Game Mode has neither. Added:
- *Exit Game Repo Go* in Settings (a section of its own at the end) and in the big screen's
  Options (☰, then A, or a touch), on Linux only (Windows has its close button, and Android
  ends apps itself; the shell's `quit` does nothing there).
- It ends Go as closing its window does (`app.exit`, then `RunEvent::Exit`'s `queue.quit`):
  a download stops where it is and goes on when Go opens again.
- While downloads are going, the library is being read or games from elsewhere are checked,
  it asks first (*Exit Game Repo Go?*, *Exit* or *Not now*). A sync of saves isn't asked
  about: it's short, and one cut off is done again next time.

Tests:
- `core` `atlaspack`: `a_pack_of_format_9_with_routes_and_the_maps_icons_is_read_and_its_icons_never_shown`
  (a made-up version 9 pack with `routes.json`, `mine/my-routes.json`, the map's icons in
  `pictures.json`; its counts, *With your own lists, locations and routes*, *For your own
  use*, only `preview/` pictures read). `core` `maps`: a pack of format 9 refused by the crate
  before is read again with the new `READER`. The newer-format checks use version 10.
- `device` `launch`: the line exactly; each refused character and a path that isn't full,
  said why; `linuxAppImage` absent, `null`, not text, in a file Atlas wouldn't read, good,
  bad; `resolve`'s cases (empty written, Go's own replaced or taken out, the person's
  untouched, plain words joined, a moved AppImage rewritten, the library's arguments changed).
- `device` `steam`: `atlass_line_goes_only_into_gos_own_launch_options_and_follows_the_appimage`
  (a stand-in Steam's shortcuts.vdf: two games and Go's own; the line in, Go's own left out;
  one changed in Steam left as it is; a moved AppImage; a game's switch; the setting off; a
  change waiting).
- `client_page.py` 13b: *Exit Game Repo Go* on Linux, in Settings and the big screen's
  Options, ends Go (the stand-in counts it); not on Windows. 13c (Linux): the line for a
  made-up `linuxAppImage`, *Copy* (read back from the clipboard), the line in Zeta's launch
  options, its switch off and on, launch options changed in Steam left as they are with the
  line to copy, and a `$` in the path refused.
- Stand-ins only: never Atlas, Steam or Game Mode on a Deck (Atlas on Linux is still a trial
  build).

For the Atlas side: nothing asked. Atlas's format notes say a writer falls back to the usual
path for a `linuxAppImage` the line can't hold; Go shows no line instead (above).

### Maps and Guides notes, part 12: magazines for Atlas, Atlas 0.29.0 (D245–D249, built 2026-11-23)

The contract's revision 49: Atlas 0.29.0 is released (tag `v0.29.0`, format 10), and format
10 is a pack of a magazine's issues, one file per magazine title, written with the crate's
`write_magazine_pack`. Atlas shows a magazine's issues newest first, each with its cover and
the games it covers, and joins an issue's game to a game in Atlas by its `gameId`, else by
its title (case, spaces and punctuation aside) and system when both name one. Game Repo's
side: each magazine the library keeps (`Magazines/<Title>/`, M40) goes to Atlas in a pack of
its own, made by Game Repo Server as the guidebooks' packs are (D236–D237), and Game Repo Go
installs it on its own (D225). Claude's defaults, followed unless Jerred says otherwise.

**D245 Atlas 0.29.0 (format 10), and the Magazines sort.**
- The tag (D215 revised): `tag = "v0.29.0"` in both crates (commit
  `78b74dd2ccc84e6d5f008138fe87049ef8f3c4c7`); `Cargo.lock`'s source line, nothing else. The
  crate's diff from v0.26.0: `magazine.rs` and `magazine_write.rs` (with their tests) are
  new, `VERSION` is 10, `Origin::Magazines`, and the header gains `magazine` and `issues`;
  no new dependency, nothing changed for formats 1–9. `THIRD_PARTY.md` names the tag;
  `atlaspack::READER` is `atlas-pack v0.29.0`, so the index's packs are read again once (a
  format 10 pack refused as newer before is then read).
- A pack of format 10 in `Maps and Guides/` (put there by hand) is read like any other: its
  sort is a new `Sort::Magazines` (word `magazines`, said *Magazines*; the source's origin
  `magazines`, or a header with issues), its card says *Magazines*, and it's of no game: it's
  never linked to a game by its title (a magazine's title is never a game's), nor offered
  with one. The tests' "newer format" packs are now version 11.

**D246 What a magazine's pack holds** (`desktop/core/src/magpack.rs`).
- One pack per magazine title, its id `magazines-<slug>-<8 hex digits>`: the magazine's
  folder's name in `Magazines/` (without case) made safe for the contract's id rule, with
  8 hex digits of its SHA-1 (as a guidebooks' pack id, D236). Taken from the folder, not
  `magazine.json`'s title, so a title put right keeps its id, and a newer file replaces the
  older one in Atlas. Its file on a device: `<Title> - Magazines.atlaspack`.
- The magazine's title (at most 200 characters, else the folder's name) and publisher (at
  most 100), from `magazine.json`.
- Its issues, oldest first (the Magazines page's order), each with:
  - its title: *Issue 42* for a whole number (`042` is *Issue 42*), else its file's name;
  - its date only when it's `YYYY-MM` or `YYYY-MM-DD` (the contract's; a bare year says
    nothing), its number only when it's a whole number;
  - its pages' text only when the Magazines page has read it (`magtext`, M40), cut to its
    pages and left out when it's over the contract's 64 MB: nothing is read for the pack;
  - its cover: the picture chosen for it, else its first page (a comic's first picture, a
    scanned PDF's), made at most 512 pixels on its longest side and a JPEG of at most
    512 KB (quality 85, else 70, 55, 40); none when it has no picture;
  - the games ticked in it (`Issue.games`, D145; unticked suggestions never), at most 200
    (the contract's), each with its title, its system as Game Repo names it (*Game Boy*),
    its pages as runs `[first, last]` within the issue (at most 50; a game with no pages, or
    none within the issue, is on all of them), and its `gameId` (D247's below).
  - A CBR, or a `.cbz` that isn't a ZIP, is made a CBZ on the way, as a guidebook is (D236);
    a PDF and a CBZ go as they are.
- What the contract's bounds can't take is left out, with why in a sentence (shown on the
  Magazines page and in a plan's *left*): a file not in the magazine's folder or not there,
  not a PDF/CBZ/CBR, empty, over 16 GB, pages that can't be counted, none, or over 100,000.
  At most 1,000 issues: the newest 1,000 go. A magazine with no issue that can go has no
  pack. A pack whose description would be over the crate's 4 MB isn't made: the crate's
  sentence says why.
- `gameId`: Atlas joins an issue to a game by it first. A game's id in Atlas is its pack's
  id, so it's the game's first linked pack of maps and guides (`packs.json`, by pack id),
  else its guidebooks' pack (D236); a game with neither has none, and Atlas joins it by
  title and system. Game Repo's system names may not be Atlas's (unverified), which would
  stop that join when both name one.

**D247 On Game Repo Go: *Maps and guides*' group *Magazines*.**
- `GET /v1/packs` lists every magazine's pack (one with an issue that can go) under a group
  of its own, *Magazines*, after the games' groups, with its sort `magazines`, its issues
  (`Pack.issues`), and its size and pages once it's made (else its size reckoned from the
  issues). Go's page shows it with a book for its cover, *N issues · N pages*, and *A
  magazine's issues*.
- It's installed on its own, through the same *Install*, *Remove* and updates as any pack
  installed on its own (D225–D229): a plan asked for by its pack id gives it as a pack file
  (role `pack`, place `atlas`) at `/v1/packs/<id>/made/<recipe>`. Not made yet, it's made in
  the background, the plan isn't ready (its size reckoned, no SHA-1), and its address answers
  202 until it's made; Go waits, as for a guidebooks' pack (D227, D237).
- Never offered with a game, nor on a game's page or plan: it's of no game, one file per
  magazine and often large (every issue whole), so it's the person's to install.
- Android: not offered, as every pack (trial T2, D223).

**D248 Made once, by Game Repo Server, and made again on a change.**
- Made by Game Repo Server when a device asks for it, into its data folder's
  `magazines/<packId>/` (the guidebooks' cache and ledger, D237, now shared:
  `guidebooks::Cache::make_with`, and the server's maker thread, `maker_in`), never the
  library. Its recipe is a SHA-256 of what goes in (each issue's file, size and time, its
  text's and chosen cover's, its title, date, number and games, the magazine's title and
  publisher, and the maker's version), so it's made once for a magazine as it is; two kept,
  each dated after the last.
- A magazine changed since its pack was made (an issue added, a game ticked, a cover chosen)
  is made again when the library's packs are listed, so a device that keeps it on its own
  takes the newer one at its next read of the library (D229's newer copies). (The guidebooks'
  packs are made again only when a game's plan asks for them: unchanged.)

**D249 The Magazines page says it.** An issue's panel has a line under its games: *Goes to
Atlas in <magazine>'s pack (N issues; its size, made <date>)*, or *Game Repo Server makes it
when a device asks for it*, or *makes it again … it was <size>*; an issue that can't go
says *Not sent to Atlas:* and why. Read from the server's cache (`magpack::annotate`, the
`magazines` command), without reading the issues' files. Nothing to set: every magazine is
offered, and a device installs what it wants.

Tests:
- `core` `atlaspack`: `a_pack_of_magazines_is_read_and_its_sort_is_magazines` (written by the
  crate); the version is 10, the newer-format checks use 11. `core` `maps`: a format 10 pack
  refused before is read again with the new `READER`, sort `magazines`.
- `core` `magpack`: `a_magazines_pack_is_made_once_made_again_on_a_change_and_read_back_by_atlass_crate`
  (a made-up magazine with a PDF, a CBZ and a CBR, an empty issue and a damaged one; read back
  with the crate: issues, titles, dates, numbers, text, covers scaled, CBR made a CBZ, a
  game's runs, system and `gameId`, made once, made again on a change),
  `the_magazines_page_says_its_pack_and_the_issues_that_cant_go`,
  `the_contracts_bounds_leave_out_what_cant_go`, `a_magazines_pack_id_is_safe_stable_and_its_own`.
- `serve` `client`: `a_magazines_issues_go_to_atlas_in_a_pack_of_their_own_installed_on_its_own`
  (listed under Magazines, not on a game's page; a plan not ready, then made; read back;
  `/file`; an issue added makes it again on the list's read, and Go's sync takes it; removed).
- `device` `packs`: `a_magazines_pack_on_its_own_goes_in_and_is_replaced_only_by_a_newer_one`.
- `client_page.py` 13d2: a magazine is its own pack under *Magazines*, last; *Install* brings
  it (format 10, both issues), *Remove* takes it out. `desktop_page.py`: the issue panel's
  line.
- Made-up magazines and the crate's own reading only: never Atlas itself.

For the Atlas side: nothing asked. Whether Atlas's system names are Game Repo's is worth a
look (D246's `gameId`).
### Maps and Guides notes, part 13: Install Atlas on Game Repo Go (D250–D255, built 2026-11-23)

Jerred asked for an *Install Atlas* button in Game Repo Go: Atlas "is no longer a trial build
and has a built in updater so it only needs the initial install". Go installs Atlas once, on
a press, and never updates it, because Atlas updates itself (Atlas 0.27.0's updater, on
Windows and in the Linux AppImage). Facts from Atlas v0.29.0 (`78b74dd`): `release.yml`,
`linux-appimage.yml`, `linux-release.yml`, and `apps/desktop/src-tauri/tauri.conf.json`
with `tauri.windows.conf.json`. Claude's defaults below, followed unless Jerred says
otherwise. The code is `desktop/device/src/atlas_install.rs` (fetching, checking and
installing), `atlas.rs` (finding Atlas) and `web/client/atlas.js` (the block and its links).

**D250 Where Install Atlas shows.** Settings › Maps and guides for Atlas, on Windows and
Linux (the Steam Deck), never on Android (`atlas_install_state`'s `offered`: where maps and
guides go to Atlas, on a system Atlas's releases have a build for, `windows-x86_64` or
`linux-x86_64`). A block *Atlas*, above *Atlas's program*:
- Atlas not installed: *Atlas isn't installed on this device.*, *Install Atlas*, and what it
  does (where the AppImage goes on Linux; for you only, no administrator, on Windows), and
  that Atlas updates itself from then on.
- While it works: *Looking for Atlas's latest release…*, *Downloading Atlas 0.29.0… 12 MB of
  98 MB* with a bar, *Installing Atlas…* (the backend says "atlas" as it goes; the page reads
  `atlas_install_state` again).
- Installed: *Atlas 0.29.0 is installed:* and where (the version as Windows has it, or the
  one just installed), *Atlas updates itself, so Game Repo Go never changes it.* No update
  button, ever. On Linux an AppImage that can't be run is said so (*Is executable*).
- A refusal is said in the block, plainly (below), and the button stays.
- The links: wherever Go says Atlas wasn't found. *Show in Atlas* (a game's page, the big
  screen, Maps and guides) answers *Atlas wasn't found on this device: install it, or set
  where it is in Settings › Maps and guides for Atlas.* with *Install Atlas* on the message
  (`sayAtlas`; Settings opened at the block); the launch line's *It isn't there now.*
  (D241) has an *Install Atlas* button beside it while Atlas isn't installed
  (`atlas_launch`'s `installable`); *Atlas's program*'s note says to install it with
  *Install Atlas*.
- Never on its own: nothing is fetched until the press, and nothing is ever installed over
  an Atlas that's there (the command refuses: *Atlas is installed already … It updates
  itself.*).

**D251 Whether Atlas is installed** (`atlas::installed`, which *Show in Atlas*'s `find` now
uses too):
- The program set in Settings (*Atlas's program*), when it's a file, as D224 takes it.
- Windows: Atlas's uninstall key, then the program registered for `.atlaspack` (D224).
  Tauri v2's NSIS template (`installer.nsi`, tauri-bundler 2.10.6, the nearest to Atlas's
  `@tauri-apps/cli` 2.12.4 that was at hand) writes
  `Software\Microsoft\Windows\CurrentVersion\Uninstall\<productName>`, so `…\Uninstall\Atlas`,
  under `SHCTX`: `HKEY_CURRENT_USER` for the `currentUser` install mode, Tauri v2's default.
  Atlas's configs set no `bundle.windows.nsis.installMode` (`plugins.updater.windows.
  installMode: "passive"` is the updater's way of running the installer, not where it
  installs), so HKCU; HKLM is read after it for a copy installed another way. Values:
  `DisplayName` (must be `Atlas`), `DisplayVersion` (shown), `DisplayIcon` (the program in
  quotes, read with `program_of_command`), else `InstallLocation` (quoted) with
  `MainBinaryName`; only a program that's there counts (`from_uninstall`).
- Linux: the AppImage Atlas's settings name (`linuxAppImage`, what it last started from)
  when it's there and can be run (a mode with an x), else `~/Applications/Atlas.AppImage`
  when any file is there: Go never writes over one, so one that can't be run is still
  Atlas, said so. Before this, Go on Linux asked for Atlas's program to be set for *Show in
  Atlas* (D224); it now finds the AppImage as the launch line does.

**D252 Getting the file, and checking it.**
- `https://github.com/DrFlGd/Atlas/releases/latest/download/latest.json`, the latest
  release's update file, as Atlas's own updater reads it; this system's entry in
  `platforms`. None: *Atlas's latest release has no build for this system yet.* (Atlas's
  `release.yml` leaves Linux out of `latest.json` when the AppImage didn't build.)
- Only a file of Atlas's releases: the entry's `url` must be
  `https://github.com/DrFlGd/Atlas/releases/download/<tag>/<name>`, plain parts, `<name>` an
  `.exe` on Windows and exactly `Atlas.AppImage` on Linux (`build_of`). Redirects are
  followed by hand, at most five, only to the release's own address or over HTTPS to
  GitHub's hosts for release files, `objects.githubusercontent.com` and
  `release-assets.githubusercontent.com` (`may_fetch`); anywhere else is refused and named.
- Fetched with `ureq` (rustls, as `gamerepo-core`'s downloads; the proxy from
  `HTTPS_PROXY`/`NO_PROXY`), as `GameRepoGo/<version>`, a broken connection tried once more.
  Go's own updates use tauri-plugin-updater inside the window, which the device crate (and
  the page test's stand-in for the app) can't, so only its minisign checking is shared
  (`update::decode`).
- Downloaded with progress to `atlas-download/<name>.part` in Go's data folder, checked as
  it comes against the entry's `signature` and Atlas's updater key: minisign, Ed25519 over
  the file's BLAKE2b (`minisign-verify`'s stream check). A signature by another key is
  refused before anything is downloaded. No version is asked of the trusted comment: the
  Tauri CLI's default signature names only the file (Game Repo's own carry a version, D137).
- **Atlas's key is pinned in Go's source** (`atlas_install::PUBKEY`), copied exactly from
  `plugins.updater.pubkey` in Atlas's `tauri.conf.json` at v0.29.0 (minisign key
  `D07A3EBAB3B43CC1`). **If Atlas ever rotates its updater key, `PUBKEY` must change in Go
  with it**, or Go refuses every new release as not matching.
- A file that doesn't match: deleted, nothing installed, *The Atlas downloaded doesn't
  match Atlas's signature, so it was deleted and nothing was installed.* The download
  folder is emptied whatever happens, and at the start of each install.
- Atlas's Windows installer has no Authenticode signature (Atlas's notes: Windows shows
  "Windows protected your PC"); Go checks the updater's signature instead, which is the
  same check Atlas's updater makes.

**D253 Installing.**
- Windows: the installer is renamed from `.part` to its own name and run silently (`/S`)
  for this user, with no window (`run_alone`, `start_alone`'s command waited for), on the
  install's own thread while the page says *Installing Atlas…*; at most 15 minutes. Atlas's
  installer is `currentUser` (`RequestExecutionLevel user`), so no administrator is asked;
  one that asks (Windows' error 740) is said and not run. A code other than 0 is said.
  Then Atlas is looked for again: found, *Atlas … is installed*; not found, said. The
  installer is deleted. Tauri's template, run silent, also makes the Start menu and
  desktop shortcuts and doesn't start Atlas (no `/R`).
- Linux and the Steam Deck: the checked AppImage goes to `~/Applications/Atlas.AppImage`,
  where Atlas's release notes say to put it and the launch line looks (D241): the folder
  made when needed, the file moved beside it, mode 755, then hard-linked into place, which
  never replaces a file (a folder that can't take links: renamed after a last look), and the
  temporary name removed. An `Atlas.AppImage` (or a link) already there is never written
  over: the install is refused before anything is fetched, and that file counts as Atlas
  (D251).
- After installing: Go's launch line follows (`follow_atlas_line`): *Start Atlas with my
  games*, not set, turns on now the AppImage is there (D242), and the PC games Go added to
  Steam get the line; Settings reads everything again.

**D254 No desktop entry or file type on Linux.** Atlas writes none when it starts (its
`linux.rs` and `lib.rs` keep only `linuxAppImage` in the shared settings), and
`linux-appimage.yml` builds only the AppImage (SteamOS's system can't be changed). Writing
one well needs Atlas's icon out of the AppImage and a `.desktop` file Go would then own
across Atlas's own updates: not trivial, so left out. Atlas is started from Go (*Show in
Atlas*), from Steam (the launch line) or from the file.

**D255 The tests' stand-in.** `gamerepo-cli client-ui` (the page test's stand-in for Go,
never Go itself) reads `GAMEREPO_TEST_ATLAS_RELEASES` (in place of
`https://github.com/DrFlGd/Atlas`) and `GAMEREPO_TEST_ATLAS_KEY` (in place of `PUBKEY`) and
hands them to `App::set_atlas_source`. A build-time variable, as Android's update test uses
(`GAMEREPO_UPDATE_FILE`, D139), wasn't taken: CI runs the page test with the release CLI it
builds anyway.

Tests:
- `device` `atlas_install`: `latest_json_gives_this_systems_file_of_atlass_releases` (each
  system's entry; Windows only, no signature: *no build for this system yet*; another host,
  repository, path, name or `..`: refused), `redirects_are_followed_only_to_githubs_hosts_for_release_files`,
  `a_file_is_checked_against_atlass_signature_good_bad_or_missing` (a test key made with the
  `minisign` crate; a changed byte, another key, Atlas's real key, a missing or unreadable
  signature), `the_pinned_key_is_atlass_and_reads`,
  `the_appimage_goes_into_applications_runnable_and_never_over_one_there` (folder made, mode
  755, nothing left beside it, never over a file or a link), and on Linux
  `atlas_is_installed_from_its_latest_release_checked_and_a_bad_one_leaves_nothing` (a stand-in
  release server: a file on another server, a changed file, another key, a redirect to another
  host, no release, no Linux build, then the whole install through GitHub's redirect and a
  second press refused before fetching).
- `device` `atlas`: `atlas_is_read_from_its_uninstall_key_as_tauris_installer_writes_it`
  (the values as `installer.nsi` writes them, without `DisplayIcon`, with an icon index, a
  variable, no version; another product, `..`, nothing usable),
  `on_linux_atlas_is_its_appimage_where_atlas_says_else_in_applications`, and `find` with
  the user's folder.
- `client_page.py` (Linux): a stand-in for Atlas's releases (Python's `http.server`;
  `latest.json` reached through a 302 as GitHub's is) with a made-up AppImage signed with a
  test key in pure Python (`tools/update_files.py`'s Ed25519). *Show in Atlas* with Atlas not
  found has *Install Atlas*, which opens Settings at the block; with no AppImage the block
  offers it and the launch line links to it; a changed file is refused and leaves nothing
  (no `~/Applications`, no download folder); then `~/Applications/Atlas.AppImage` in the
  made-up home, mode 755, the block says *Atlas 0.29.0 is installed* and where with no
  button, the launch line names it, *Start Atlas with my games* is on and Zeta's launch
  options have it, and *Atlas's program*'s note says *Show in Atlas* starts it.
- Not run: a real installer or AppImage, GitHub itself, Windows. The Windows code
  (registry reading, the silent installer) was compile-checked for `x86_64-pc-windows-gnu`
  in a scratch crate, not run; the uninstall key's values are from Tauri's template, not read
  from a real Atlas install.

For the Atlas side: nothing asked. If Atlas changes its updater key, its release's file
names, the install mode, or `latest.json`'s shape, Go has to follow.

The contract's rev 50 (2026-11-23): Atlas Importer now finds the library on its own. It
reads Game Repo's `config.json` (`%APPDATA%\io.github.drflgd.gamerepo\config.json`, or
`$XDG_CONFIG_HOME/io.github.drflgd.gamerepo/config.json` on Linux), takes its `library`
field, else `~/Game Repo`, and writes packs to `Maps and Guides` in it. Nothing to build:
`config::app_dirs`, `Config::library` and `default_library_path` already match, and their
comments now say Atlas counts on these names. Renaming the app folder, the file, the field
or the default library means telling the contract first.

### Maps and Guides notes, part 14: Atlas 0.38.0, 3D maps and video guides (D256–D258, built 2026-11-30)

The contract's revisions 52–69 (2026-11-23 to 2026-11-29), read at revision 69, and its
catch-up entry for Game Repo of 2026-11-29: Atlas wrote two new pack versions since
Game Repo took v0.29.0, 11 (3D maps, Atlas 0.31.0) and 12 (video guides, Atlas 0.38.0),
and with v0.29.0 every pack with a 3D map or a video was refused as needing a newer
version. Jerred asked to review the contract and have the required updates made. Claude's
defaults below, followed unless Jerred says otherwise. Unchanged since 0.29.0, as the
contract checked: the description's required fields, the folders and the `.part`
hand-over, the start options, `packsFolder`, Atlas Importer reading `config.json`'s
`library`, the Steam launch line and the updater key Install Atlas pins.

**D256 Atlas 0.38.0 by its tag (formats 11 and 12).**
- Both crates take `tag = "v0.38.0"` (commit `26bdb15`), the newest tag, together;
  `atlaspack::READER` is `atlas-pack v0.38.0`, so the index's packs are read again once and
  those it kept refused (versions 11 and 12) are read. No API the code uses changed.
- What's read: each map's `scene` (true only from version 11, as the crate reads it) and
  a guide's type `video`. A map's model files (`scene/`) and a pack's videos
  (`videos.json`, `videos/`) are never read, and no video, poster or video's page a pack
  names is ever fetched (the contract's rule for every address in a pack).
- `contents.videos` and `contents.videoFiles` come in Atlas's next release, with the
  crate's `read_videos`: v0.38.0's `Counts` drops them, so they're read whenever they
  appear (`Description::has_video`, the pack page's line on videos' files) and nothing else
  waits on them. Listing a pack's videos on a game's page waits for `read_videos`.
- The "too new" fixtures in the tests are version 13 now.

**D257 The 3D and Video marks.**
- A pack with a map that has a 3D model gets a *3D* mark, and a pack with a video guide
  (or videos listed) a *Video* mark: on its card and list line in Maps and Guides, at the
  start of its page's facts, on a game page's pack rows, and on Game Repo Go's *Maps and
  guides* and a game's packs (the big screen too). Each map with a model is marked in the
  pack page's Maps list.
- A video guide's pages are videos: counted apart (`Description::pages` gives guide, wiki
  and video pages) and said as *N videos*, never in the guide pages. The pack page lists it
  with the video icon under *Guides, wikis and videos* (the heading stays *Guides and
  wikis* without one).
- Maps and Guides' *Has* filter gains *3D maps* (`3d`) and *Videos* (`video`); a video
  guide isn't a `guide` kind.
- The wire's `Pack` gains `video_pages`, `has_3d` and `has_video` (each `serde(default)`,
  so an older Server reads as none); `guide_pages` no longer counts a video guide's pages.

**D258 Room for big packs on Game Repo Go.** The contract: packs with 3D models run to
hundreds of megabytes, and a pack with its videos (Atlas Importer's *Include videos*, off at
first) to many gigabytes, so check free space before sending one and copy with progress.
- Packs are counted against the drive of Atlas's packs folder (`crate::rooms`, each
  folder's bytes grouped by drive, `same_drive`), not the ROMs folder's: *Download…* says
  the room there when it's another drive, and *Start downloads…* gets a *Free for maps and
  guides* row. *Start downloads…* now counts queued games' ticked packs at all (it asked the
  library with packs off before).
- *Install* on Go's *Maps and guides* and a game page's *Download its ticked packs* say
  there isn't room and are disabled when a pack doesn't fit, and the backend refuses them
  too (`pack_install`, `download_packs`).
- The queue checks room per drive before anything of a game or pack is fetched
  (`check_room`, after `to_fetch`): each file's size less a kept `.part`, packs counted
  last; one that can't fit fails at once with a sentence naming the folder, what it needs
  and what's free, games included (before, they failed part-way with the system's "No space
  left on device"). A drive whose free space can't be read is taken to have room, as
  before. A drive that fills up anyway gets its own sentence, and what came is kept for Try
  again.
- Moving Go's packs to a packs folder on another drive (`packs::move_from_with`) checks room
  first: nothing moves and the record is unchanged when they don't all fit, and Settings ›
  Maps and guides for Atlas says so until there's room (`status.atlas.not_moved`). Before, a
  failed copy was retried, gigabytes at a time, at the start of every download.
- Progress: a pack's download already showed its bytes in the queue like a game's file.
  Moving packs between drives still shows none (no channel for it yet), and still runs on
  the queue's thread.



- crates.io was reachable on 2026-10-16 and the workspace built online. It has been
  blocked in many cloud sessions, so `vendor.yml` pushes the dependencies of every crate
  but the window's to a `crates-vendor` branch whenever one of their `Cargo.toml`s
  changes, and a session can
  build offline from it (CHANGELOG.md, "For agents").
- The Tauri apps build in a cloud session once WebKitGTK is installed (CHANGELOG.md, "For
  agents"), and Game Repo Server's program runs there under Xvfb; the backend is tested
  with `gamerepo-cli serve` + `tests/tauri_shim.js` in the pre-installed Chromium. The
  installers build only in CI.
- CI reports and acceptance screenshots land on a `desktop-ci-windows` branch.

---

## 9. Risks

- **Scale**: multi-TB libraries and 100k+ file platforms. Mitigated by one-pass hashing,
  incremental scans, the zip CRC fast path, resumable jobs, SQLite, and virtualised lists
  in the UI.
- **Provider terms and rate limits**: ScreenScraper throttles aggressively; IGDB requires
  a Twitch app. Mitigated by caching every response, the offline LaunchBox DB as fallback,
  and per-provider limiters.
- **Destructive operations**: a bad rename over a curated set is painful. Mitigated by
  non-destructive default, dry runs, and the journal so every move can be undone.
- **Steam's files**: `shortcuts.vdf` is binary and Steam rewrites it. Mitigated by writing
  only while Steam is closed, backing up first, and keeping our shortcuts identifiable.
- **Conversions that lose data**: a CHD made with the wrong mode, an RVZ of a scrubbed
  ISO, a CD ripped to ISO without its audio tracks. Mitigated by verifying every result
  against the DAT or by round trip before an original is journalled, and refusing lossy
  conversions unless asked.
- **External tools** (`chdman`, `dolphin-tool`, `maxcso`) change their command lines
  between versions. Mitigated by doing what the app can itself (it writes CHD, CSO and
  ZSO, so only dolphin-tool and innoextract are used) and finding tools without
  downloading them (D14). CI doesn't run the real tools: the CHD tests compare with
  chdman's own CHDs committed in `tests/fixtures/discs/` and CI runs chdman's `verify`
  on the CHDs the app writes; RVZ is tested with a Python stand-in for dolphin-tool
  (`tests/fixtures/fake_dolphin_tool.py`, started by `fake_dolphin_tool.cmd` on Windows).
- **Format edge cases**: headered dumps, multi-track discs, nested archives, MAME merge
  modes. Mitigated by fixtures per edge case and by leaning on how Igir/RomVault handle
  them.
- **PC game identification** is inherently fuzzy. Mitigated by the review step and the
  manifest keeping the original filename.

---

## 10. Decisions taken (Jerred, 2026-10-16)

- **D1 Stack:** deferred to Claude with the requirement that it be performant on large
  data sets, with SCAD Workshop and Model Library as reference. → Rust core + Tauri 2 +
  Preact, seeded from Model Library (section 5).
- **D2 UI form:** native desktop application.
- **D3 Platform:** Windows only for now. Code stays portable; CI builds and tests Windows.
- **D7 Frontends:** ES-DE and Steam are what's used. They are the export targets through
  Phase 5; others come in Phase 8.
- **D8 Metadata providers:** no accounts assumed; providers and credentials are
  configurable in Settings.
- **Requirements added (Jerred, 2026-10-16):** documents attached to a game (manuals,
  guides, posters…), section 3.8; compression, decompression and conversion (zip, CHD,
  RVZ…), section 3.9.
- **D12 Preferred storage formats:** cartridges → zip, CD/DVD systems → CHD,
  GameCube/Wii → RVZ, PSP → CSO, PC → 7z; each changeable per platform in Settings.
  As built, Convert writes ZIP (TorrentZip), CHD, CSO, ZSO and RVZ (`platforms::formats`);
  7z and RAR are read, not written, so PC games keep the format they came in.
- **D13 Where documents live:** with the scraped media in the library's own folder,
  `_library/games/<platform>/<Game Name>/docs/`. Scraped content is tied to the ROM's
  hash, and to the game id for PC games (section 4, "Game identity").
- **D14 External tools:** dropped into the app's `tools/` folder, or pointed at in
  Settings; not downloaded by the app. *Revised by D178 (Jerred, 2026-10-24): Settings ›
  Tools' Get it… downloads pinned builds of dolphin-tool and innoextract and checks them.*
- **D15 Folders with games:** kept in the library (`library.json`), re-pointed on a
  computer where a folder's path differs (for now; per-computer lists may follow). As
  built, a folder inside the library is stored relative to it, so it follows the library
  anywhere; re-pointing any other folder (`roots::update`) changes its path in
  library.json, so it changes for every computer that opens the library.
- **D16 Scanning ZIPs:** trusted by default (matched by the CRC32 and size they record);
  a Settings option unpacks and hashes every file in them.
- **D4 Arcade scope:** MAME/FBNeo in Phase 7.
- **D5 Touching originals:** allowed, as an explicit choice: rename in place, or move
  into the common library folder nested by platform; otherwise originals are not
  touched. The naming convention is a Settings option (3.3).
- **D6 PC game folder:** `PC/<Title> (<Year>)/install|extracted|patches|extras` with
  `game.json`; scraped media goes in `_library/games/` with everything else's (3.5).
- **D9 License:** MIT.
- **D11 Index:** SQLite (section 4).
- **D10 Name:** **Game Repo**, as the repository is called (Game Library, Game Shelf and
  Game Vault were offered). Crates `gamerepo-core` and `gamerepo-cli`, app id
  `io.github.drflgd.gamerepo`, default library folder `~/Game Repo`.
- **D17 Starter DATs:** downloaded on request from libretro's public copy of the No-Intro
  cartridge DATs and imported for platforms without one; newer DATs imported by hand
  (not shipped in the installer: each group publishes its DATs on its own terms).

- **D18 Devices (taken 2026-10-17):** the devices are muOS, Knulli and ROCKNIX
  handhelds, and Android or Linux running ES-DE. Their device profiles come first
  (3.10); none of them needs a client app of its own (browser, WebDAV and sync cover
  them). For Windows, Android and the Steam Deck, replaced by D84 (2026-10-19).
- **D29 When device profiles come (taken 2026-10-17):** right after Phase 5, as export
  targets for SD cards (Phase 5b), since what they carry is Phase 5's metadata and
  media; serving and syncing over the network stay in Phase 9.

## 11. Open decisions

- **D19, D20** (Phase 2 design): Phase 2 in two halves; originals and duplicates set aside
  on the same drive until emptied. Proposed defaults, followed unless Jerred changes them.

- **D21–D23** (Phase 3 design): collections in the library, systems added by hand, one
  DAT per system when a collection is saved as DATs. Taken 2026-10-17.

- **D24 Add a game and Identify** (Jerred's suggestion, 2026-10-17): one game added on
  its own; one it isn't recognised is identified by searching online sources, brought in
  by ease of integration (3.5). Taken 2026-10-17: Add a game… and Identify with Steam,
  GOG and LaunchBox in Phase 4; ScreenScraper, IGDB and TheGamesDB in Phase 5 (IGDB and
  TheGamesDB moved up from Phase 8); MobyGames was to come in Phase 8 and was dropped by Jerred on 2026-10-18.

- **D25–D28** (Phase 4 design): the PC games folder, import as an Organise change,
  Phase 4's sources, Steam's shortcuts. Proposed defaults, followed in the build
  ("Phase 4 notes"); Jerred asked for Phase 4 to be built and released on 2026-10-17.

- **D30 Scraping and export choices** (Jerred, 2026-10-17): the library keeps the complete
  set of metadata and media, scraped for the library, a collection or a whole DAT; each
  export picks the subset it writes (3.6). Bulk import of documents with a review of the
  pairings, and documents searchable on their own page (3.8). Taken as asked; built in
  Phase 5.
- **D31 Magazines** (Jerred, 2026-10-17, "a later feature"): a magazine collection treated
  like games (3.8). Proposed for Phase 8, after arcade; it reuses the documents page and
  viewer from Phase 5.

- **D32–D35** (Phase 5 design): game folders found by their ROMs' hashes, sources' keys on
  this computer, documents kept by kind beside them, exports keeping what they carry.
  Proposed defaults, followed in the build; Jerred asked for Phase 5 to be built on
  2026-10-17.

- **D36 Layouts the user can change** (Jerred, 2026-10-17): device and frontend export
  layouts are user-configurable, so new firmwares and frontends can be followed: kept as
  JSON specs that can be copied and edited, with a visual editor that shows the expected
  export at folder level, lets the user adjust it and saves a new layout. Taken as asked;
  Phase 5b ("Phase 5b design").
- **D37–D39** (Phase 5b design): layouts as JSON files, built-in ones changed only by
  copying; one export engine; the editor's tree made from the user's own games.
  Proposed defaults, followed in the build unless changed.

- **D40 BIOS files** (Jerred, 2026-10-17): each system's BIOS files kept as a separate
  category, audited for systems missing them, and exported with a set of games for
  another device. Taken as asked; Phase 5b ("Phase 5b design", BIOS files), with D41
  proposed.

D42–D45 are in "Phase 6 design", followed as built ("Phase 6 notes"). D46–D48 are proposed in "Phase 6b design", followed as built ("Phase 6b notes"). New ones get a number here as they come up (next: D259). D256–D258 are in "Maps and Guides notes, part 14" (2026-11-30), Claude's defaults for the contract's revisions 52–69 (Atlas 0.38.0: 3D maps and video guides), followed unless he says otherwise. D250–D255 are in "Maps and Guides notes, part 13" (2026-11-23), Claude's defaults for Jerred's ask for an *Install Atlas* button in Game Repo Go, followed unless he says otherwise. D245–D249 are in "Maps and Guides notes, part 12" (2026-11-23), Claude's defaults for the contract's revision 49 (Atlas 0.29.0, a magazine's issues in a pack of their own), followed unless he says otherwise. D241–D244 are in "Maps and Guides notes, part 11" (2026-11-21), Claude's defaults for the contract's revisions 44–48 (Atlas 0.26.0, the Steam launch line Jerred chose after trial T3) and Jerred's ask for an exit button on Linux, followed unless he says otherwise. D232–D240 are in "Maps and Guides notes, part 10" (2026-11-20), Claude's defaults for the contract's revision 42, block A8 (guidebooks, Jerred's ask), followed unless he says otherwise. D230–D231 are in "Maps and Guides notes, part 9" (2026-11-20), Claude's defaults for the contract's revision 42 (Atlas 0.25.0: the packs folder chosen in Atlas, a pack's own sort), followed unless he says otherwise. D225–D229 are in "Maps and Guides notes, part 8" (2026-11-20), Claude's defaults for the contract's revision 38 (maps and guides on their own on Game Repo Go, Jerred's ask), followed unless he says otherwise. D224 is in "Maps and Guides notes, part 7" (2026-11-19), Claude's default for Jerred's ask (*Show in Atlas* on Game Repo Go, Atlas 0.24.0's tag), followed unless he says otherwise. D214–D223 are in "Maps and Guides: Atlas packs" (2026-11-19), Claude's defaults for building Game Repo's side of the Atlas pack contract, Jerred's ask, followed unless he says otherwise. D207–D213 are in "Mods on installed games, putting a game back, FOMOD and Nexus Mods" (2026-11-01), Claude's defaults for Jerred's ask, followed unless he says otherwise. D197–D206 are in "Cheats and patches" (2026-10-31), Claude's defaults for Jerred's ask (D201, a patched game kept as a variant, his choice on the card), followed unless he says otherwise. D196 is in "Save sync notes, part 9: Switch, Wii U and PlayStation 3 emulators" (2026-10-31), Claude's defaults for the emulators Jerred's go-ahead asked for. D195 is in "Save sync notes, part 8: saves not matched" (2026-10-31), Claude's default for D183's last step, built as Jerred's go-ahead on the remaining save sync work asked. D192–D194 are in "Save sync notes, part 4: emulators of their own" (2026-10-26), Jerred's ask (PPSSPP, Dolphin, ARMSX2 and the other popular emulators, folders set in Go) with Claude's defaults for the rest, followed unless he says otherwise. D180–D191 are in "Save sync and the Devices page" (2026-10-26), Claude's defaults for Jerred's ask, D190 (phones over USB) his choice of Claude's recommendation, the rest followed unless he says otherwise. D179 is in "Setting up Tailscale on the Steam Deck" (2026-10-24), Jerred's agreement to Claude's suggestion, revised and built on 2026-10-25 as he asked (the installer in the app, Game Repo's own since the community script has no licence), with Claude's defaults for the details. D177–D178 are in "The October 2026 review's fixes, convert on import and tool downloads" (2026-10-24): Jerred's asks, with his choice to download and verify the tools (Tesseract's page), the rest Claude's defaults, followed unless he says otherwise. D174–D176 are in "Games on several discs as one" (2026-10-23), Jerred's ask with his choice of a CHD per disc and a playlist, and Claude's defaults for the rest, followed unless he says otherwise. D172–D173 are in "Updating every system's DATs" (2026-10-23), Claude's defaults for Jerred's ask, followed unless he says otherwise. D168–D171 are in "Set aside in History, PC games as a shelf, the Documents grid, a collection's systems" (2026-10-23), Claude's defaults for Jerred's list, followed unless he says otherwise. D165–D167 are in "Adding a system, PlayStation 5 and Redump's own DATs" (2026-10-23), Claude's defaults for Jerred's ask, followed unless he says otherwise. D160–D164 are in "Updates and DLC by their names" (2026-10-23), Claude's defaults for Jerred's Switch and 3DS question, followed unless he says otherwise. D157–D159 are in "The backlog" (2026-10-22), Claude's defaults for Jerred's backlog, followed unless he says otherwise. D150–D156 are in "Jerred's list of 2026-10-22, second part", Claude's defaults for his Library, game page, Videos, Magazines, Documents and collections asks, followed unless he says otherwise. D140–D149 are in "Jerred's list of 2026-10-22", Claude's defaults for his import into a collection, his fixes and the roadmap's C, D and F, followed unless he says otherwise. D139 is in "Game Repo Go's updates on Android" (2026-10-21), Claude's default for part 2 of Jerred's ask for updates, followed unless he says otherwise. D138 is in "More from the sources for PC games" (2026-10-21), Jerred's ask, as he chose it. D134–D137 are in "In-app updates" (2026-10-21), Claude's defaults for Jerred's ask for updates and his choice to keep the repository public, built for a releases repository of its own later, followed unless he says otherwise. D133 is in "Reading a big game once on import" (2026-10-21), Claude's default for Jerred's slow import of a large zipped PC game, followed unless he says otherwise. D131–D132 are in "Two later items: the main DAT in the DAT files list, the big screen's size" (2026-10-21), Claude's defaults, followed unless he says otherwise. D124–D127 are in "Jerred's Steam Deck tryout of 0.5.37" (2026-10-21), Claude's defaults, followed unless he says otherwise. D128–D130 are in "Phase 10 notes, part 3" (2026-10-21), Claude's defaults for Jerred's tryout of PC games in Game Repo, followed unless he says otherwise. D118–D123 are in "Phase 10 design" (2026-10-20), Claude's defaults for Jerred's variants and custom DATs, followed unless he says otherwise. D113–D117 are in "Phase 9e design" (2026-10-20), Claude's defaults for Jerred's list after trying 0.5.33, followed unless he says otherwise. D106–D112 are in "Phase 9c design" (2026-10-20), proposed with Claude's defaults and followed as Jerred asked for 9c to be built. D105 (Jerred, 2026-10-20), PC games unpacked on devices, is in "Device client requirements". D96–D104 are in "Phase 9b design" (2026-10-20): D96, the client's name *Game Repo Go*, is Jerred's; D97–D104 he agreed with the design (PR #44), followed as built ("Phase 9b notes, part 1"). D89–D95 (Jerred, 2026-10-19) are in "Phase 9a design". D84–D88 (Jerred, 2026-10-19) are in "Device client requirements". D78–D82 (Jerred, 2026-10-18) are in "Hardening after the v0.5.18 review", and D83 (Jerred, 2026-10-19) after them. D77 (Jerred, 2026-10-18) is in "Import by system". D71–D76 are in "UI pass 3 design" (Jerred's review of 2026-10-18 and Claude's findings), followed as built ("UI pass 3 notes"); D75's export choice for ES-DE is Jerred's. D49–D54 are in "Collections rework design". D55–D56 are in "PC game page design", D55 followed as built and D56 built in Phase 8b as D66. D51 was dropped (Jerred, 2026-10-18); D52 was built as D67. D57–D61 are in "Phase 7 design", followed as built ("Phase 7 notes"). D62–D68 are in "Phase 8 design": D65 chosen by Jerred, the rest proposed with the scope he agreed; D62–D68 followed as built ("Phase 8a notes", "Phase 8b notes", "Phase 8c notes"). D69 is Jerred's list for the UI pass after Phase 8 (2026-10-18), built as "UI pass 2 notes": in Collections, "made from" becomes "source", the games are shown as the Library shows them, Export appears once (not on the page and again in the top bar), and the collections sit in a ribbon of their own on the left, as Model Library's and SCAD Workshop's subcategory views do; a game's page has a collapsible ribbon on the right showing its scraped media; the pages are left-aligned, not centred; Audit gets ways to view a system other than one long list; and BIOS files drops its choice of systems (those with games, with files missing, every system) for every system with a search field. D70 (Jerred, 2026-10-18): ScreenScraper is asked with as many threads as the account allows, and a game's picture sits in a fixed square box ("Scraping threads and the game picture").

---

## 12. Next steps

1. ~~Phase 0: seed the repository from Model Library, drop the 3D pieces, rename the crates,
   add the SQLite index and CI, write CHANGELOG's "For agents".~~ Done (Phase 0 notes, 7).
2. ~~Write `docs/dat-formats.md` and `docs/platforms.md`.~~ First versions written with the
   Phase 1 design; they grow as platforms are added.
3. Phase 1: scanner, DAT import and audit, verified end to end on one real No-Intro set.
   Built (Phase 1 notes); the real-set check is Jerred's.
4. ~~Merge Phase 1 and release v0.1.0.~~ Done 2026-10-16 (PR #4).
5. Phase 2: design written ("Phase 2 design"); 2a built ("Phase 2a notes"), merged and
   released as v0.2.0; 2b built ("Phase 2b notes").
6. Phase 3: design written ("Phase 3 design", D21–D23) and built ("Phase 3 notes").
7. Phase 4: design written ("Phase 4 design", D25–D28) and built ("Phase 4 notes"); 2b, 3
   and 4 merged and released together, as Jerred asked (2026-10-17) as v0.4.0.
8. Phase 5: design written ("Phase 5 design", D32–D35) and built ("Phase 5 notes"). Next:
   Phase 5b, device profiles for SD cards (D18, D29).
9. Phase 5 merged and released as v0.5.0 (2026-10-17). Phase 5b: design written
   ("Phase 5b design", D36–D41), with layouts the user can change (D36) and BIOS
   files (D40), and built ("Phase 5b notes"). Merged on Jerred's go-ahead.
10. Phase 6: design written ("Phase 6 design", D42–D45) and built ("Phase 6 notes"); released as v0.5.2.
11. Phase 6b: metadata by source, variants, delete and scrape again (Jerred,
    2026-10-17); built ("Phase 6b notes", D46–D48), released as v0.5.3.
12. The UI pass (v0.5.4), the Collections rework with bringing games in and Help (D49–D54,
    v0.5.7 and v0.5.8), PC games on the shared game page (D55, v0.5.9), Phase 7 (arcade,
    v0.5.10), Phase 8 (8a v0.5.11, 8b v0.5.12, 8c v0.5.13), UI pass 2 (D69, v0.5.14),
    UI pass 3 with collection groups (D71–D76, v0.5.16), import by system (D77, v0.5.17)
    and a new system's own folder (v0.5.18): all released.
13. Hardening after the v0.5.18 review (D78–D82): the eight batches in that section, in
    order, each a pull request merged on Jerred's word. Batches 1 and 2 are released
    (v0.5.19), batch 3, exports and collections, is v0.5.20; batch 4, the interface, is
    v0.5.21; batches 5 (metadata, PC games and magazines) and 6 (one Import page) are
    v0.5.22; batch 7, the rest of CI and the tests, is v0.5.23; batch 8, groups on devices
    (D81), is done, which finishes the review's batches.
14. Then Phase 9, the device client ("Device client requirements", D84–D88): 9a Game Repo
    Server on Windows, 9b the client for Windows and Android with ES-DE, 9c the Steam
    Deck, 9d later. 9a's design ("Phase 9a design", D89–D95) is agreed (Jerred,
    2026-10-19) and is built in three pull requests; the first, the groundwork in the core,
    is v0.5.27 ("Phase 9a notes, part 1"); the second, the server and the stand-in device
    from the CLI, is built ("Phase 9a notes, part 2"); the third, the tray app, Settings ›
    Serve to devices and the installers, is built ("Phase 9a notes, part 3"), all in
    v0.5.28. Next is 9b, the client for Windows and Android ("Phase 9b design", D96–D104,
    agreed 2026-10-20), in three pull requests: the first, Game Repo Go's backend and the
    server's additions, is built ("Phase 9b notes, part 1"); the second, the pages and the
    Windows app with its installer, is built ("Phase 9b notes, part 2"); the third,
    Android, is v0.5.32 ("Phase 9b notes, part 3"). Reading magazines' text and videos as
    a section of their own, then later, were built in 2026-10-22's list (item 17).
15. Phase 9 is done through 9e (v0.5.35); 9d (the server on a NAS, access from outside the
    home network, muOS-style handhelds) is later. Jerred's import notes of 2026-10-20 are
    built ("Jerred's import notes"). Next is Phase 10, variants and custom DATs ("Phase 10
    design", D118–D123), in two pull requests: the custom DAT, the suggestions and the tags
    with variants everywhere games show (built, "Phase 10 notes, part 1"), then several
    DATs per system on the Audit page (built, "Phase 10 notes, part 2"), both v0.5.37.
    Later: Android games (APKs), added to the roadmap by Jerred, 2026-10-20.
16. In-app updates ("In-app updates", D134–D137; "Game Repo Go's updates on Android",
    D139): Windows, the Steam Deck and Android built; Jerred made the signing key, and
    0.5.44 is the first signed release.
17. Jerred's list of 2026-10-22 (D140–D149), in this order: the import into a collection
    with empty collections and the fixes (D140–D143), the wording (D144), magazines' text
    and games (C, D145), videos (D, D146), then shorter dialogs, the lock for two
    computers and large DATs read as a stream (F, D147–D149), released in 0.5.45.
18. Jerred's second list of 2026-10-22 (D150–D156): the Library keeps its place, Previous
    and Next on a game's page, Videos and Magazines laid out as the Library, Documents
    the same kept simpler, and *Remove from collection*; released in 0.5.46.
19. Jerred's backlog (D157–D159): a ranked list of games to play under Collections, with
    Completed beside it and In progress highlighted; released in 0.5.47.
20. Updates and DLC by their names (D160–D164): scene tags and Switch, 3DS and Wii U title
    IDs, the game found by name, Unknown files added as add-ons, the Library's *Updates
    and DLC with their game*, and starter DATs for 3DS and Vita; released in 0.5.48.
21. Adding a system, PlayStation 5 and Redump's own DATs (D165–D167): *Add a system…* from
    a download, a DAT file or a folder, PS5 built in, *Get Redump's DATs…*; released in
    0.5.49.
22. Set aside in History, PC games as a shelf, the Documents grid and a collection's
    systems (D168–D171): files set aside listed and deleted one by one, PC games with the
    Library's filters and views, grids whose small groups sit side by side, and a
    collection's systems under it in the ribbon; released in 0.5.50.
23. Updating every system's DATs (D172–D173): *Update DATs…* in Settings, Redump's own and
    libretro's copies, every version kept to go back to; released in 0.5.51.
24. Games on several discs as one (D174–D176): one Library item, collections with every disc
    and with a game's updates and DLC, a CHD per disc with an `.m3u` playlist; released in
    0.5.52.
25. The October 2026 review's fixes, convert on import and tool downloads (D177–D178): the
    review's Medium and Low findings and UI observations fixed, games converted to their
    system's preferred format as they're imported, *Get it…* in Settings › Tools; released
    in 0.5.53.
26. Setting up Tailscale on the Steam Deck (D179), ahead of the rest of 9d: *Set up Tailscale*
    in Game Repo Go's Settings, with Go's own installer, and a weekly check on the community
    script; released in 0.5.54.
27. Save sync and the Devices page (D180–D196, Jerred, 2026-10-26): saves and states synced
    between devices with versions (RetroArch and the emulators of their own: PPSSPP, Dolphin,
    the PCSX2 family with ARMSX2, DuckStation, Azahar, Flycast, melonDS, mGBA, DraStic, Eden
    and the yuzu family, Cemu, RPCS3), in the background too, and a Devices page for Game
    Repo Go devices, cards, drives and shares, with changes that wait for the next connect.
    It takes in the handhelds with no app (muOS and the like). Released in 0.5.56–0.5.60;
    Jerred took it as tested on 2026-10-31, with Claude's defaults (the emulators' folders
    from their docs). Left as they are: Ryujinx (no saves by title ID), saves not matched
    only for RetroArch, Android's job only sending, no states for Eden, Cemu or RPCS3.
28. Cheats and patches (D197–D206, Jerred, 2026-10-31): cheats kept in each game's folder,
    gathered from libretro's cheat pack, listed and edited on a Cheats page, and taken to
    devices, cards and exports; ROM patches (translations, hacks, fixes) kept with their
    game and applied to a copy kept as a variant; texture packs installed where each
    emulator loads them; PC mods applied as Game Repo Go installs the game. In progress:
    part 1 (cheats kept, gathered and edited), part 2 (RetroArch's cheats on devices
    and exports), part 3 (ROM patches kept, brought in and applied as variants) and
    part 4 (texture packs kept and installed into an emulator on this computer) and
    part 5 (PC mods kept, ordered and installed where the game is on this computer) and
    part 6 (texture packs on Game Repo Go devices, Go installing a PC game with its
    ticked mods) built: done, but for texture packs on cards and drives.
29. Mods on installed games (D207–D213, Jerred, 2026-11-01): an installed PC game checked
    against how it was installed and put back from the library, whoever changed it; mods
    applied to and taken off a game already installed; mods put in by hand recorded as
    theirs; FOMOD installers and the common layouts: done (parts 1–4, v0.5.67–v0.5.69).
    Nexus Mods' API (D212, part 5) left out by Jerred on 2026-11-01.
30. Maps and Guides, Game Repo's side of the Atlas pack contract (D214–D223, Jerred,
    2026-11-19): part 1, the section with a card for each pack, packs linked to games and
    *Open in Atlas*: built ("Maps and Guides notes, part 1"); part 2, packs on Game Repo Go
    devices for Windows and Linux (*Maps and guides for Atlas*): built ("Maps and Guides
    notes, part 2"); part 3, packs read with Atlas's own `atlas-pack` crate, pinned to
    a commit of Atlas's main branch until a release tag: built ("Maps and Guides
    notes, part 3"); part 4, the contract's answers (the pin moved to 60b4666, refusals
    with their kinds, Atlas's real packs folder on Linux, Atlas Importer's unfinished files
    left alone, renames tried again): built ("Maps and Guides notes, part 4"); part 5, Atlas
    0.23.0 by its tag, maps made in Atlas (packs from no site, the maker's own things) and
    Go never putting an older pack over a newer one (D222 revised): built ("Maps and Guides
    notes, part 5"); part 6, the sort of a pack by the contract's rule and Go leaving out a
    pack when a copy it didn't deliver is as new or newer: built ("Maps and Guides notes,
    part 6"); part 7, Atlas 0.24.0 by its tag and *Show in Atlas* on Game Repo Go (D224):
    built ("Maps and Guides notes, part 7"); part 8, every pack in the library on Game
    Repo Go's own *Maps and guides* page, installed on its own (D225–D229, the contract's
    revision 38): built ("Maps and Guides notes, part 8"); part 9, Atlas 0.25.0 by its tag,
    the packs folder chosen in Atlas and a pack's own sort (D230–D231, the contract's
    revision 42): built ("Maps and Guides notes, part 9"); part 10, guidebooks (published
    guides as a PDF, CBZ or CBR) kept beside a game's packs and sent to Atlas in a pack of
    their own for each game, each with a tick (D232–D240, the contract's revision 42, block
    A8): built ("Maps and Guides notes, part 10"); part 11, Atlas 0.26.0 by its tag (format 9,
    routes and a map's own icons), Atlas started with a game on Linux through the game's Steam
    launch options (the contract's line with Copy, *Start Atlas with my games* for Go's own
    games, a game's switch, Jerred's choice after trial T3) and *Exit Game Repo Go* on Linux
    (D241–D244, the contract's revisions 44–48): built ("Maps and Guides notes, part 11");
    part 12, Atlas 0.29.0 by its tag (format 10) and each magazine's issues sent to Atlas in a
    pack of its own, made by Game Repo Server and installed on its own from Go's *Maps and
    guides* (D245–D249, the contract's revision 49): built ("Maps and Guides notes, part
    12"); part 13, *Install Atlas* on Game Repo Go for Windows and Linux, Atlas's latest release
    fetched, checked against Atlas's updater key and installed once on a press, never
    updated by Go (D250–D255, Jerred's ask): built ("Maps and Guides notes, part 13");
    part 14, Atlas 0.38.0 by its tag (formats 11 and 12: 3D maps and video guides read),
    *3D* and *Video* marks, and room for big packs checked on Go before they come
    (D256–D258, the contract's revisions 52–69): built ("Maps and Guides notes, part 14"). A
    newer pack on a device stays there (Jerred, 2026-11-19: nothing travels back). Steam's
    own games are left to Copy (D243); your data beside a pack, and Android wait for the
    contract (D223).
31. Not picked yet (Jerred chooses the next): the rest of 9d (the server on Unraid, access
    away from home over Tailscale, pairing by QR code, downloads on Wi-Fi only),
    Android games (APKs), and GOG installers on devices
    (D110). Smaller: re-applying a new picture size to pictures already exported (M20),
    and pruning Model Library's unused rules from `web/styles.css`.
