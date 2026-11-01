"""Read a Studio One .song (a zip of XML files) into plain Python data.

Learned from Traven's real songs (Studio One 5.5.2, Document:FormatVersion 6):
  Song/song.xml         tracks (MediaTrack mediaType=Audio|Music, FolderTrack), events, tempo/meter maps
  Song/mediapool.xml    AudioClip mediaID -> file URL, frameCount/sampleRate/channels, clip tempo map
  Devices/audiomixer.xml  channels (track/bus/FX/output): gain (linear), pan (0..1, 0.5 = centre), mute,
                        destination bus, Inserts (plugin class + preset file), Sends
  Presets/Channels/<channel>/<n> - <plugin>.fxb|.vstpreset|...   each insert's saved state
  Envelopes/<track>/Volume.envelopex ...  automation (empty 12/23-byte files in every song seen so far)

Event times use timeFormat="2" = quarter-note beats (checked: 207.0625 beats at 129 BPM = 96.308 s = the
file's frameCount/sampleRate). Every value that depends on the Studio One version goes through
`format_profile()` so a new version only needs one change (LESSONS-LEARNED 2: one helper for version values).
"""
from __future__ import annotations

import re
import struct
import urllib.parse
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path, PurePosixPath, PureWindowsPath

BEATS = "2"    # timeFormat value meaning quarter-note beats (verified: lengths match file durations at song tempo)
SECONDS = "0"  # timeFormat value meaning seconds (inferred from Dxno Future: 121.7647 s = exactly 276 beats at its 136 BPM;
               # its clips have no tempo map, i.e. time-locked audio). Needs one capture to confirm.
TIME_FORMATS = {BEATS: "beats", SECONDS: "seconds"}


class SongFormatError(ValueError):
    def __init__(self, code: str, message: str, details=None):
        super().__init__(message)
        self.code, self.details = code, details or {}


def format_profile(generator: str, format_version: str) -> dict:
    """Version-specific facts in one place. Only Studio One 5.5.2 / format 6 has been seen on real files."""
    m = re.search(r"Studio One/(\d+)\.(\d+)", generator or "")
    major_minor = (int(m.group(1)), int(m.group(2))) if m else (0, 0)
    return {
        "studio_one_version": major_minor,
        "verified_on_real_files": generator.startswith("Studio One/5.5.") and format_version == "6",
        "event_time_formats": dict(TIME_FORMATS),
        # TempoMapSegment@tempo and AudioTempoMapSegment@tempo are seconds per quarter note
        "tempo_is_seconds_per_beat": True,
        # AudioTrackChannel@gain: linear amplitude (0.107 = -19.4 dB); @pan 0..1 with 0.5 centre
        "gain_linear": True,
        # Studio One 6.5 Professional and later can also open/save DAWproject natively
        "native_dawproject": major_minor >= (6, 5),
    }


def _xml(data: bytes) -> ET.Element:
    text = data.decode("utf-8-sig")
    # Studio One uses an undeclared "x:" prefix (x:id="..."); make it a plain attribute.
    text = re.sub(r"\bx:id=", "xid=", text)
    return ET.fromstring(text)


def _f(el: ET.Element, key: str, default: float = 0.0) -> float:
    v = el.get(key)
    return float(v) if v not in (None, "") else default


def url_to_parts(url: str) -> tuple[str, ...]:
    """file:///F:/Some/Dir/file.wav -> ('F:', 'Some', 'Dir', 'file.wav') (Windows or Mac paths)."""
    path = urllib.parse.unquote(url.split("://", 1)[-1]).lstrip("/")
    if re.match(r"^[A-Za-z]:", path):
        return PureWindowsPath(path).parts
    return PurePosixPath("/" + path).parts


