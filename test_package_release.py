import pathlib, tempfile, unittest, zipfile, struct, hashlib, json
from package_release import package, validate_pe_x64
from verify_portable import validate_archive,calibration_failure

class PackagingTest(unittest.TestCase):
    def fixture(self,subsystem=3):
        # Header-only synthetic fixture used exclusively to test packaging logic.
        raw = bytearray(512)
        raw[:2] = b'MZ'
        struct.pack_into('<I', raw, 60, 64)
        raw[64:68] = b'PE\0\0'
        struct.pack_into('<H', raw, 68, 0x8664)
        struct.pack_into('<H', raw, 84, 240)
        struct.pack_into('<H', raw, 88, 0x20b)
        struct.pack_into('<H', raw, 156, subsystem)
        return bytes(raw)

    def test_package_integrity(self):
        with tempfile.TemporaryDirectory() as folder:
            root=pathlib.Path(folder)
            exe=root/'fixture.exe';exe.write_bytes(self.fixture())
            gui=root/'gui.exe';gui.write_bytes(self.fixture(2))
            cache=root/'launchboost-smart-cache.exe';cache.write_bytes(self.fixture())
            archive=package(exe,gui,root/'out','a'*40)
            with zipfile.ZipFile(archive) as z:
                validate_archive(z)
                self.assertIsNone(z.testzip())
                self.assertEqual(z.read('launchboost.exe'),exe.read_bytes())
                self.assertEqual(z.read('launchboost-gui.exe'),gui.read_bytes())
                self.assertEqual(z.read('launchboost-smart-cache.exe'),cache.read_bytes())
                quick=z.read('QUICKSTART.txt').decode()
                self.assertIn('launchboost-gui.exe',quick)
                self.assertIn('Start 8 pairs',quick)
                self.assertIn('Launch profile',quick)
                self.assertIn('working folder',quick)
                self.assertIn('Cache options',quick)
                self.assertIn('responsive glass-style dashboard',z.read('GUI.md').decode())
                png='launchboost-v0.3.1-window.png'
                self.assertEqual(z.read(png),(pathlib.Path(__file__).parent/'docs'/png).read_bytes())
                self.assertIn(']('+png+')',z.read('GUI.md').decode())
                self.assertNotIn('](docs/'+png+')',z.read('GUI.md').decode())
                for script in ('calibrate.py','benchmark.py'):
                    self.assertEqual(z.read(script),pathlib.Path(__file__).with_name(script).read_bytes())
                m=json.loads(z.read('BUILD.json'))
                self.assertEqual(m['executable_sha256'],hashlib.sha256(exe.read_bytes()).hexdigest())
                self.assertEqual(m['gui_executable_sha256'],hashlib.sha256(gui.read_bytes()).hexdigest())
                self.assertEqual(m['smart_cache_executable_sha256'],hashlib.sha256(cache.read_bytes()).hexdigest())
                self.assertIn('startup_analyzer.py',z.namelist())
                self.assertIn('CONTRIBUTING.md',z.namelist())
                self.assertEqual(z.read('live-v028.json'),(pathlib.Path(__file__).parent/'docs/live-v028.json').read_bytes())
                technical=z.read('TECHNICAL.md').decode()
                self.assertIn(f"https://github.com/Amirshaye/launchboost-rs/blob/{'a'*40}/README.fa.md",technical)
                self.assertIn('](live-v028.json)',technical)
                self.assertIn('python startup_analyzer.py live-v028.json',z.read('STARTUP_ANALYZER.md').decode())
                self.assertIn('benchmark_adobe_boost.py',z.namelist())
                self.assertIn('benchmark_adobe_wpr.py',z.namelist())
                self.assertIn('benchmark_smart_cache_adobe.py',z.namelist())
                self.assertIn('benchmark_synthetic_compare.py',z.namelist())
                self.assertEqual(m['signature_status'],'not verified by packaging')
            actual=hashlib.sha256(archive.read_bytes()).hexdigest()
            self.assertEqual((root/'out'/'SHA256SUMS.txt').read_text().split()[0],actual)
            with self.assertRaises(FileExistsError): package(exe,gui,root/'out','a'*40)
            self.assertEqual(hashlib.sha256(archive.read_bytes()).hexdigest(),actual)

    def test_verifier_rejects_nonflat_or_unexpected_members(self):
        for bad in ("../escape.txt", "docs/unexpected.png", "LAUNCHBOOST.EXE", "unexpected.txt"):
            with self.subTest(bad=bad), tempfile.TemporaryDirectory() as folder:
                root=pathlib.Path(folder)
                exe=root/'fixture.exe';exe.write_bytes(self.fixture())
                gui=root/'gui.exe';gui.write_bytes(self.fixture(2))
                cache=root/'launchboost-smart-cache.exe';cache.write_bytes(self.fixture())
                archive=package(exe,gui,root/'out','a'*40)
                with zipfile.ZipFile(archive,'a') as z:z.writestr(bad,b'unsafe')
                with zipfile.ZipFile(archive) as z:
                    with self.assertRaises(AssertionError):validate_archive(z)

    def test_verifier_rejects_broken_portable_doc_link(self):
        with tempfile.TemporaryDirectory() as folder:
            root=pathlib.Path(folder)
            exe=root/'fixture.exe';exe.write_bytes(self.fixture())
            gui=root/'gui.exe';gui.write_bytes(self.fixture(2))
            cache=root/'launchboost-smart-cache.exe';cache.write_bytes(self.fixture())
            archive=package(exe,gui,root/'out','a'*40)
            edited=root/'broken.zip'
            with zipfile.ZipFile(archive) as source,zipfile.ZipFile(edited,'w') as dest:
                for name in source.namelist():
                    data=source.read(name)
                    if name=='TECHNICAL.md':data+=b"\n[Missing](missing.md)\n"
                    dest.writestr(name,data)
            with zipfile.ZipFile(edited) as z:
                with self.assertRaisesRegex(AssertionError,"unresolved portable documentation link"):
                    validate_archive(z)

    def test_portable_calibration_failure_diagnostics_are_bounded_and_sanitized(self):
        with tempfile.TemporaryDirectory() as folder:
            root=pathlib.Path(folder);child=root/"calibration smoke";child.mkdir()
            self.assertEqual(calibration_failure(root)["reason"],"missing_or_invalid_report")
            raw=dict(status="failed",pairs_completed=3,reason="Pre-launch CPU spread exceeded 15 percentage points; incomplete pair discarded before starting its second arm.",
                    private_path="secret",prelaunch_cpu_observations=[dict(pair=3,arm="baseline",cpu_pct=31,private_path="secret"),dict(pair=3,arm="warm",cpu_pct=52)])
            target=child/"calibration.json";target.write_text(json.dumps(raw))
            result=calibration_failure(root)
            self.assertEqual(result["reason"],"cpu_spread_exceeded")
            self.assertEqual(result["pairs_completed"],3)
            self.assertEqual(result["prelaunch_cpu_observations"][1]["cpu_pct"],52)
            self.assertFalse(result["policy_present"])
            self.assertNotIn("secret",json.dumps(result))
            raw["reason"]="secret arbitrary error detail"
            raw["prelaunch_cpu_observations"][1]["cpu_pct"]=float("nan")
            target.write_text(json.dumps(raw))
            self.assertEqual(calibration_failure(root)["reason"],"unclassified")
            self.assertIsNone(calibration_failure(root)["prelaunch_cpu_observations"][1]["cpu_pct"])
            target.write_bytes(b"x"*16385)
            self.assertEqual(calibration_failure(root)["reason"],"missing_or_invalid_report")

    def test_reject_invalid(self):
        with self.assertRaises(ValueError): validate_pe_x64(b'not an executable')
        invalid=bytearray(self.fixture());struct.pack_into('<H',invalid,68,0x14c)
        with self.assertRaises(ValueError): validate_pe_x64(invalid)
        with self.assertRaises(ValueError): validate_pe_x64(self.fixture(3),2)
        with self.assertRaises(ValueError): validate_pe_x64(self.fixture(2),3)

if __name__=='__main__': unittest.main()
