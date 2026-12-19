# An in-car hi-fi

A design note for the owner's review. Nothing here is built, downloaded, signed up for or
measured: the state of the game comes from the code on main (`e85ebc9`), and the terms of
each source were read on the providers' own pages on 19 December 2026 and are given in our
own words with a link. Terms change; each is read again before its stage is built. This is
a reading by a developer, not legal advice.

The owner's words: "Add hi-fi (with web radio / the two streaming services / mp3 folder)
as allowed by the respective licenses."

## 1. Today

- All sound is synthesised: three endless sources (engine, tyres, ground) registered with
  Bevy's audio as `Decodable` assets and steered through atomics from one `feed` system
  (`audio.rs`). Nothing plays a file, nothing reads the network for sound.
- The only decoder in the build is the Ogg Vorbis one Bevy's audio brings by default.
- One mute switch (`EngineAudio::muted`, a key and the touch menu) silences everything.
- Each of the eight vehicles has its own cabin (`car_view::Cabin`, `cars/*/cabin.rs`,
  `city_cabin.rs`, `cup_cabin.rs`). The saloon's has a blank radio plate; no cabin has a
  set, and no cabin part can be clicked. Roofs that open are a car option (`Role::Roof`).
- Settings and user files live in the game's home folder (`store`, `M7_HOME`), in the
  browser's storage on the web. The web build has no threads and no file system.

## 2. The sources and what their terms allow

"Player needs" is what the person driving must have; "we need" is what the project must
have before the stage can be built.

| Source | Allowed | How | Platforms | Player needs | We need | Unconfirmed |
|---|---|---|---|---|---|---|
| The player's own music folder | Yes | The game decodes the files itself and plays them through its own mixer | Desktop; browser by picking files (they stay in the browser) | Files in Ogg Vorbis, MP3, FLAC or WAV | One decoding library (section 5) | AAC / M4A files: see below |
| Web radio: eight presets, each editable | Yes: the game is a player, as a browser is | The game connects to the stream's address and decodes it | Desktop in full; browser reduced (section 4) | Nothing; an address to change a preset | A small HTTP client (section 5) | The eight preset stations' own terms, addresses and formats: not read yet |
| A community station directory | Yes, free for free and paid software | Search by name or country, opt-in | Desktop, browser | Nothing | Nothing (no key, no account) | The licence of the station data itself is not stated on its page |
| Streaming service A | Yes, with limits | Only through the provider's own kit: the native kit on its maker's platforms, its web kit in the browser | macOS, iPad, browser. **Not Windows, not Linux** (no kit) | A paid subscription to the service, signed in through the provider's own sheet | A developer key from the owner's developer membership; the provider's mark shown as its identity rules say | Whether engine sound over the music is "synchronising with other content"; games are not mentioned either way |
| Streaming service B | **No** | — | — | — | — | — |

The points behind the table:

- **Folder.** No terms but the libraries' own. MP3's patents have run out (2017); Vorbis,
  FLAC and WAV were always free. AAC is decodable with the same library, but its patent
  pool still licenses makers of decoders: left out until the owner decides (section 8).
- **Web radio.** The game never records, relays or re-publishes a stream; it connects
  the listener to the station as a browser does. The owner has named eight stations for
  the set's eight preset buttons (section 9). A shipped preset is a name in plain
  letters and the station's own public stream address: no logo, no jingle, no claim of
  a tie to the station. **Not yet read: each of the eight stations' own terms** for
  listening through another program, their public stream addresses and their formats.
  That is the first task of stage 4; a station whose terms or stream do not allow it is
  reported to the owner and its button left for the player to fill.
