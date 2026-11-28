#!/usr/bin/env python3
"""Guarded experimental FL -> Logic runner. Strict by default; no false success.

Partial tests require --allow-partial; approximate audio transformations also
require --allow-audio-approximation. Originals and every supplied folder survive.
"""
from __future__ import annotations
import argparse
import os
import re
from datetime import datetime, timezone
import json
import math
from pathlib import Path
import shutil
import subprocess
import sys
import uuid
import zipfile

from migration_guardrails import (CheckReport, GuardrailError, safe_stage as stage,
    sha256, file_inventory, inspect_source, validate_intermediate,
    validate_and_patch_native, verify_preserved_tree)

ROOT = Path(__file__).resolve().parent
PYTHON = Path(sys.executable) if getattr(sys, 'frozen', False) else ROOT / '.venv/bin/python'


def name_audio_tracks_from_clips(dawproject: Path) -> None:
    """FL playlist tracks are often unnamed; give each unnamed audio track its main clip name
    ("Chords", "Verses", "Hooks") so Logic doesn't show track__N_audio_0 / Audio_0."""
    import zipfile, xml.etree.ElementTree as ET
    from collections import Counter
    with zipfile.ZipFile(dawproject) as z:
        items = {n: z.read(n) for n in z.namelist()}
    root = ET.fromstring(items['project.xml'])
    tracks = {t.get('id'): t for t in root.iter('Track')}
    for lanes in root.iter('Lanes'):
        t = tracks.get(lanes.get('track'))
        if t is None or (t.get('name') or '').strip():
            continue
        names = Counter(c.get('name') for c in lanes.iter('Clip') if c.get('name') and c.find('.//Audio') is not None)
        if names:
            t.set('name', names.most_common(1)[0][0][:60])
    items['project.xml'] = ET.tostring(root, encoding='utf-8', xml_declaration=True)
    with zipfile.ZipFile(dawproject, 'w', zipfile.ZIP_STORED) as z:  # audio inside: compression only costs time
        for n, b in items.items():
            z.writestr(n, b)


def progress_mark(percent: int, label: str) -> None:
    """Progress marker read by the FL2Logic app (one line on stdout)."""
    print(f"@@STAGE {percent} {label}", flush=True)


def run_logged(command, cwd, logfile):
    with logfile.open('w') as log:
        result = subprocess.run(command, cwd=cwd, stdout=log, stderr=subprocess.STDOUT, timeout=600)
    if result.returncode:
        raise GuardrailError('STAGE_EXECUTION_FAILED', f'Conversion stage failed; inspect {logfile.name}', {'returncode': result.returncode})


def select_project(staged: Path, choice: str | None, report: CheckReport) -> Path:
    candidates = sorted(p for p in staged.rglob('*') if p.is_file() and p.suffix.casefold() == '.flp')
    if choice:
        selected = (staged / choice).resolve()
        if not selected.is_relative_to(staged.resolve()) or selected not in candidates:
            raise GuardrailError('INVALID_PROJECT_SELECTION', '--project must name an FLP inside the staged upload.')
        return selected
    if len(candidates) == 1:
        return candidates[0]
    backups = {'backup', 'backups', 'autosave', 'autosaves', 'autobackup', 'autobackups'}
    main = [p for p in candidates if not any(part.casefold() in backups for part in p.relative_to(staged).parts[:-1])]
    if len(main) == 1:
        report.record('MAIN_PROJECT_SELECTION', 'repaired', 'Selected the unique non-backup FLP; all backup files are still preserved.',
                      details={'selected': str(main[0].relative_to(staged)), 'all_flps': len(candidates)})
        return main[0]
    raise GuardrailError('PROJECT_SELECTION_REQUIRED', 'Multiple possible source FLPs remain; select one explicitly.',
                         {'candidates': [str(p.relative_to(staged)) for p in candidates]})


