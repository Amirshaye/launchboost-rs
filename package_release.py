"""Package the tested Windows x64 CLI, desktop and Smart Cache executables."""
import argparse
import hashlib
import json
import pathlib
import re
import struct
import tomllib
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent


def validate_pe_x64(exe: bytes, subsystem: int = None) -> None:
    if len(exe) < 64 or exe[:2] != b'MZ':
        raise ValueError('not a Windows PE executable')
    offset, = struct.unpack_from('<I', exe, 0x3c)
    if offset < 64 or offset + 24 > len(exe) or exe[offset:offset+4] != b'PE\0\0':
        raise ValueError('invalid Windows PE header')
    machine, = struct.unpack_from('<H', exe, offset+4)
    if machine != 0x8664:
        raise ValueError('expected a Windows x64 executable')
    optional_size, = struct.unpack_from('<H', exe, offset+20)
    optional = offset+24
    if optional_size < 70 or optional+optional_size > len(exe):
        raise ValueError('invalid PE optional header')
    if struct.unpack_from('<H',exe,optional)[0] != 0x20b:
        raise ValueError('expected PE32+ executable')
    if subsystem is not None and struct.unpack_from('<H',exe,optional+68)[0] != subsystem:
        raise ValueError('unexpected Windows executable subsystem')


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def package(exe: pathlib.Path, gui: pathlib.Path, output: pathlib.Path, commit: str, smart_cache: pathlib.Path | None = None) -> pathlib.Path:
    if not re.fullmatch(r'[0-9a-f]{40}', commit):
        raise ValueError('provide the full tested Git commit SHA')
    binary = exe.read_bytes()
    validate_pe_x64(binary,3) # Windows console
    desktop=gui.read_bytes()
    validate_pe_x64(desktop,2) # Windows GUI
    cache=(smart_cache or exe.with_name("launchboost-smart-cache.exe")).read_bytes()
    validate_pe_x64(cache,3)
    version = tomllib.loads((ROOT/'Cargo.toml').read_text(encoding='utf-8'))['package']['version']
    output.mkdir(parents=True, exist_ok=False)
    metadata = {'version': version, 'commit': commit, 'platform': 'windows-x64',
                'executable_sha256': sha(binary), 'gui_executable_sha256': sha(desktop), 'smart_cache_executable_sha256': sha(cache), 'signature_status': 'not verified by packaging'}
    quickstart = f'''LaunchBoost RS {version} - Windows x64\n\nExtract the ZIP. Double-click launchboost-gui.exe to use the desktop interface (no Python needed).\nLive Boost starts ON. Minimize this window and open apps as usual. Eligible launches get a short CPU priority boost when the CPU is busy. Click Live Boost to turn it off.\nFor optional manual measurements, select a trusted application, then Measure normal launch. Try Prepare and launch only if desired.\nClose the target yourself between trials and compare total time.\nOptional: enter an existing working folder, quoted application arguments, and a 1-600 second timeout.\nCache options allows selecting app files, adjacent DLLs, bounded budget and preparation time.\nFor more evidence, click Start 8 pairs, close the target after each trial and click Next.\nWhen complete, Save CSV + policy writes new files; Launch profile uses the measured decision.\nA missing, mismatched or disabled policy selects normal launch. See GUI.md.\n\nCLI and optional Python tools: open PowerShell in the extracted directory.\nReplace the sample path with a trusted installed .exe. Close the app completely between trials.\n\n.\\launchboost.exe --version\n.\\launchboost.exe --mode window -- "C:\\Path\\App.exe"\n.\\launchboost.exe --warm --mode window -- "C:\\Path\\App.exe"\n\nCompare repeated runs, including total time. Results depend on your PC.\nOptional tools (Python 3 installed, same extracted folder):\npython .\\benchmark.py --tool .\\launchboost.exe --pairs 8\npython .\\calibrate.py --tool .\\launchboost.exe --exe "C:\\Path\\App.exe" --output benchmarks/app --mode window --pairs 8 --neighbors\nIf calibration creates launch.policy, run:\n.\\launchboost.exe --auto benchmarks/app/launch.policy --mode window --neighbors -- "C:\\Path\\App.exe"\nA disabled policy is a valid result. Choose a new calibration output folder each time.\nRecalibrate after updating; previous-version profiles fall back to normal launch.\nSee GUI.md for opt-in Smart Standby, Auto Learn, Smart Cache, Render Guard and Performance Dashboard.\nSmart Cache CLI: .\\launchboost-smart-cache.exe --help\nOffline analyzer: python .\\startup_analyzer.py benchmarks/run-example/report.json\nAdobe benchmarks are opt-in, require the installed app and no active user work; see STARTUP_ANALYZER.md and SMART_STANDBY.md.\nSee TECHNICAL.md and CODE_SIGNING.md. Do not bypass security warnings.\n'''
    entries = {'launchboost.exe': binary, 'launchboost-gui.exe': desktop, 'launchboost-smart-cache.exe': cache, 'QUICKSTART.txt': quickstart.encode(),
               'BUILD.json': (json.dumps(metadata, indent=2)+'\n').encode(),
               **{name: (ROOT/name).read_bytes() for name in ['LICENSE','CONTRIBUTING.md','TECHNICAL.md','CODE_SIGNING.md','PRIVACY.md','GUI.md','calibrate.py','benchmark.py']},
               **{pathlib.PurePosixPath(path).name: (ROOT/path).read_bytes() for path in [
                   'tools/benchmark_adobe.py','tools/benchmark_adobe_boost.py','tools/benchmark_synthetic.py','tools/benchmark_synthetic_compare.py','tools/benchmark_smart_cache_adobe.py','tools/benchmark_adobe_wpr.py','tools/startup_analyzer.py',
                   'docs/SMART_STANDBY.md','docs/smart-cache.md','docs/STARTUP_ANALYZER.md','docs/live-v028.json']}}
    # Include only explicit versioned screenshot paths referenced by the guide.
    # This keeps the portable guide usable offline without crawling directories.
    guide=entries['GUI.md'].decode('utf-8')
    for image_path in re.findall(r'!\[[^\]]*\]\((docs/launchboost-v[0-9]+\.[0-9]+\.[0-9]+-window\.png)\)',guide):
        # Keep the archive flat, matching the clean-extraction verifier.
        # Only the bundled guide is rewritten; the repository guide stays intact.
        name=pathlib.PurePosixPath(image_path).name
        entries[name]=(ROOT/image_path).read_bytes()
        guide=guide.replace(']('+image_path+')',']('+name+')')
    entries['GUI.md']=guide.encode('utf-8')
    # The translated repository READMEs are not part of this portable layout.
    # Preserve the links at the exact source revision instead of creating
    # dead local anchors, and include the historical raw example offline.
    technical=entries['TECHNICAL.md'].decode('utf-8')
    technical=re.sub(r'\]\((README(?:\.[a-z]+)?\.md)\)',
                     lambda m: f'](https://github.com/Amirshaye/launchboost-rs/blob/{commit}/{m.group(1)})',technical)
    entries['TECHNICAL.md']=technical.replace('](docs/live-v028.json)','](live-v028.json)').encode('utf-8')
    for doc in ('SMART_STANDBY.md','smart-cache.md','STARTUP_ANALYZER.md'):
        value=entries[doc].decode('utf-8')
        for script in ('benchmark_adobe.py','benchmark_adobe_boost.py','benchmark_synthetic.py','benchmark_synthetic_compare.py','benchmark_smart_cache_adobe.py','benchmark_adobe_wpr.py','startup_analyzer.py'):
            value=value.replace('tools/'+script,script)
        # Portable Smart Cache CLI is included; repository build commands are optional.
        if doc=='smart-cache.md':
            value=value.replace('.\\target\\release\\launchboost-smart-cache.exe','.\\launchboost-smart-cache.exe')
        if doc=='STARTUP_ANALYZER.md':
            value=value.replace('docs/live-v028.json','live-v028.json')
        entries[doc]=value.encode('utf-8')
    name = 'LaunchBoost-Windows-x64.zip'
    archive = output/name
    with zipfile.ZipFile(archive, 'x', compression=zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for filename, data in sorted(entries.items()):
            info = zipfile.ZipInfo(filename, (2026, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            z.writestr(info, data)
    with zipfile.ZipFile(archive) as z:
        if z.testzip() is not None or any(z.read(n)!=data for n,data in entries.items()):
            raise ValueError('package verification failed')
    (output/'SHA256SUMS.txt').write_text(f'{sha(archive.read_bytes())}  {name}\n', encoding='ascii')
    return archive


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--exe',required=True,type=pathlib.Path)
    p.add_argument('--gui',required=True,type=pathlib.Path)
    p.add_argument('--smart-cache',type=pathlib.Path,help='Defaults to sibling launchboost-smart-cache.exe')
    p.add_argument('--output',required=True,type=pathlib.Path)
    p.add_argument('--commit',required=True)
    a=p.parse_args()
    print(package(a.exe,a.gui,a.output,a.commit,a.smart_cache))

if __name__=='__main__':
    main()