def read_song(song_path: Path) -> dict:
    with zipfile.ZipFile(song_path) as z:
        names = set(z.namelist())
        need = {"Song/song.xml", "Song/mediapool.xml", "Devices/audiomixer.xml", "metainfo.xml"}
        if not need <= names:
            raise SongFormatError("S1_SONG_INCOMPLETE", "This .song is missing core files.",
                                  {"missing": sorted(need - names)})
        song = _xml(z.read("Song/song.xml"))
        pool = _xml(z.read("Song/mediapool.xml"))
        mixer = _xml(z.read("Devices/audiomixer.xml"))
        meta = {a.get("id"): a.get("value") for a in _xml(z.read("metainfo.xml")).iter("Attribute")}
        presets = {n: z.read(n) for n in names if n.startswith("Presets/")}
        envelopes = {n: z.getinfo(n).file_size for n in names if n.startswith("Envelopes/")}

    profile = format_profile(meta.get("Document:Generator", ""), meta.get("Document:FormatVersion", ""))
    ctx = song.find(".//Attributes[@xid='timeContext']")
    sample_rate = int(float(ctx.get("sampleRate"))) if ctx is not None else int(meta.get("Media:SampleRate", 0))
    tempos = [(_f(s, "start"), 60.0 / _f(s, "tempo")) for s in song.iter("TempoMapSegment")]
    meters = [(_f(s, "start"), int(s.get("numerator", 4)), int(s.get("denominator", 4)))
              for s in song.iter("TimeSignatureMapSegment")]
    if not tempos:
        raise SongFormatError("S1_NO_TEMPO", "No tempo map found in Song/song.xml.")

    # ---- media pool
    clips = {}
    for c in pool.iter():
        if not c.get("mediaID"):
            continue
        url = c.find("Url[@xid='path']")
        fmt = c.find("Attributes[@xid='format']")
        seg = c.find("AudioTempoMap[@xid='tempoMap']/AudioTempoMapSegment")
        clips[c.get("mediaID")] = {
            "kind": c.tag, "url": url.get("url") if url is not None else None,
            "frames": int(fmt.get("frameCount")) if fmt is not None and fmt.get("frameCount") else None,
            "sample_rate": int(fmt.get("sampleRate")) if fmt is not None and fmt.get("sampleRate") else None,
            "channels": int(fmt.get("numChannels")) if fmt is not None and fmt.get("numChannels") else None,
            "clip_bpm": 60.0 / _f(seg, "tempo") if seg is not None and _f(seg, "tempo") > 0 else None,
            "clip_tempo_segments": len(c.findall("AudioTempoMap[@xid='tempoMap']/AudioTempoMapSegment")),
        }

    # ---- mixer channels (by uniqueID == track channelID)
    channels = {}
    for ch in mixer.iter():
        if not ch.tag.startswith("Audio") or not ch.tag.endswith("Channel"):
            continue
        uid = ch.find("UID[@xid='uniqueID']")
        dest = ch.find("Connection[@xid='destination']")
        inserts = []
        ins = ch.find("Attributes[@xid='Inserts']")
        for pos, slot in enumerate([s for s in (ins if ins is not None else []) if s.get("name", "").startswith("FX")]):
            ci = slot.find(".//Attributes[@xid='classInfo']")
            preset = slot.find("String[@xid='presetPath']")
            dd = slot.find("Attributes[@xid='deviceData']")
            ppath = preset.get("text") if preset is not None else None
            inserts.append({
                "position": pos, "name": ci.get("name") if ci is not None else (dd.get("name") if dd is not None else "?"),
                "class_id": ci.get("classID") if ci is not None else None,
                "sub_category": ci.get("subCategory") if ci is not None else "",
                "category": ci.get("category") if ci is not None else "",
                "bypass_attr": slot.get("bypass"),  # meaning not yet confirmed by a capture (see plan)
                "preset_path": ppath, "preset_bytes": presets.get(ppath) if ppath else None,
            })
        sends = []
        sn = ch.find("Attributes[@xid='Sends']")
        for s in (sn if sn is not None else []):
            d = s.find("Connection[@xid='destination']")
            if d is not None:
                sends.append({"to": d.get("friendlyName"), "level": _f(s, "level"), "prefader": s.get("prefader"),
                              "bypass_attr": s.get("bypass")})
        channels[uid.get("uid") if uid is not None else ch.get("name")] = {
            "kind": ch.tag, "label": ch.get("label") or ch.get("name"), "gain": _f(ch, "gain", 1.0),
            "pan": _f(ch, "pan", 0.5), "mute": ch.get("mute") == "1", "solo": ch.get("solo") == "1",
            "destination": dest.get("friendlyName") if dest is not None else None,
            "inserts": inserts, "sends": sends,
        }

    # ---- tracks and events
    tracks, folders = [], {}
    tlist = next((l for l in song.iter("List") if l.get("xid") == "Tracks"), None)
    for tr in (tlist if tlist is not None else []):
        if tr.tag == "FolderTrack":
            folders[tr.get("trackID")] = tr.get("name")
            tracks.append({"kind": "folder", "name": tr.get("name"), "track_id": tr.get("trackID")})
            continue
        if tr.tag != "MediaTrack":
            continue  # MarkerTrack / ArrangerTrack carry no audio
        cid = tr.find("UID[@xid='channelID']")
        events = []
        ev_list = tr.find("List[@xid='Events']")
        for ev in (ev_list if ev_list is not None else []):
            tf = ev.get("timeFormat")
            if tf not in TIME_FORMATS:
                raise SongFormatError("S1_TIME_FORMAT_UNKNOWN",
                                      f"Event on '{tr.get('name')}' uses timeFormat={tf}; only beats (2) and seconds (0) are understood.")
            vc = ev.find("Attributes[@xid='volumeCurve']")
            item = {"tag": ev.tag, "name": ev.get("name"), "time_unit": TIME_FORMATS[tf], "start": _f(ev, "start"), "length": _f(ev, "length"),
                    "offset": _f(ev, "offset"), "clip_id": ev.get("clipID"),
                    "speed": _f(ev, "speed", 1.0), "transpose": _f(ev, "transpose"), "tune": _f(ev, "tune"),
                    "normalize": ev.get("normalize") == "1", "mute": ev.get("mute") == "1",
                    "gain": _f(vc, "level", 1.0) if vc is not None else 1.0,
                    "fade_in": _f(vc, "fadeIn.length") if vc is not None else 0.0,
                    "fade_out": _f(vc, "fadeOut.length") if vc is not None else 0.0}
            events.append(item)
        tracks.append({
            "kind": (tr.get("mediaType") or "").lower() or "unknown", "name": tr.get("name") or "",
            "track_id": tr.get("trackID"), "channel_id": cid.get("uid") if cid is not None else None,
            "mute": tr.get("mute") == "1", "tempo_follow": tr.get("tempoFollow"),
            "parent_folder": tr.get("parentFolder"), "events": events,
        })
    for t in tracks:
        if t.get("parent_folder"):
            t["folder_name"] = folders.get(t["parent_folder"])
    return {
        "path": str(song_path), "meta": meta, "profile": profile, "sample_rate": sample_rate,
        "tempos": tempos, "meters": meters, "clips": clips, "channels": channels, "tracks": tracks,
        "envelopes": envelopes,
    }


def vst2_id_from_class(class_id: str | None) -> str | None:
    """Studio One VST2 class IDs are 'VST' + the plugin's 4-char ID + name bytes: {56535446-5133-...} -> 'FQ3p'."""
    if not class_id:
        return None
    raw = bytes.fromhex(class_id.strip("{}").replace("-", ""))
    return raw[3:7].decode("latin1") if raw[:3] == b"VST" else None


def juce_state(preset: bytes | None) -> bytes | None:
    """JUCE plugins (Valhalla, soothe2, KNOCK, Auto-Tune ...) keep a 'VC2!' block in both .fxb and .vstpreset;
    the AU version reads the same bytes as 'jucePluginState' (same rule as FL2Logic, KNOWN-BUGS 13)."""
    if not preset:
        return None
    i = preset.find(b"VC2!")
    if i < 0 or i + 8 > len(preset):
        return None
    size = struct.unpack_from("<I", preset, i + 4)[0]
    return preset[i:i + 8 + size] if 0 < size and i + 8 + size <= len(preset) else None
