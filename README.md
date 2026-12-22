# Hedaya

Hedaya is a lightweight, offline-first music player for Fedora Linux and the GNOME desktop. It is a native GTK4/libadwaita application with GStreamer playback, a SQLite library, gapless transitions, persistent playlists, and MPRIS integration.

## Features

- Native GNOME interface with adaptive light and dark appearance
- Local library scanning with search and sorting
- Favorites, recently played, and recently added views
- Album, artist, playlist, queue, and folder views
- Global search, context menus, multi-select actions, and drag and drop
- Real GStreamer playback: play, pause, seek, volume, shuffle, and repeat
- Gapless playback using `playbin` `about-to-finish`
- Persistent custom playlists
- Album artwork cached under the user cache directory
- MPRIS 2 controls for GNOME media keys and `playerctl`
- Fedora RPM packaging

Hedaya does not download codecs, stream from the network, or modify music files.

## Requirements

Fedora Workstation with:

- GTK4 and libadwaita
- GStreamer and the usual Fedora plugin sets
- PipeWire, using the existing desktop audio configuration
- SQLite

Development packages are listed in `packaging/fedora-dependencies.txt`.

## Build from source

On Fedora, install the packages listed in `packaging/fedora-dependencies.txt`. The repository vendors its Rust crates, so the build can stay offline.

```bash
cargo build --release --offline
./target/release/hedaya
```

If Cargo writes artifacts outside `./target`, use the path printed by `cargo build`.

Scan a folder without opening the window:

```bash
hedaya --scan ~/Music
```

## Usage

1. Launch Hedaya.
2. Use the folder button to add one or more music folders.
3. Browse Library, Favorites, Recently Played, Recently Added, Albums, Artists, Playlists, Queue, or Folders.
4. Double-click a track to play it. Right-click tracks, albums, artists, and playlists for more actions. Ctrl-click or Shift-click selects multiple tracks.
5. Drop audio files or music folders onto the window to import or scan them. Drag tracks onto a playlist or the queue.
6. Control playback from the bottom bar, keyboard, or MPRIS.

Keyboard shortcuts:

- `Space`: play/pause, unless a text field is focused
- `Left` / `Right`: previous / next, unless a text field is focused
- `Ctrl+F`: focus search
- `Ctrl+N`: create playlist
- `Ctrl+Q`: quit
- `Ctrl+Up` / `Ctrl+Down`: volume
- `Escape`: clear search, leave a detail view, or clear the selection

Removing a track or folder from the library never deletes music files. Removed tracks stay out of later scans until you restore them from Folders.

User data locations:

- Database, library, playlists, favorites, history, queue, and playback state: `~/.local/share/hedaya/hedaya.db`
- Artwork cache: `~/.cache/hedaya/`
- Directory created at startup: `~/.config/hedaya/`

Playback is never started automatically after launch. Hedaya restores the previous queue, playback position, volume, shuffle, repeat, window size, and selected section. The restored position belongs to one track and is kept only while that track is current. Closing the window without playing keeps that saved position. Changing tracks, clearing the queue, or removing the current item drops a pending restore so the next track cannot inherit it. If the restored track disappears while playback is stopped, Hedaya selects the next queue item and stays stopped until Play. Stop cancels a gapless hand-off that has not started yet, so Play resumes the stopped track. The seek slider stays unavailable until playback has an active stream, and it stays unavailable after a playback error. A seek that cannot run leaves the saved position unchanged and does not report a successful seek. Previous uses the restored position: beyond three seconds it restarts the current track, and nearer the start it moves to the previous track.

To back up the library, copy `~/.local/share/hedaya/hedaya.db` while Hedaya is closed.

## Fedora RPM

The source tarball includes vendored crates so the RPM can be built offline.

Build:

```bash
./packaging/build-rpm.sh
```

Install:

```bash
sudo dnf install ./hedaya-*.rpm
```

Launch:

```bash
hedaya
```

Uninstall:

```bash
sudo dnf remove hedaya
```

Uninstalling the package does not delete the music library, playlists, database, cache, or configuration. Copy `~/.local/share/hedaya/hedaya.db` before uninstalling if you want a separate backup.

## Audio formats

Essential formats: MP3, FLAC, WAV, OGG Vorbis.

Also supported when the matching GStreamer plugins are installed: Opus, AAC, M4A, ALAC.

If a decoder is missing, or a file cannot be played, Hedaya reports the error and stays stopped until another track is started. It does not install packages automatically.

On Fedora, MP3 typically comes from `gstreamer1-plugins-good` (`mpg123`) or `gstreamer1-plugin-libav`. AAC/M4A/ALAC usually need `gstreamer1-plugins-bad-free` and/or `gstreamer1-plugin-libav`.

## Gapless playback

