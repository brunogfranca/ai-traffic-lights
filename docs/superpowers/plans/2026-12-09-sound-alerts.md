# Sound alerts: design and plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans (owner chose native execution).

**Goal:** an optional sound when a session starts needing you (red) or finishes (green), with a separate sound, volume and mute for each, set in Settings → Light.

**Approved by the owner on 2026-12-09:**
- Separate sounds and settings for red and green.
- Played by the app with a Rust audio library (`rodio`), not the OS or a page.
- Settings layout B: under each status card's light modes on the Light tab. The light part is unchanged. The Sound menu has **None** first, a ▶ preview button beside it, and a **mute** button beside the volume bar.
- Mockups: https://claude.ai/artifact/Uov2iSLQiPqMA8h1ugqkjz (page "Sound settings", option B, rendered from the real app).

**My calls (the owner can override):**
- Both sounds default to **None**, so nothing changes until someone picks a sound.
- Default volume is 70%.
- No sound for Working.
- No Focus or Do Not Disturb handling and no quiet hours in this version.
- Sounds are five short originals synthesised by `scripts/make-sounds.py` (no licences involved), bundled into the app as WAV.

## Behaviour
- **When:** a sound plays at the moment the core *announces* a status, which is the same moment a blink would start. That's once per session that enters Blocked or Done.
  - It plays even when that state's light mode is Off and with no Luxafor connected.
  - A Herdr resync or snapshot doesn't announce again, and neither does a dismissed session. Those rules already hold for blinks.
- **What plays:** for that status, the chosen sound at the chosen volume, unless it is None, muted or at 0%.
- **Preview:** ▶ plays the chosen sound at the current slider volume, even when muted. The person pressed it, so they mean to hear it.

## Global constraints
- The light settings and their look don't change.
- Sound works without a Luxafor: its controls are never disabled for "no light".
- Audio must never block the engine thread. Playback runs on its own thread, and a missing audio device is logged and ignored.
- Settings stay backward compatible: a file without `sound` loads with the defaults (overlay merge).

## Review focus
- No audio output device (headless, unplugged): the app keeps running and doesn't crash. Test: `player_survives_without_output` (the thread starts and drops requests).
- Many sessions entering Done at once (a Herdr snapshot is not an announce): no burst of sounds. Test in core: `snapshot_does_not_alert`.
- A settings file from v0.3.0 (no `sound`): loads with the defaults. Test: `old_file_gets_sound_defaults`.
- A muted alert with ▶ preview: preview still plays.
- Several sessions finishing in the same instant: one sound per announce is acceptable, but they shouldn't overlap into noise. The player plays one sound at a time and drops sounds requested while one is playing.

## Tasks

### Task 1: core announces alerts
`Effect::Alert(Status)` for Blocked and Done, pushed when a session enters that status.

Tests in `crates/aitl-core/tests/alerts.rs`:
- `entering_blocked_or_done_alerts_once`
- `working_never_alerts`
- `second_session_alerts_again`
- `same_status_again_does_not_alert`
- `alerts_even_when_light_mode_is_off`
- `snapshot_does_not_alert` (a Herdr snapshot with a Done pane that was already known)

### Task 2: sound settings and the decision
- `settings.rs`: `SoundSettings { blocked: Cue, done: Cue }`, with `Cue { sound: SoundName, volume: u8, muted: bool }`, defaults None/70/false, under `#[serde(default)]`.
- `sound.rs`: `fn to_play(s: &SoundSettings, st: Status) -> Option<(SoundName, f32)>`.
- `Targets::sound(SoundSettings)`, so the controller keeps the shared copy current.

Tests:
- `none_muted_or_zero_plays_nothing`
- `volume_maps_to_gain`
- `old_file_gets_sound_defaults`
- `sound_change_reaches_target`

### Task 3: sounds and the player
- `scripts/make-sounds.py` writes `app/src-tauri/sounds/{pulse,knock,bell,chime,ping}.wav` (mono, 44.1 kHz, 16-bit, under 1 s, short fade in and out).
- `sound.rs` player: a dedicated thread owns the `rodio` output, and requests arrive as `(SoundName, gain)` over a channel.
- The engine sink `alert(status)` looks up `to_play` and sends to the player.
- Tauri command `preview_sound(sound, volume)`.

Tests:
- `every_sound_name_has_audio` (each WAV decodes and is under 1 s)
- `player_survives_without_output`

### Task 4: Settings UI
`settings-view.js` sound rows under Needs you and Done (layout B), with the glue in `settings.js`: select → `sound.<key>.sound`, mute button → `sound.<key>.muted`, range → `sound.<key>.volume`, ▶ → `preview_sound`.

Tests:
- `sound_rows_only_for_needs_you_and_done`
- `none_is_first_and_disables_the_row`
- `mute_reflects_and_dims`
- `sound_controls_work_without_a_light`

Also: `scripts/shoot-ui.py` sample data includes `sound`, and it pauses between retries. Screenshots checked.

### Task 5: docs and owner check
- Update `docs/ARCHITECTURE.md` (alerts in the flow and the rules table).
- Owner listens to the five sounds before release, then checks Windows and Mac after release.