- **Station directory**
  ([its API page](https://api.radio-browser.info/)): free to use in any software and to
  mirror. It asks clients to find its servers by a name lookup, to send the program's
  name as the user agent, and to report each station a listener starts, for its
  popularity count. That last one is the listener's choice of station leaving the
  machine, so the directory is opt-in and a late stage.
- **Service A**
  ([kit page](https://developer.apple.com/musickit/),
  [program agreement, the music kit's section](https://developer.apple.com/support/terms/apple-developer-program-license-agreement/)).
  The kit covers the maker's own platforms, the web and one phone system; Windows and
  Linux are absent. The agreement allows playback for subscribers and sets rules: the
  player starts playback; whole songs; working play, pause and skip; no charge and no
  advertising tied to the music; the music is played only as the kit renders it, not
  changed, not downloaded, and not "synchronised with other content" unless the
  documentation allows it; cover art and titles only beside playback; the web kit is
  loaded from the provider, never bundled or re-hosted; the provider's identity rules
  are followed. Consequences: no cabin sound on this source (plain, with volume), the
  set shows the provider's mark where its rules require, and the engine playing at the
  same time needs the provider's yes or a careful reading before the stage starts. The
  agreement says the program has a yearly fee; that the key needs the paid membership
  was not confirmed on the pages read.
- **Service B**
  ([developer policy](https://developer.spotify.com/policy), in force 7 January 2027;
  [tiers, 8 December 2026](https://developer.spotify.com/blog/2026-12-08-updates-to-spotify-for-developers);
  [web player kit](https://developer.spotify.com/documentation/web-playback-sdk)).
  Its policy lists games among the applications that may not be made, forbids any system
  that overlaps its content with other audio, and forbids pairing recordings with visual
  media. Those rules sit in the part that binds every application, so steering the
  service's own app from the game is covered too. Besides, an application for the public
  needs a verified registered business; without one it serves five named users. **Not
  allowed and not practical: out of the stages.** A player may run the service's own
  app beside the game; the game's hi-fi is then left off.

## 3. Approaches considered

1. **One hi-fi core with sources behind it; folder and radio decoded by the game and
   played through its mixer; service A as a separate, plain source through its kit.**
   One state (source, track, playing, volume) that every cabin's set shows and steers.
   The game owns the samples of folder and radio, so it can give them the cabin's sound.
   Costs one decoding library and one HTTP client. **Chosen.**
2. **Steer the system's own player** (media keys, "now playing"). No decoding, any
   service works. But there is no cabin sound, nothing to do in the browser, three
   different system interfaces, and for service B it is still a game steering it.
   Dropped.
3. **Leave decoding to the platform** (the system's media frameworks natively, the
   browser's player on the web). No new library, AAC included for free. But three native
   back ends to write and test, against one pure-Rust path. Kept only where there is no
   choice: the browser (section 4).

## 4. The design

**The set.** Every car has a set drawn in its cabin, fitting its period: from a
two-knob medium-wave-style receiver with a pointer dial to a cassette-era unit with
buttons. Sets are our own shapes with blank faces; each one's size and place is taken
from the opening in the fascia by measurement, its basis stated by kind. A set is under
150 triangles (estimate) and drawn only with the cabin.

**Controls are clicked.** In the cockpit camera the pointer (a finger on touch) presses
the set's own parts: on/volume knob (click toggles, wheel or drag turns), tuning knob or
next/previous buttons (next track, next station), a source switch where the set has one.
On radio there are **eight presets**: eight buttons on a set that has room for them, the
tuning knob stepping through the same eight on a set that has not, and all eight as a
row in the drawer. A set with two knobs has two knobs' worth of functions; choosing the folder and editing
the station list is done in the drawer, not on the set. Keys and pad buttons are not
part of the first stages (section 8).

**What the player sees.** No screen on a set that had none: the dial pointer moves with
the track or station, and the title (file name or tags, the station's "now playing"
text) shows as one HUD line for a few seconds after a change. In the drawer, a HI-FI
section: the folder, the station list (add by pasting an address, rename, remove), the
source, and what is playing.

**The sound.** Folder and radio music is heard as in that cabin:
- a speaker model per set: band limits and a small resonance (two filters of the kind
  `audio.rs` already has), mono for the early sets, stereo for the late ones;
- the engine, tyres and ground play over it unchanged; the music's level is the knob's;
- roof open or an outside camera: the music is thinner and lower (heard through the
  opening, not from the seat); the figures are tuned by ear and flagged as such;
- the mute key silences the hi-fi with the rest; a paused game keeps the music playing
  (my call: a pause is when one listens).
**Tunnels.** On radio, the station gives way to static a few metres inside a tunnel
and comes back a few metres before its mouth (the owner's decision, section 9). The
scenes already carry each tunnel as a stretch of its road (the baked structures the
tunnel view draws); the hi-fi asks only how far inside one the car is. The fade is by
that depth, over a few metres from each mouth; the depth at which the station is gone
is an assumed figure, flagged, since real reception depends on wavelength and the
tunnel. The static is synthesised noise from the generators `audio.rs` already has, not
a recording. The stream stays connected underneath, so the programme has moved on when
the car comes out. The folder source is a tape or disc in the set and plays on in a
tunnel.

Service A, when it comes, plays plain with its volume only, with no static: its terms
forbid changing its sound, and the note in the drawer
says why.

**It is view, not simulation.** The hi-fi lives outside `Sim`: nothing of it enters the
physics, the rewind, the self-test's lines or the regression trace. Offscreen runs, the
self-test and tests start with the hi-fi off and never open the music folder or the
network.

**The browser.** The folder: the player picks files or a folder in the page; they are
read in the browser and sent nowhere. Decoding and the cabin filter are the browser's
own audio graph there (no threads in our build). Radio: the browser plays a station only
if the station allows other sites to use its stream, and gives the samples to a filter
only if the station says so; so radio in the browser is plain sound on the stations
that play, and a line "this station does not play in the browser" on the others.
Stations on plain http do not play on the https page at all.

## 5. The architectural changes

**`m7-app`, a new module group `hifi/`** (a line in `docs/architecture.md`'s module
table and its data-flow diagram, in the stage that adds it):

- `hifi/mod.rs`: the plugin and the one state resource (`HiFi`: on, source, volume,
  what is playing, the list position); the actions a set or the drawer sends
  (`Toggle`, `Next`, `Prev`, `Volume`, `Source`). Everything else reads or sends these.
- `hifi/sound.rs`: `HiFiSound`, one more `Decodable` beside the three in `audio.rs`. Its
  decoder pulls samples from a ring buffer, applies the speaker model and the level,
  steered by atomics as `EngineParams` is. A silent ring is silence: a slow disk or a
  stalled stream never blocks the audio thread or a frame.
- `hifi/feed.rs`: the thread that fills the ring from whichever source is on: opens,
  decodes, resamples to the output rate, reports title and end of track over a channel.
- `hifi/folder.rs`: the list of files under the folder (sorted by path, read lazily),
  the default `music/` in the game's home, `--music DIR`.
- `hifi/reception.rs` (stage 4): the car's depth inside a tunnel, read each frame from
  the scene's structures through the road view's own lookup, turned into the mix of
  station and static given to `hifi/sound.rs` as one more atomic. The browser's radio
  (stage 5) gets the same mix where the station lets the page shape its sound, and a
  plain dip in level where it does not.
- `hifi/radio.rs` (stage 4): the eight presets (the shipped defaults in one table, the
  player's changes in `stations.json` in the game's home), the stream connection, the
  in-stream title text.
- `hifi/web.rs` (wasm only, stages 3 and 5): the same state and actions on the browser's
  audio graph, as `stream_web.rs` stands beside `stream.rs`.
- `hifi/kit_a.rs` (stage 7, behind a build feature off by default): the bridge to
  service A's kit. Builds without the key have no trace of it.

**Changes to existing parts:**

- `cars::CarDef` gains `hifi: HiFiSet`: the set's kind, its speaker model, mono or
  stereo. Each car's own file says what it has, with the basis by kind.
- `car_view::Cabin` gains press zones: a list of (part, shape in the car's frame,
  action). `car_view.rs` gets the one new mechanism, a ray from the pointer against the
  zones in the cockpit camera (the notes tool already casts a ray under a pixel). The
  knob and pointer parts move from the hi-fi state as dial needles move from the engine.
- Each cabin file (`cars/*/cabin.rs`, `city_cabin.rs`, `cup_cabin.rs`) adds its set as
  new parts; existing parts are not edited. The city car's accepted cabin changes only
  with the owner's yes on a render.
- `drawer.rs`: the HI-FI section. `hud.rs`: the title line. `touch.rs`: taps on the
  set's zones before the driving controls take the touch. `store`: `hifi.json` (folder,
  volume, last source; never titles or history).
- `audio.rs`: unchanged but for sharing the mute flag.
- `cli.rs`: `--music DIR`, `--hifi off`. `web/index.html`: the file-picking control.
- `m7-physics`, `m7-scene`: no change. `m7-mcp`: no tools (nothing of the player's
  listening is exposed to a tool).

**New dependencies, each with its reason:**

- A pure-Rust decoding library for MP3, FLAC and WAV, enabled through Bevy's own audio
  features so it reaches the mixer the game already uses. Licence MPL-2.0 (file-level
  copyleft: our code stays MIT OR Apache-2.0; its notice goes in the packages' licence
  list). Reason: the build today decodes Ogg Vorbis only. Which Bevy feature names
  switch it on at 0.20 is checked at stage 1.
- A small blocking HTTP client with a Rust TLS stack (MIT OR Apache-2.0), native builds
  only, at stage 4. Reason: nothing in the game speaks HTTP natively today.
- No file-dialog library: the folder is the default `music/` in the game's home, or a
  path pasted in the drawer, or `--music`.

**Budgets.** Decoding one stream is a few per cent of one core on its own thread
(estimate; measured at stage 1 on the low setting). Eight sets add triangles only in the
cockpit camera. 60 frames a second stays the floor: the frame rate with the hi-fi
playing is reported with stage 1.

## 6. Stages

Each merges and could be released alone.

1. **The core, the folder and the first set.** `hifi/` with the folder source on
   macOS, Windows and Linux; the saloon's set on its blank plate, clickable, with the
   cabin sound; the drawer section; docs and pictures. Ogg Vorbis, MP3, FLAC, WAV.
2. **The other seven sets**, one car at a time, each shown to the owner as a render
   before it merges (the city car to its higher bar). A car without its set yet has no
   hi-fi; the drawer says so.
3. **The folder in the browser** (and with it the iPad): picked files, the browser's
   audio graph.
4. **Web radio on the desktop**: the eight presets with the owner's stations as
   defaults, each editable; the title line; static in tunnels. First the eight stations' terms, addresses
   and formats are read and reported; the AAC and playlist-stream questions (section 8)
   are settled with that report, since they decide how many of the eight play.
5. **Web radio in the browser**, reduced as in section 4.
6. **The station directory**, opt-in search that adds to the player's list.
   Optional; needs the owner's word because it contacts a third party.
7. **Streaming service A** on macOS and the browser, plain sound. Only with the
   owner's word: it needs a key from their developer membership, the provider's mark in
   the game, and the open point about engine sound settled first.

Streaming service B has no stage.

## 7. Privacy

- The folder is only read. File names, tags and what was played stay in memory; the
  settings file keeps the folder's path, the volume and the last source. In the browser
  the files never leave the page.
- Radio: the game connects to the station the player chose, which sees the player's
  address as with any radio player. The user agent is the game's name and version,
  nothing about the player or the machine. No directory or other third party is
  contacted unless the player turns the directory on (stage 6), which then also reports
  the stations they start, as its rules ask.
- Service A: sign-in is the provider's own sheet; the game never sees the password and
  asks for playback only, not for the player's library or history.
- The owner's notes (`7m-notes`), the telemetry, the control page and the MCP server
  carry nothing of the hi-fi. No analytics anywhere.

## 8. Left open

- **AAC / M4A files and AAC radio streams.** Technically one more feature of the same
  library; the patent pool's terms for a free decoder were not read. Many stations
  stream AAC only, and several large ones only as segmented playlist streams, which
  need a small reader of their own. Both likely decide how many of the owner's eight
  presets play (an expectation, not checked). The owner's call, at stage 4.
- **Station names in the repository.** The ground rules keep other people's names out
  of the project's text; preset labels are names used to say which station a button
  tunes. The owner chose them; the note records the tension so it is theirs to settle
  (names in the shipped table, or the table kept outside the repository).
- **Service A and the engine over the music**: ask the provider, or read their
  documentation for a statement on games, before stage 7. Also whether the key needs
  the paid membership, and how a key reaches an open-source build (a secret in the
  release job; contributors' builds go without the source).
- **Keys and pad buttons** for the hi-fi: the owner chose clicked controls first.
  Bindings, the help card and the wheel's buttons come when asked for.
- **Ignition.** Whether the set goes silent with the engine key off, as a period set
  on the accessory circuit would not. My pick: it plays whenever it is switched on.
- **More reception.** Tunnels are decided (section 4). Crackle under wires, fading
  behind hills or a weaker signal far from a town would fit the game, and are not
  planned.
- **The exact period and kind of each car's set**: proposed per car at stage 2, with
  sources by kind, the full list by name going to the owner with the work.
- **Playlists, shuffle, cover art, an equaliser**: none planned; the set has the
  controls its period had.

## 9. The owner's decisions (19 December 2026)

- **Order of sources:** the folder, then web radio, then streaming service A; streaming
  service B left out because its terms forbid it.
- **The set:** in the owner's words, "Drawn set in every cabin, with clickable controls
  at first." (Not a drawer panel alone, and not keys first.)
- **The sound:** as in the cabin: a speaker model, the engine over it, thinner with the
  roof open or from outside. Service A plain, as its terms require.
- **The note itself:** approved by the owner on 19 December 2026 as the basis for a plan
  of stage 1. The open points of section 8 stay open.
- **The eight presets:** in the owner's words, "Use [Rai 1, Rai 2, Rai 3, Radio DJ,
  Radio Margherita, Radio Italia, RTL, RDS] for the 8 buttons."
- **Tunnels:** in the owner's words, "The radio should go to static a few meter inside
  tunnels."
- **Platforms:** desktop first (macOS, Windows, Linux); the browser follows in stages
  of its own, with radio reduced there.

Calls made in this note that are the writer's, not the owner's: the saloon's set first
and the others one at a time; presets as plain names and addresses, no logos; no
file-dialog library; the hi-fi
outside `Sim` and off in every test and offscreen run; music plays on in a pause; AAC
left out until decided; the directory opt-in and late; nothing of the hi-fi in the notes,
the telemetry or the MCP server.