Hedaya uses GStreamer's `playbin` `about-to-finish` signal. When the current track is about to end, the next URI is handed to the existing pipeline. The pipeline is not torn down between compatible consecutive tracks.

The about-to-finish callback only reads already-prepared queue state. It does not query SQLite and does not call GTK. Displayed metadata updates when the next stream actually starts.

### Verification methodology

1. Generate two local WAV fixtures of known duration.
2. Play them as a two-track queue through the real playback controller.
3. Require a `GaplessTransition` event from `playbin` `about-to-finish`, not only an end-of-stream restart.
4. Repeat the transition in the running application and watch MPRIS title, status, and position.

Measured result on this Fedora 42 system:

- Automated tests `gapless_transition_between_consecutive_tracks`, `repeat_one_restarts_without_leaving_the_track`, and `queue_change_while_playing_rearms_gapless_next_track` passed.
- A live MPRIS session advanced from `01 Morning` to `02 Evening` while status remained `Playing`, and the reported position reset to `0.0` on the second track.

### Limitations

- Gapless behaviour depends on GStreamer and the formats involved. Large sample-rate or channel-layout changes can still produce a short hardware/driver transition.
- Manual next/previous rebuilds playback immediately and is not gapless.
- Very short files can make `about-to-finish` fire close to the start of the track; metadata is still updated on stream start.
- A restored position is applied only after Play, and only to the track it was saved for.
- MPRIS OpenUri, TrackList, and Playlists are not implemented.
- Idle memory on the measured 1.1 build was slightly above the 100 MB target.

## MPRIS

Bus name: `org.mpris.MediaPlayer2.hedaya`

```bash
playerctl --list-all
playerctl -p hedaya play
playerctl -p hedaya pause
playerctl -p hedaya next
playerctl -p hedaya previous
playerctl -p hedaya metadata
```

If the session bus is unavailable, Hedaya continues without MPRIS. CanSeek is true only while a track is loaded and playback is loading, playing, or paused. While stopped or after an error, MPRIS reports Stopped and CanSeek is false.

## Tests

```bash
cargo test --offline -- --test-threads=1
```

Hardware-independent tests cover the database, migrations, favorites, playback history, search, playlists, queue, folder management, drag-and-drop classification, keyboard shortcut rules, and the library scanner.

Playback and MPRIS tests need a functioning GStreamer stack and, for MPRIS, `dbus-run-session`. MPRIS tests start a private session bus so they cannot attach to an already running Hedaya player. Playback tests use generated fixtures and `fakesink`; they do not touch personal music files.

## Performance notes

Targets:

| Metric | Target |
|---|---|
| Idle memory | Below 100 MB |
| Playback memory | Below 120 MB |
| Cold startup | Below 2 seconds |
| Track transition | Below 500 ms |
| Library size | 20,000+ tracks |
| Idle CPU | Near zero |

Measured from the final extracted Hedaya 1.1.0 RPM on this Fedora 42 workstation, with isolated user directories and `HEDAYA_AUDIO_SINK=fakesink sync=true`:

| Metric | Result |
|---|---|
| First launch to MPRIS on a private session bus | 25,331 ms |
| Later launch to MPRIS on the same private bus | 234 ms |
| Idle RSS, empty library | 106,736 KB (~104 MB) |
| Idle CPU ticks over 5 seconds | 17 |
| Playback RSS | 109,476 KB (~107 MB) |
| Paused RSS after playback | 109,480 KB (~107 MB) |
| Paused CPU ticks over 5 seconds | 16 |

The first private-bus launch waited for desktop-portal and secrets timeouts, so that time is not a normal GNOME startup measurement. A real-session startup measurement was not repeated while another Hedaya instance already owned the desktop session. Idle memory stayed slightly above the 100 MB target. Debug builds use more memory than release builds.

Track search matches a stored Unicode-folded `search_text` column built from title, artist, album, and album artist. Album results match album name or album artist, artist results match the artist name, and playlist results match the playlist name. Global search returns at most 200 tracks and says when more tracks matched than are shown.

## Troubleshooting

- **No sound:** confirm PipeWire is running and that other desktop apps can play audio. Hedaya uses GStreamer's default audio sink and does not reconfigure PipeWire.
- **A format will not play:** install the Fedora GStreamer plugin that provides the missing decoder, then restart Hedaya.
- **Library is empty:** add a folder with the folder button, or run `hedaya --scan /path/to/music`.
- **Hedaya cannot open the library:** the window reports the database error and leaves the existing database file in place. Restore a backup or move the damaged file aside before launching again.
- **MPRIS not listed:** check `echo $DBUS_SESSION_BUS_ADDRESS` and `playerctl --list-all`.
- **GNOME does not show the app:** install the RPM or copy the desktop file and icon into the user or system data directories, then update the desktop database.

## License

GPL-3.0-or-later