def convert_project(source: Path, *, project_choice=None, allow_partial=False,
                    allow_audio_approximation=False, check_only=False) -> dict:
    if allow_audio_approximation and not allow_partial:
        raise GuardrailError('INVALID_OPTIONS', 'Audio approximations require an explicitly labeled partial test.')
    source = source.expanduser().absolute()
    if not source.exists():
        raise GuardrailError('SOURCE_NOT_FOUND', 'Source input does not exist.')
    run_id = datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%SZ') + '-guarded-' + uuid.uuid4().hex[:8]
    work = Path(os.environ.get('FL2LOGIC_WORK', ROOT / 'runs')) / run_id
    work.mkdir(parents=True)
    report = CheckReport(work / 'conversion-checks.json')
    report.data['options'] = {'allow_partial': allow_partial, 'allow_audio_approximation': allow_audio_approximation, 'check_only': check_only}
    staged = work / 'source-copy'
    source_digest = sha256(source) if source.is_file() else None
    try:
        print(f'Guarded run: {work}', flush=True)
        stage(source, staged)
        inventory = file_inventory(staged)
        (work / 'source-inventory.json').write_text(json.dumps(inventory, indent=2) + '\n')
        report.record('SAFE_INTAKE', 'pass', 'Source staged with path/collision/resource checks and streaming content hashes.', details={'files': len(inventory)})
        flp = select_project(staged, project_choice, report)
        progress_mark(30, 'Checking the FL project')
        parsed, profile = inspect_source(flp, staged, report, allow_partial=allow_partial)
        from sampler_plan import build_sampler_plan
        sampler_plan = build_sampler_plan(flp, staged, import_mode='optimized')
        (work / 'sampler-plan.json').write_text(json.dumps(sampler_plan, indent=2, allow_nan=False) + '\n')
        report.record('SAMPLER_ASSIGNMENT_PLAN', 'pass',
                      'Source sample/tuning/playback requests recorded; this is not native instrument loading.',
                      phase='sampler_planning', details={
                          'active_channels': [s['channel_id'] for s in sampler_plan['samplers'] if s['active']],
                          'native_instrument_instantiated': False,
                          'optimization_executed': False})
        if check_only:
            report.finish('preflight_checked_only')
            return {'status': report.data['status'], 'report': str(report.path), 'run': str(work)}
        imported = work / 'imported.dawproject'
        progress_mark(38, 'Reading patterns, notes and clips')
        run_logged([str(PYTHON), str(ROOT / 'import_fl_for_test.py'), str(flp), str(imported)], ROOT, work / 'fl-import.log')
        validate_intermediate(imported)
        report.record('PLUGIN_SUBSTITUTION_DISABLED', 'pass', 'Importer did not replace source plugins with different products.', phase='import')
        from guarded_source_adapter import repair_intermediate
        repaired = work / 'source-repaired.dawproject'
        progress_mark(48, 'Preparing audio (trims, stretches, gain)')
        proof = repair_intermediate(flp, imported, repaired, work / 'working-media',
                                   allow_audio_approximation=allow_audio_approximation, source_root=staged)
        name_audio_tracks_from_clips(repaired)
        for event in proof.get('events', []):
            severity = event.get('severity', 'info')
            partial_event = severity == 'warning'
            report.record(event['code'], 'warn' if partial_event else 'repaired', event['message'],
                          phase='source_repair', details=event.get('details'), partial=partial_event)
        if proof['normal_midi_triggers'] != profile['normal_midi_triggers'] or len(proof['audio_placements']) != profile['source_audio_placements']:
            raise GuardrailError('SOURCE_REPAIR_COVERAGE', 'Source repair did not cover all normal MIDI triggers/audio placements.')
        (work / 'source-geometry-proof.json').write_text(json.dumps(proof, indent=2) + '\n')
        validate_intermediate(repaired)
        bundle = work / (flp.stem + '.logicx')
        progress_mark(68, 'Writing the Logic project')
        run_logged([str(PYTHON), '-m', 'daw2logic.cli', str(repaired), '-o', str(bundle), '--report', str(work / 'logic-report.json')], ROOT / 'daw2logic', work / 'logic-export.log')
        progress_mark(80, 'Verifying timing and placement')
        validate_and_patch_native(bundle, repaired, proof, report)
        # --- Native instrument loading (Logic 11.0.1 donor-based; verified in Logic on Bigglockz 2026-10-31) ---
        from graft_quick_sampler import graft as graft_quick_sampler
        qs_map, qs_roots, qs_modes = {}, {}, {}
        for s in sampler_plan['samplers']:
            rel = (s.get('sample') or {}).get('source_relative_path')
            if s.get('active') and s.get('name') and not rel:
                qs_map[s['name']] = None  # sample missing -> empty Quick Sampler
                continue
            if s.get('active') and rel and s.get('name'):
                qs_map[s['name']] = staged / rel
                qs_roots[s['name']] = int(s['target'].get('root_midi_note') or 60)
                qs_modes[s['name']] = s['target'].get('playback_mode') or 'classic'
        # Quick Sampler reads plain PCM / float WAV only. Old kits often use compressed WAV (ADPCM, tag 2) or
        # other formats: convert the run's own staged copy (never the user's file) to 24-bit PCM first.
        for qn, qpath in list(qs_map.items()):
            if qpath is None:
                continue
            try:
                from quick_sampler_native import probe_wav as _probe
                _probe(qpath)
            except Exception:
                tmp = qpath.with_name(qpath.stem + '.pcm-tmp.wav')
                r = subprocess.run(['ffmpeg', '-nostdin', '-hide_banner', '-loglevel', 'error', '-y', '-i', str(qpath),
                                    '-c:a', 'pcm_s24le', '-map_metadata', '-1', str(tmp)], capture_output=True, text=True)
                if r.returncode == 0 and tmp.exists():
                    os.replace(tmp, qpath)
                    report.record('SAMPLE_CONVERTED_TO_PCM', 'repaired',
                                  f'{qpath.name} was a compressed/unsupported WAV; converted to 24-bit PCM for Quick Sampler.',
                                  phase='native_instruments', partial=True)
                else:
                    tmp.unlink(missing_ok=True)
                    qs_map[qn] = None  # unreadable: empty Quick Sampler + report instead of failing the song
        qs_lines = []
        # Always run: besides loading samplers, this gives every instrument AND audio track its own
        # channel strip (the daw2logic writer leaves them sharing one, which links faders and makes
        # audio tracks cut each other off). See docs/KNOWN-BUGS.md "shared channel strip".
        grafted = work / (bundle.name + '.qs-tmp')
        progress_mark(86, 'Loading samplers and giving each track its own channel')
        qs_lines = graft_quick_sampler(bundle, grafted, qs_map, qs_roots, qs_modes)
        shutil.rmtree(bundle)
        grafted.rename(bundle)
        from graft_quick_sampler import shared_channel_strips
        shared = shared_channel_strips(bundle)
        if shared:
            raise GuardrailError('SHARED_CHANNEL_STRIP', 'Two or more tracks still share one Logic channel strip.',
                                 {'shared': shared})
        report.record('CHANNEL_STRIPS_UNIQUE', 'pass', 'Every instrument and audio track has its own channel strip.',
                      phase='native_instruments')
        if qs_map:
            report.record('QUICK_SAMPLER_LOADED', 'repaired',
                          'FL sampler channels loaded into Quick Sampler with their own samples, FL root notes and '
                          'FL One Shot/Classic mode.',
                          phase='native_instruments', details={'lines': qs_lines}, partial=True)
        progress_mark(92, 'Writing the Conversion Report')
        not_loaded = []
        plugin_rows = []
        try:
            from plugin_matcher import load_inventory, match as match_au
            au_inventory = load_inventory()
        except Exception as exc:  # matching is advisory; never block a conversion on it
            au_inventory = []
            report.record('AU_INVENTORY_UNAVAILABLE', 'warn', f'Could not read installed Audio Units: {exc}', phase='plugins')
        # --- Real Logic buses (KNOWN-BUGS 18): FL inserts fed by several channels or by other inserts (group buses,
        # returns, master-type buses) become Logic Aux channels fed by their own Bus N; tracks/auxes output to them.
        bus_plan = bus_info = None
        bus_lines, bus_manual = [], []
        bus_fail = None
        if os.environ.get('FL2LOGIC_NO_BUSES') != '1':
            from bus_writer import plan_buses, write_buses, BusGuardError
            try:
                import re as _re, zipfile as _zip, xml.etree.ElementTree as _ET
                track_inserts = {}
                def _walk(e, ins):
                    for t in e.findall('Track'):
                        g = _re.match(r'group__fxrack_(\d+)$', t.get('id') or '')
                        if g:
                            _walk(t, int(g.group(1)))
                            continue
                        if ins is not None and (t.get('name') or '').strip():
                            track_inserts.setdefault(t.get('name').strip(), set()).add(ins)
                        _walk(t, ins)
                try:
                    _walk(_ET.fromstring(_zip.ZipFile(repaired).read('project.xml')).find('Structure'), None)
                except Exception:
                    track_inserts = {}
                bus_plan = plan_buses(dict(profile, logic_track_inserts={k: sorted(v) for k, v in track_inserts.items()}))
                if bus_plan['auxes']:
                    bus_tmp = work / (bundle.name + '.bus-tmp')
                    bus_info = write_buses(bundle, bus_tmp, bus_plan)
                    shutil.rmtree(bundle); bus_tmp.rename(bundle)
                else:
                    bus_plan = None
            except BusGuardError as exc:
                if exc.code == 'ROUTING_LOOP':
                    raise GuardrailError(exc.code, str(exc), exc.details)
                bus_plan = bus_info = None
                bus_fail = str(exc)
                report.record('BUS_WRITER_FAILED', 'warn', f'Real Logic buses could not be written ({exc}); '
                              'falling back to copying bus plugin chains onto each track.', phase='plugins', partial=True)
            except Exception as exc:
                bus_plan = bus_info = None
                bus_fail = f'{type(exc).__name__}: {exc}'
                report.record('BUS_WRITER_FAILED', 'warn', f'Real Logic buses could not be written ({type(exc).__name__}: '
                              f'{exc}); falling back to copying bus plugin chains onto each track.', phase='plugins', partial=True)
        # --- Automatic AU loading (default settings). Instruments go on their FL channel's track; a mixer
        # insert's effects go on its Logic aux (real bus) or on the track of the single FL channel routed to it.
        routing = {int(k): v for k, v in (profile.get('channel_routing') or {}).items()}
        plan, loaded_keys = {}, set()
        # FL automation clips straight from the FLP (KNOWN-BUGS 39): a slot whose mix knob is automated up from 0 %
        # must be loaded (Sad Boi: Halftime, kHs Pitch Shifter, Doubler come in through automation)
        fl_clips, wet_automated = [], set()
        if os.environ.get('FL2LOGIC_NO_AUTOMATION') != '1':
            try:
                from fl_automation import load as _fl_auto_load, slot_key as _slot_key
                fl_clips = _fl_auto_load(flp)
                wet_automated = {_slot_key(c['loc']) for c in fl_clips if len(c['loc']) >= 5 and c['loc'][2] == 'slot'
                                 and c['loc'][4] == 'wet' and max((v for _, v in c['points']), default=0) > 0}
            except Exception as exc:
                report.record('FL_AUTOMATION_UNREADABLE', 'warn', f'FL automation clips could not be read ({type(exc).__name__}: {exc})',
                              phase='plugins', partial=True)
        placements = {}
        def _can_follow_mix(au):
            from au_params import params_for, find_mix
            ps, _why = params_for(au)
            return bool(ps) and find_mix(ps) is not None
        # Plugins that complain when created without saved settings (Logic: "reported a problem ... unstable").
        # Never auto-loaded; users can add names (one per line) to ~/Library/Application Support/FL2Logic/skip-plugins.txt
        skip_names = ['ada flanger', 'purity', 'plugin alliance']  # complain when created from an EMPTY preset; still loaded when FL settings are copied (KNOWN-BUGS 8, 14)
        skip_file = Path.home() / 'Library' / 'Application Support' / 'FL2Logic' / 'skip-plugins.txt'
        try:
            skip_names += [l.strip().casefold() for l in skip_file.read_text().splitlines() if l.strip() and not l.startswith('#')]
        except OSError:
            pass
        def _with_state(plug, au):
            # copy the FL settings into the AU when the format is known to match (settings_rules.py, KNOWN-BUGS 13-22)
            if os.environ.get('FL2LOGIC_NO_SETTINGS') == '1':
                return au
            from settings_rules import state_for
            key = (('i', plug.get('source_channel')) if plug.get('location') == 'instrument'
                   else ('e', plug.get('source_mixer'), plug.get('source_slot')))
            got = state_for(plug, au)
            if got is None:
                return au
            settings_keys.add(key)
            settings_rules_used[key] = got[1]
            return dict(au, _state=got[0])
        settings_keys = set()
        settings_rules_used = {}
        never_names = ['acustica:']  # Acustica (Acqua) AUs crash Logic's plug-in host on load (KNOWN-BUGS 29)
        def _skipped(m, plug=None):
            if any(k in ((m.get('au') or {}).get('name') or '').casefold() for k in never_names):
                return True
            # plugins on the skip list complain when created from an EMPTY preset; with real FL settings they load
            if plug is not None and m.get('au') and os.environ.get('FL2LOGIC_NO_SETTINGS') != '1':
                from settings_rules import state_for
                if state_for(plug, m['au']) is not None:
                    return False
            n = ((m.get('au') or {}).get('name') or '').casefold()
            return any(k in n for k in skip_names)
        if au_inventory:
            def _ok(m, plug=None):
                if plug is not None and (plug.get('slot_on') is False or plug.get('slot_wet') == 0):
                    if not (plug.get('slot_on') is not False and plug.get('location') == 'effect'
                            and ('e', plug.get('source_mixer'), plug.get('source_slot')) in wet_automated
                            and m.get('au') and _can_follow_mix(m['au'])):
                        return False  # switched off / mix at 0 % in FL (KNOWN-BUGS 31) - unless automation brings it in
                                      # AND the plug-in has its own Mix control to follow FL's knob (39); else it would play 100 %
                return m['status'] in ('exact', 'edition', 'version') and m.get('au') and not _skipped(m, plug)
            for plug in profile.get('plugins', []):
                if plug.get('location') != 'instrument':
                    continue
                m = match_au(plug.get('product') or '', plug.get('vendor'), au_inventory, instrument=True)
                name = (plug.get('channel_name') or '').strip()
                if _ok(m, plug) and name:
                    plan.setdefault(name, {'instrument': None, 'effects': [], 'keys': []})['instrument'] = _with_state(plug, m['au'])
                    plan[name]['keys'].append(('i', plug.get('source_channel')))
            # Effects. Fallback stand-in when real buses could not be written (KNOWN-BUGS 17): every track gets the chain of its FL insert,
            # then of the bus that insert feeds (following single paths; never into reverb/delay/FX returns,
            # never the master). Shared inserts (FL: several channels -> one insert, e.g. Sad Boi's lead vocal
            # on Insert 49) are therefore copied onto each feeding track - a stand-in, clearly reported.
            mroutes = {int(k): [int(d) for d in v] for k, v in (profile.get('mixer_routes') or {}).items()}
            mnames = {int(k): v for k, v in (profile.get('mixer_names') or {}).items()}
            RETURN_WORDS = ('verb', 'delay', 'echo', 'efx', 'fx', 'return', 'send', 'parallel', 'para ', 'space', 'room', 'hall', 'plate',
                            # master-type buses: their limiters/clippers must never sit on every single track
                            'master', 'print', 'mix bus', 'mixbus', '2 bus', '2bus', 'stereo out', 'final', 'mastering')
            eff_by_mixer = {}
            for plug in profile.get('plugins', []):
                if plug.get('location') == 'effect' and plug.get('source_mixer') is not None:
                    eff_by_mixer.setdefault(int(plug['source_mixer']), []).append(plug)
            if bus_plan:
                aux_of = {a['insert']: a for a in bus_plan['auxes']}
                for cid, r in sorted(routing.items()):  # single-channel inserts: plugins stay on the track
                    name = (r.get('name') or '').strip()
                    mx = int(r.get('mixer') or 0)
                    if not name or not mx or mx in aux_of or int(r.get('type', 0)) == 5:
                        continue
                    added = set(plan.get(name, {}).get('keys', []))
                    for plug in sorted(eff_by_mixer.get(mx, []), key=lambda p: p.get('source_slot') or 0):
                        key = ('e', mx, plug.get('source_slot'))
                        if key in added:
                            continue
                        m = match_au(plug.get('product') or '', plug.get('vendor'), au_inventory, instrument=False)
                        if _ok(m, plug):
                            plan.setdefault(name, {'instrument': None, 'effects': [], 'keys': []})['effects'].append(_with_state(plug, m['au']))
                            plan[name]['keys'].append(key); added.add(key)
                for mx, aux in aux_of.items():  # buses: plugins on the Logic aux
                    entry = {'instrument': None, 'effects': [], 'keys': [], 'strip_uuid': bus_info['aux_uuid'][aux['bus']]}
                    for plug in sorted(eff_by_mixer.get(mx, []), key=lambda p: p.get('source_slot') or 0):
                        m = match_au(plug.get('product') or '', plug.get('vendor'), au_inventory, instrument=False)
                        if _ok(m, plug):
                            entry['effects'].append(_with_state(plug, m['au']))
                            entry['keys'].append(('e', mx, plug.get('source_slot')))
                    if entry['effects']:
                        plan[f"Aux {aux['bus']} {aux['name']}"] = entry
                # FL Master insert chain -> Logic Stereo Out ("Output 1-2" strip, cfg 49 f7 / type 0x4c; KNOWN-BUGS 27)
                if eff_by_mixer.get(0):
                    from au_loader import stereo_out_uuid
                    so = stereo_out_uuid(bundle)
                    if so:
                        entry = {'instrument': None, 'effects': [], 'keys': [], 'strip_uuid': so}
                        for plug in sorted(eff_by_mixer[0], key=lambda p: p.get('source_slot') or 0):
                            # room-correction / streaming / meter plugins on FL's master are for listening, not the mix
                            if re.search(r'soundid|sonarworks|listento|audiomovers|meter|scalefinder|auto-key',
                                         f"{plug.get('product')} {plug.get('vendor')}", re.I):
                                continue
                            m = match_au(plug.get('product') or '', plug.get('vendor'), au_inventory, instrument=False)
                            if _ok(m, plug):
                                entry['effects'].append(_with_state(plug, m['au']))
                                entry['keys'].append(('e', 0, plug.get('source_slot')))
                        if entry['effects']:
                            plan["Stereo Out (FL Master)"] = entry
            else:
                def _insert_chain(first):
                    seq = [first]
                    while len(seq) < 4:
                        dests = [d for d in mroutes.get(seq[-1], []) if d != 0]
                        if not dests or 0 in mroutes.get(seq[-1], []) and len(mroutes.get(seq[-1], [])) > 1:
                            break
                        nxt = min(dests)  # main path; FX returns are normally numbered higher
                        if nxt in seq or any(w in (mnames.get(nxt) or '').casefold() for w in RETURN_WORDS):
                            break
                        seq.append(nxt)
                    return seq
                feeders_of = {}
                for c, r in routing.items():
                    feeders_of.setdefault(int(r.get('mixer') or 0), []).append(c)
                bus_copies = []
                for cid, r in sorted(routing.items()):
                    name = (r.get('name') or '').strip()
                    if not name or not r.get('mixer') or int(r.get('type', 0)) == 5:  # 5 = automation clip
                        continue
                    chain = _insert_chain(int(r['mixer']))
                    added = set(plan.get(name, {}).get('keys', []))
                    for mx in chain:
                        for plug in sorted(eff_by_mixer.get(mx, []), key=lambda p: p.get('source_slot') or 0):
                            key = ('e', mx, plug.get('source_slot'))
                            if key in added:
                                continue
                            m = match_au(plug.get('product') or '', plug.get('vendor'), au_inventory, instrument=False)
                            if _ok(m, plug):
                                plan.setdefault(name, {'instrument': None, 'effects': [], 'keys': []})['effects'].append(_with_state(plug, m['au']))
                                plan[name]['keys'].append(key); added.add(key)
                    if len(chain) > 1 or len([f for f in feeders_of.get(int(r['mixer']), []) if int(routing[f].get('type', 0)) != 5]) > 1:
                        bus_copies.append(f"{name}: FL " + " -> ".join(f"Insert {mx}" + (f" ({mnames[mx]})" if mnames.get(mx) else "") for mx in chain))
                if bus_copies:
                    report.record('BUS_CHAINS_COPIED_TO_TRACKS', 'repaired',
                                  'Shared FL inserts / buses: their plugin chains were copied onto each feeding track (stand-in '
                                  'until real Logic buses; parallel buses, sends and the master chain are not built yet).',
                                  phase='plugins', details={'lines': bus_copies}, partial=True)
                    if bus_fail:
                        qs_lines.append("REAL BUSES FAILED - using stand-in (bus plugins copied onto each track): " + bus_fail)
                    qs_lines += ["BUS STAND-IN " + l for l in bus_copies]
        if plan:
            from au_loader import insert_plugins
            loaded_dir = work / (bundle.name + '.au-tmp')
            au_lines = insert_plugins(bundle, loaded_dir, {k: {'instrument': v['instrument'], 'effects': v['effects'],
                                                                   'strip_uuid': v.get('strip_uuid'),
                                                                   'instrument_key': next((x for x in v['keys'] if x[0] == 'i'), None),
                                                                   'effect_keys': [x for x in v['keys'] if x[0] == 'e']}
                                                               for k, v in plan.items()}, placements=placements)
            shutil.rmtree(bundle); loaded_dir.rename(bundle)
            failed_tracks = {l.split("'")[1] for l in au_lines if l.startswith('NOT LOADED')}
            for name, v in plan.items():
                if name not in failed_tracks:
                    loaded_keys.update(v['keys'])
            qs_lines += [l for l in au_lines if not l.startswith('NOT LOADED')]
            report.record('AU_PLUGINS_LOADED', 'repaired', 'Matched Audio Units inserted at default settings.',
                          phase='plugins', details={'lines': au_lines}, partial=True)
        if bus_plan and bus_info:
            # sends go in after the plug-ins (Logic keeps a strip's records in slot order: send = slot 0)
            from bus_writer import write_sends, verify as verify_buses, BusGuardError as _BusGuard
            sends = {}
            for aux in bus_plan['auxes']:
                if aux['sends']:
                    sends[bus_info['aux_uuid'][aux['bus']]] = [dict(x, frm=aux['name']) for x in aux['sends']]
            for nm, ss in bus_plan['track_sends'].items():
                for u in bus_info['track_uuid'].get(nm, []):
                    sends[u] = [dict(x, frm=nm) for x in ss]
            if sends:
                send_tmp = work / (bundle.name + '.send-tmp')
                bus_manual = write_sends(bundle, send_tmp, sends)
                shutil.rmtree(bundle); send_tmp.rename(bundle)
            try:
                bus_check = verify_buses((bundle / 'Alternatives/000/ProjectData').read_bytes())
            except _BusGuard as exc:
                raise GuardrailError(exc.code, str(exc), exc.details)
            label_of = {a['bus']: a['name'] for a in bus_plan['auxes']}
            aux_plugins = {k: [fx['name'] for fx in v['effects']] for k, v in plan.items() if v.get('strip_uuid')}
            written = {(x['frm'], x['bus']) for ss in sends.values() for x in ss[:1]} - {(x['frm'], x['bus']) for x in bus_manual}
            for a in bus_plan['auxes']:
                bus_lines.append(f"  Aux {a['bus']} \"{a['name']}\" (FL Insert {a['insert']}): input Bus {a['bus']} -> output "
                                 + (f"Bus {a['out_bus']} \"{a['out_label']}\"" if a['out_bus'] else 'Stereo Out')
                                 + (f", fader {20 * math.log10(a['fader_linear']):+.1f} dB" if a.get('fader_linear') else
                                    ', fader -inf (off in FL)' if a.get('fader_linear') == 0 else ''))
                bus_lines.append(f"      fed by: {', '.join(a['feeders']) or '(sends only)'}")
                pl = aux_plugins.get(f"Aux {a['bus']} {a['name']}")
                bus_lines.append(f"      plugins: {', '.join(pl) if pl else '(none loaded)'}")
                for x in a['sends']:
                    if (a['name'], x['bus']) in written:
                        bus_lines.append(f"      send: Bus {x['bus']} \"{x['label']}\" at {x['db']:+.1f} dB")
            routed = sorted(bus_plan['track_out'].items(), key=lambda kv: (kv[1], kv[0]))
            bus_lines.append('  Track outputs:')
            bus_lines += [f"      {nm} -> Bus {b} \"{label_of.get(b, '?')}\"" for nm, b in routed if nm in bus_info['track_uuid']]
            for nm, ss in sorted(bus_plan['track_sends'].items()):
                for x in ss:
                    if (nm, x['bus']) in written:
                        bus_lines.append(f"      {nm}: send to Bus {x['bus']} \"{x['label']}\" at {x['db']:+.1f} dB")
            if bus_manual:
                bus_lines.append('  SENDS TO ADD BY HAND (only one send per channel is written automatically for now):')
                bus_lines += [f"      - \"{x['frm']}\": send to Bus {x['bus']} \"{x['label']}\" at {x['db']:+.1f} dB" for x in bus_manual]
            report.record('LOGIC_BUSES_BUILT', 'repaired',
                          f"{len(bus_plan['auxes'])} FL buses became Logic Aux channels; {len(bus_plan['track_out'])} tracks routed to them; "
                          f"{len(written)} sends written, {len(bus_manual)} listed to add by hand.",
                          phase='plugins', details={'lines': bus_lines, 'check': {'auxes': len(bus_check['auxes']),
                                                    'outputs': len(bus_check['outputs']), 'sends': len(bus_check['sends'])}},
                          partial=bool(bus_manual))
        # automation (KNOWN-BUGS 30, 34): FL mixer-insert AND channel-rack volume/pan -> Logic. Runs with or without
        # FL buses (before v1.31 a song without buses got no automation at all).
        auto_lines, auto_skipped, static_mix_done = [], [], set()
        if os.environ.get('FL2LOGIC_NO_AUTOMATION') != '1':
            try:
                from automation_writer import fl_lanes, write_automation
                from graft_quick_sampler import records as _records
                ins_tracks = {}
                for cid, r in routing.items():
                    if (r.get('name') or '').strip() and int(r.get('type', 0)) != 5:
                        ins_tracks.setdefault(int(r.get('mixer') or 0), []).append(re.sub(r'\s*#\d+$', '', r['name']).strip())
                from automation_writer import flp_volume_pan, plugin_lanes
                _recs_now = _records((bundle / 'Alternatives/000/ProjectData').read_bytes())
                lanes, auto_skipped = fl_lanes(repaired, _recs_now,
                                               aux_env=(bus_info or {}).get('aux_env', {}), insert_tracks=ins_tracks,
                                               imported=imported, extra=flp_volume_pan(fl_clips))
                # plug-in knobs + FL slot mix knobs (automated or static below 100 %) -> the plug-in's own parameter
                p_lanes, p_done, p_todo = plugin_lanes(fl_clips, placements, _recs_now, profile.get('plugins', []))
                lanes += p_lanes
                auto_skipped = [x for x in auto_skipped if not x.startswith('Plugin knob:') or not fl_clips] + p_todo
                static_mix_done = {l['key'] for l in p_lanes if l.get('static')}
                if lanes:
                    auto_tmp = work / (bundle.name + '.auto-tmp')
                    auto_lines = write_automation(bundle, auto_tmp, lanes)
                    shutil.rmtree(bundle); auto_tmp.rename(bundle)
            except Exception as exc:
                auto_lines = [f"Automation could not be written ({type(exc).__name__}: {exc}) - project kept without it"]
                report.record('AUTOMATION_FAILED', 'warn', auto_lines[0], phase='plugins', partial=True)
        # mixer in FL insert order (KNOWN-BUGS 40): Logic's mixer follows the arrange list; buses were all at the end
        mixer_lines = []
        if os.environ.get('FL2LOGIC_NO_MIXER_ORDER') != '1':
            try:
                from mixer_order import order_like_fl
                ins_of_name = {}
                for cid, r in routing.items():
                    if (r.get('name') or '').strip() and int(r.get('type', 0)) != 5:
                        ins_of_name.setdefault(re.sub(r'\s*#\d+$', '', r['name']).strip(), int(r.get('mixer') or 0))
                mixer_lines = order_like_fl(bundle, insert_of_name=ins_of_name, aux_env=(bus_info or {}).get('aux_env', {}))
            except Exception as exc:
                mixer_lines = [f"Mixer order kept as written ({type(exc).__name__}: {exc})"]
            if mixer_lines:
                report.record('MIXER_ORDER', 'repaired' if mixer_lines[0].startswith('Tracks') else 'warn', mixer_lines[0],
                              phase='plugins', details={'lines': mixer_lines})
        # the bus plan's list is every FL automation clip's NAME; with the FLP read directly the real per-lane result is known
        auto_todo = ([] if fl_clips else list((bus_plan or {}).get('automation', []))) + list(auto_skipped)
        if auto_lines or auto_todo:
            a_lines = []
            if auto_lines:
                a_lines.append('AUTOMATION converted (FL volume/pan, slot mix knobs and plug-in knobs -> Logic, mode Read; press A in Logic to show):')
                a_lines += [f"    - {l}" for l in auto_lines]
            if auto_todo:
                a_lines.append('FL automation NOT converted (redo in Logic if needed) - with the reason:')
                a_lines += [f"    - {n}" for n in auto_todo]
            report.record('AUTOMATION_CONVERTED', 'repaired' if auto_lines else 'warn',
                          f"{len([l for l in auto_lines if 'automation points' in l])} FL automation lanes converted, "
                          f"{len(auto_todo)} not converted.", phase='plugins', details={'lines': a_lines},
                          partial=bool(auto_todo))
        used_inserts = {int(r.get('mixer') or 0) for r in routing.values()} | \
            ({a['insert'] for a in bus_plan['auxes']} if bus_plan else set())
        for plug in profile.get('plugins', []):
            where = (f"channel {plug.get('source_channel')}" if plug.get('location') == 'instrument'
                     else f"mixer {plug.get('source_mixer')} slot {plug.get('source_slot')}")
            key = ('i', plug.get('source_channel')) if plug.get('location') == 'instrument' else ('e', plug.get('source_mixer'), plug.get('source_slot'))
            if key in loaded_keys:
                m = match_au(plug.get('product') or '', plug.get('vendor'), au_inventory, instrument=plug.get('location') == 'instrument')
                how = "your FL settings copied" if key in settings_keys else "default settings - re-apply your sound/preset"
                snd = f"  [FL sound: {plug['vst2_program_name']}]" if plug.get('vst2_program_name') else ""
                if plug.get('slot_wet') is not None and 0 < plug['slot_wet'] < 100 and key in static_mix_done:
                    snd += f"  [FL mix knob {plug['slot_wet']}% -> set on the plugin's own Mix control (automation lane)]"
                elif plug.get('slot_wet') is not None and 0 < plug['slot_wet'] < 100:
                    snd += (f"  [FL MIX KNOB {plug['slot_wet']}% - Logic plays it at 100%: set the plugin's own mix to "
                            f"{plug['slot_wet']}% or move it to a parallel bus]")
                plugin_rows.append((where, f"LOADED {where:18} FL: {plug.get('product')}  ->  {m['au']['name']} ({how}){snd}", {**m, 'status': 'loaded'}))
                continue
            not_loaded.append(f"{plug.get('product')} ({plug.get('vendor')}, {plug.get('source_format')}) - {plug.get('location')} on {where}")
            m = match_au(plug.get('product') or '', plug.get('vendor'), au_inventory,
                         instrument=plug.get('location') == 'instrument') if au_inventory else {'status': 'unknown', 'au': None, 'note': 'AU list not available'}
            icon = {'exact': 'OK ', 'edition': '~  ', 'version': '~  ', 'missing': 'X  '}.get(m['status'], '?  ')
            use = f"use AU \"{m['au']['name']}\" ({m['note']})" if m.get('au') else m['note']
            mx_ = plug.get('source_mixer')
            no_track = {mm.group(1) for l in (qs_lines + list(locals().get('au_lines') or [])) for mm in [re.match(r"NOT LOADED \(no Logic track named '(.+?)'\)", l)] if mm}
            if plug.get('location') == 'instrument' and m.get('au') and (plug.get('channel_name') or '').strip() in no_track:
                use += " - not loaded: this channel's notes are not used in the FL Playlist, so Logic got no track for it"
            elif plug.get('slot_on') is False:
                use += " - not loaded: this slot was switched OFF in FL"
            elif plug.get('slot_wet') == 0:
                use += " - not loaded: its mix knob was at 0% in FL (if automation brought it in, add it back)"
            elif m.get('au') and any(k in m['au']['name'].casefold() for k in never_names):
                use += " - not auto-loaded: Acustica plugins crashed Logic when loaded this way (test it on a new track first)"
            elif m.get('au') and _skipped(m):
                use += " - not auto-loaded (on the skip list: this plugin reports problems when created without settings)"
            elif m.get('au') and plug.get('location') != 'instrument' and mx_ == 0 and re.search(
                    r'soundid|sonarworks|listento|audiomovers|meter|scalefinder|auto-key', f"{plug.get('product')} {plug.get('vendor')}", re.I):
                use += " - left off on purpose: a listening/monitoring plugin on FL's Master, not part of the mix"
            elif m.get('au') and plug.get('location') != 'instrument' and mx_ not in (None, 0) and int(mx_) not in used_inserts:
                use += f" - not loaded: nothing in the song plays through FL Insert {mx_} (unused template insert)"
            elif m.get('au') and m['status'] in ('edition', 'version'):
                use += " - not auto-loaded: a different version/edition is installed (load it and check the sound)"
            snd = f"  [FL sound: {plug['vst2_program_name']}]" if plug.get('vst2_program_name') else ""
            plugin_rows.append((where, f"{icon} {where:18} FL: {plug.get('product')} ({plug.get('vendor')}, {plug.get('source_format')})  ->  {use}{snd}", m))
        not_loaded += [l for l in qs_lines if l.startswith('NOT LOADED')]
        counts = {k: sum(1 for *_, m in plugin_rows if m['status'] == k) for k in ('loaded', 'exact', 'edition', 'version', 'missing')}
        # ---- SUMMARY at the top (KNOWN-BUGS 33): what came over, what to do by hand
        from collections import Counter as _C
        rows_txt = [row for _, row, _ in plugin_rows]
        def _prod(row):
            mm = re.search(r'FL: (.+?)(?: \(| +->)', row)
            return mm.group(1).strip() if mm else '?'
        loaded_set = [r for r in rows_txt if r.startswith('LOADED')]
        with_set = [r for r in loaded_set if 'settings copied' in r]
        dflt = _C(_prod(r) for r in loaded_set if 'settings copied' not in r)
        reasons = [('instrument not used in the Playlist', 'notes are not used in the FL Playlist'), ('switched off in FL', 'switched OFF in FL'), ('mix knob at 0% in FL', "mix knob was at 0%"),
                   ('unused template inserts', 'unused template insert'), ('monitoring plugins on FL Master', 'listening/monitoring'),
                   ('Acustica (crash protection)', 'Acustica plugins crashed'), ('skip list', 'on the skip list'),
                   ('other version installed', 'different version/edition')]
        nl = [r for r in rows_txt if not r.startswith('LOADED')]
        missing = _C(_prod(r) for r in nl if r.startswith('X '))
        mixes = [re.sub(r'^LOADED +', '', r.split('  ->')[0]).replace('FL: ', '') + f" at {re.search(r'MIX KNOB (\d+)%', r).group(1)}%"
                 for r in loaded_set if 'MIX KNOB' in r]
        summary = ['SUMMARY',
                   f"  Plugins loaded: {len(loaded_set)}  ({len(with_set)} with your FL settings, {len(loaded_set) - len(with_set)} at default settings)"]
        if dflt:
            summary.append('    at default settings: ' + ', '.join(f"{k}" + (f" x{v}" if v > 1 else '') for k, v in dflt.most_common()))
        for label, key in reasons:
            n = sum(1 for r in nl if key in r)
            if n:
                summary.append(f"  Not loaded - {label}: {n}")
        if missing:
            summary.append(f"  Not installed on this Mac as Audio Unit: {sum(missing.values())}  (" +
                           ', '.join(f"{k}" + (f" x{v}" if v > 1 else '') for k, v in missing.most_common(12)) + (', ...' if len(missing) > 12 else '') + ')')
        if mixes:
            summary.append(f"  TO FIX BY HAND - FL mix knob below 100% (Logic plays these at 100%): {len(mixes)}")
            summary += [f"    - {x}" for x in mixes]
        if bus_plan:
            summary.append(f"  Buses: {len(bus_plan['auxes'])} Logic Aux channels (see BUSES below)" +
                           (f"; TO DO BY HAND: {len(bus_manual)} extra sends (listed under BUSES)" if bus_manual else ''))
        auto_ok = [l for l in (locals().get('auto_lines') or []) if 'automation points' in l]
        _todo = locals().get('auto_todo') or []
        summary.append(f"  Automation: {len(auto_ok)} lanes converted" +
                       (f"; {len(_todo)} FL automation lanes not converted yet (listed under AUTOMATION)" if _todo else ''))
        nmiss = len(profile.get('missing_active_references', []))
        _gain_ev = [e for e in (locals().get('proof') or {}).get('events', [])
                    if e.get('code') in ('fl_gain_plugin_applied', 'gain_moved_to_fader')]
        gain_lines = []
        for e in _gain_ev:
            d_ = e.get('details') or {}
            if e['code'] == 'fl_gain_plugin_applied':
                gain_lines.append(f"FL Insert {d_.get('mixer')} slot {d_.get('slot')}: mvMeter2 PreGain {d_.get('gain_db'):+.1f} dB "
                                  + ("baked into the audio (before the insert's plugins, as in FL)" if 'baked' in e['message']
                                     else "on the fader (it sits after other plugins in FL - approximation)"))
            else:
                gain_lines.append(f"{d_.get('track')}: {d_.get('fader_db'):+.1f} dB of that boost is on the Logic fader "
                                  "(the audio would clip otherwise)")
        n_norm = sum(1 for a in (locals().get('proof') or {}).get('audio_placements', [])
                     if (a.get('normalize_gain') or 1.0) != 1.0)
        if n_norm:
            gain_lines.append(f"FL 'Normalize' applied to {n_norm} audio clips (FL plays those samples normalized)")
        summary.append(f"  FL gain stages applied: {len(gain_lines)}" + (' (listed under GAIN STAGES)' if gain_lines else ''))
        summary.append(f"  Missing samples: {nmiss}" + (' (listed below)' if nmiss else ''))
        conversion_report = ['CONVERSION REPORT', '', *summary, '',
                             'PLUGINS (every FL plugin, where it went and why)',
                             f"  LOADED = loaded automatically (each line says: your FL settings or default) ({counts['loaded']})   OK = installed but not loaded - the line says why ({counts['exact']})   ~ = other edition/version installed ({counts['edition'] + counts['version']})   X = not installed as AU ({counts['missing']})",
                             *(row for _, row, _ in plugin_rows), '',
                             *(['BUSES (FL mixer inserts that became Logic Aux channels - see them in the Logic Mixer)', *bus_lines, '']
                               if bus_lines else []),
                             *(['GAIN STAGES (FL gain beyond faders: gain plugins, Normalize)', *(f"  - {l}" for l in gain_lines), '']
                               if gain_lines else []),
                             *(['AUTOMATION (FL automation clips)', *(f"  {l}" for l in (locals().get('a_lines') or [])), '']
                               if locals().get('a_lines') else []),
                             'MISSING SAMPLES / AUDIO FILES (not found on your drives - left out of the Logic project)',
                             *(f"- FL channel {e['channel']}: {e['reference']}" for e in profile.get('missing_active_references', [])),
                             *([] if profile.get('missing_active_references') else ['(none)']), '',
                             'OTHER ITEMS NOT LOADED',
                             *(f"- {l}" for l in qs_lines if l.startswith('NOT LOADED')), '',
                             'LOADED AUTOMATICALLY',
                             *(f"- {l}" for l in qs_lines if not l.startswith(('NOT LOADED', 'rewired'))),
                             f"- every track has its own mixer channel ({sum(1 for l in qs_lines if l.startswith('rewired'))} channel assignments fixed)"]
        report.record('PLUGIN_AU_MATCHES', 'info', 'Matched FL plugins to installed Audio Units (advisory).', phase='plugins',
                      details={'rows': [{'where': w, 'status': m['status'], 'au': (m['au'] or {}).get('name'),
                                         'au_codes': [(m['au'] or {}).get(k) for k in ('type', 'subtype', 'manufacturer')]}
                                        for w, _, m in plugin_rows]})
        (bundle / 'Media').mkdir(exist_ok=True)
        (bundle / 'Media' / 'Conversion Report.txt').write_text('\n'.join(conversion_report) + '\n')
        (work / 'Conversion Report.txt').write_text('\n'.join(conversion_report) + '\n')
        try:
            from logicx.projectdata import ProjectData
            pd_path = bundle / 'Alternatives/000/ProjectData'
            pdx = ProjectData.parse(pd_path.read_bytes())
            names = [f"NOT LOADED: {line.split(' - ')[0]}"[:60] for line in not_loaded][:20]
            if names:
                pdx.set_markers([(i, n) for i, n in enumerate(names)], ppq=960)
                pd_path.write_bytes(pdx.serialize())
        except Exception as exc:  # report file still carries the list
            report.record('NOT_LOADED_MARKERS', 'warn', f'Could not write bar-1 markers: {exc}', phase='native_instruments', partial=True)
        # App mode: the FL package is kept separately in the user's packages folder, so don't
        # duplicate the whole source inside every Logic project (big time + space cost on slow drives).
        app_mode = os.environ.get('FL2LOGIC_APP') == '1'
        recovery = bundle / 'Media/FL Migration Data'
        recovery.mkdir(parents=True, exist_ok=True)
        shutil.copy2(flp, recovery / 'original-source.flp')
        if not app_mode:
            retained = bundle / 'Media/Original Source Project'
            shutil.copytree(staged, retained)
            verify_preserved_tree(staged, retained, inventory)
        if source_digest and sha256(source) != source_digest:
            raise GuardrailError('INPUT_CHANGED_DURING_RUN', 'The supplied archive/FLP changed during conversion.')
        report.record('ORIGINALS_PRESERVED', 'pass', 'Every supplied file is byte-identical to its intake hash, and all folders are retained.', phase='packaging')
        if report.data['partial_reasons'] and not allow_partial:
            raise GuardrailError('UNAPPROVED_PARTIAL_EXPORT', 'Losses were discovered; strict mode cannot publish a partial result.')
        status = 'partial_structurally_verified' if report.data['partial_reasons'] else 'structurally_verified_runtime_pending'
        report.finish(status)
        readme = work / 'READ-ME-FIRST.txt'
        readme.write_text('GUARDED EXPERIMENTAL FL TO LOGIC TEST\n\n'
            f'Status: {status}\nNative opening/playback on macOS is NOT verified.\n'
            'No instrument/effect stems were rendered. Any audio transformations are listed in conversion-checks.json.\n'
            'Original source folder is inside Media/Original Source Project.\n'
            'Plugin identities/source state do NOT mean automatic plugin loading.\n'
            'sampler-plan.json records requested Quick Sampler assignments only; it does not load instruments.\n'
            'See conversion-checks.json and logic-report.json for all repairs, warnings, and unmet capabilities.\n')
        for file in [work / 'source-inventory.json', work / 'source-geometry-proof.json', work / 'sampler-plan.json']:
            shutil.copy2(file, recovery / file.name)
        if app_mode:
            # No download zip: the app moves the verified bundle straight to the output folder.
            report.record('FINAL_PACKAGE_INTEGRITY', 'pass', 'App mode: bundle handed over directly (no zip).', phase='packaging')
            report.finish(status)
            shutil.copy2(report.path, recovery / report.path.name)
            print(f'Guarded {status}: {bundle}', flush=True)
            return {'status': status, 'bundle': str(bundle), 'conversion_report': str(work / 'Conversion Report.txt'),
                    'report': str(report.path), 'run': str(work)}
        pending = work / 'download.pending.zip'
        with zipfile.ZipFile(pending, 'w', compression=zipfile.ZIP_DEFLATED) as z:
            for file in bundle.rglob('*'):
                if file.is_file() or file.is_dir():
                    z.write(file, str(file.relative_to(work)))
            for file in [readme, work / 'logic-report.json', work / 'Conversion Report.txt']:
                z.write(file, file.name)
        with zipfile.ZipFile(pending) as z:
            if z.testzip() is not None:
                raise GuardrailError('PACKAGE_CRC_FAILURE', 'Final download failed archive integrity checks.')
            prefix = bundle.name + '/Media/Original Source Project/'
            for entry in inventory:
                if hashlib_digest(z.read(prefix + entry['path'])) != entry['sha256']:
                    raise GuardrailError('PACKAGED_SOURCE_MISMATCH', 'Final download is missing or changed a source file.', {'path': entry['path']})
            for directory in staged.rglob('*'):
                if directory.is_dir() and prefix + str(directory.relative_to(staged)) + '/' not in z.namelist():
                    raise GuardrailError('PACKAGED_DIRECTORY_MISSING', 'Final ZIP omitted a supplied folder.')
        report.record('FINAL_PACKAGE_INTEGRITY', 'pass', 'ZIP integrity, original file contents, and original folders verified.', phase='packaging')
        report.finish(status)
        shutil.copy2(report.path, recovery / report.path.name)
        with zipfile.ZipFile(pending, 'a', compression=zipfile.ZIP_DEFLATED) as z:
            z.write(report.path, report.path.name)
            z.write(recovery / report.path.name, str((recovery / report.path.name).relative_to(work)))
        with zipfile.ZipFile(pending) as z:
            if len(z.namelist()) != len(set(z.namelist())) or z.testzip() is not None:
                raise GuardrailError('FINAL_REPORT_PACKAGE_INTEGRITY', 'ZIP with its final report failed duplicate-entry/CRC checks.')
        package = work / 'logic-test.zip'
        pending.replace(package)  # A download is published only after all checks pass.
        print(f'Guarded {status}: {package}', flush=True)
        return {'status': status, 'package': str(package), 'report': str(report.path), 'run': str(work)}
    except Exception as exc:
        code = getattr(exc, 'code', 'UNSAFE_OR_UNSUPPORTED_STAGE')
        report.record(code, 'block', str(exc), phase='failure', details=getattr(exc, 'details', {}))
        report.finish('blocked')
        (work / 'failure.txt').write_text(str(exc) + '\n')
        # No final-named download is returned after a blocked check.
        (work / 'logic-test.zip').unlink(missing_ok=True)
        return {'status': 'blocked', 'error': str(exc), 'report': str(report.path), 'run': str(work)}


def hashlib_digest(data):
    import hashlib
    return hashlib.sha256(data).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source', type=Path)
    parser.add_argument('--project')
    parser.add_argument('--allow-partial', action='store_true')
    parser.add_argument('--allow-audio-approximation', action='store_true')
    parser.add_argument('--check-only', action='store_true')
    args = parser.parse_args()
    try:
        result = convert_project(args.source, project_choice=args.project, allow_partial=args.allow_partial,
            allow_audio_approximation=args.allow_audio_approximation, check_only=args.check_only)
    except GuardrailError as exc:
        print(f'Blocked: {exc}', file=sys.stderr)
        return 1
    print(json.dumps(result, indent=2), flush=True)
    return 1 if result['status'] == 'blocked' else 0


if __name__ == '__main__':
    raise SystemExit(main())
