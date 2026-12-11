"""Pruebas de scripts/release.py con directorios temporales (sin red ni herramientas externas).

Ejecutar: python3 -m unittest discover -s scripts/tests
"""
from __future__ import annotations

import io
import json
import sys
import tarfile
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import release  # noqa: E402

V = "0.7.0"
REPO = "jehicoob/reins"
COMMIT = "a" * 40
CHANGELOG = """# Cambios

## Sin publicar

- Pendiente.

## 0.7.0 — 2026-12-10

### Novedades

- Actualizaciones desde la app.

## 0.6.0 — 2026-11-29

- Anterior.
"""


def project(root: Path, cargo: str = V, tauri: str = V, package: str = V, pubkey: str = "RWQkey") -> Path:
    """Proyecto mínimo con los tres manifiestos."""
    (root / "app/src-tauri").mkdir(parents=True)
    (root / "Cargo.toml").write_text(
        f'[workspace]\nmembers = []\n\n[workspace.package]\nversion = "{cargo}"\nedition = "2024"\n\n[workspace.lints.rust]\n',
        encoding="utf-8")
    conf = {"version": tauri, "plugins": {"updater": {"pubkey": pubkey, "endpoints": ["https://example.org/latest.json"]}}}
    (root / "app/src-tauri/tauri.conf.json").write_text(json.dumps(conf), encoding="utf-8")
    (root / "app/package.json").write_text(json.dumps({"version": package}), encoding="utf-8")
    return root


def app_tarball(path: Path, sidecar: bool = True) -> None:
    """``.app.tar.gz`` falso, con o sin el CLI en Contents/MacOS."""
    with tarfile.open(path, "w:gz") as tar:
        members = ["Reins.app/Contents/MacOS/reins-app"] + (["Reins.app/Contents/MacOS/reins"] if sidecar else [])
        for name in members:
            data = b"bin"
            info = tarfile.TarInfo(name)
            info.size = len(data)
            tar.addfile(info, io.BytesIO(data))


def bundle_for(root: Path, target: str, signed: bool = True) -> Path:
    """Directorio ``bundle`` como el que deja ``tauri build`` para ``target``."""
    b = root / target / "bundle"

    def put(rel: str, data: bytes = b"x", sig: bool = False) -> None:
        f = b / rel
        f.parent.mkdir(parents=True, exist_ok=True)
        f.write_bytes(data)
        if sig and signed:
            f.with_name(f.name + ".sig").write_text(f"sig-{f.name}\n", encoding="utf-8")

    if target.endswith("apple-darwin"):
        arch = "aarch64" if target.startswith("aarch64") else "x64"
        put(f"dmg/Reins_{V}_{arch}.dmg")
        (b / "macos/Reins.app/Contents/MacOS").mkdir(parents=True)
        (b / "macos/Reins.app/Contents/MacOS/reins").write_bytes(b"cli")
        if signed:
            app_tarball(b / "macos/Reins.app.tar.gz")
            (b / "macos/Reins.app.tar.gz.sig").write_text("sig-mac\n", encoding="utf-8")
    elif target.endswith("windows-msvc"):
        put(f"nsis/Reins_{V}_x64-setup.exe", sig=True)
        put(f"msi/Reins_{V}_x64_en-US.msi", sig=True)
    else:
        put(f"appimage/Reins_{V}_amd64.AppImage", sig=True)
        put(f"deb/Reins_{V}_amd64.deb")
    return b


def full_release(root: Path, signed: bool = True) -> Path:
    """Directorio con los artefactos de todas las plataformas y los CLI de Linux."""
    out = root / "release"
    for target in release.TARGETS:
        release.collect(target, bundle_for(root, target, signed), V, out, signed)
    for name in release.LINUX_CLI:
        (out / name).write_bytes(b"elf")
    return out


class VersionTests(unittest.TestCase):
    def test_validate_version_and_repository(self) -> None:
        self.assertEqual(release.validate_version("1.20.3"), "1.20.3")
        for bad in ("v1.0.0", "01.0.0", "1.0", "1.0.0-rc1"):
            with self.assertRaises(release.ReleaseError):
                release.validate_version(bad)
        self.assertEqual(release.validate_repository(REPO), REPO)
        for bad in ("https://github.com/a/b", "a/b.git", "a", "a/b/c"):
            with self.assertRaises(release.ReleaseError):
                release.validate_repository(bad)

    def test_check_accepts_matching_versions_and_tag(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = project(Path(tmp))
            self.assertEqual(release.check(root, f"v{V}", True), (V, []))
            self.assertEqual(release.check(root, None, False), (V, []))

    def test_check_rejects_mismatches(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = project(Path(tmp), tauri="0.6.0")
            with self.assertRaisesRegex(release.ReleaseError, "no coinciden"):
                release.check(root, None, False)
        with tempfile.TemporaryDirectory() as tmp:
            root = project(Path(tmp))
            with self.assertRaisesRegex(release.ReleaseError, "no corresponde"):
                release.check(root, "v0.6.0", False)

    def test_check_placeholder_pubkey_warns_or_fails(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = project(Path(tmp), pubkey=release.PUBKEY_PLACEHOLDER)
            version, warnings = release.check(root, None, False)
            self.assertEqual(version, V)
            self.assertIn("marcador", warnings[0])
            with self.assertRaisesRegex(release.ReleaseError, "marcador"):
                release.check(root, f"v{V}", True)

    def test_check_requires_https_endpoints(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = project(Path(tmp))
            conf_path = root / "app/src-tauri/tauri.conf.json"
            conf = json.loads(conf_path.read_text())
            conf["plugins"]["updater"]["endpoints"] = ["http://example.org/latest.json"]
            conf_path.write_text(json.dumps(conf))
            with self.assertRaisesRegex(release.ReleaseError, "https"):
                release.check(root, None, False)

    def test_check_requires_workspace_version(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = project(Path(tmp))
            (root / "Cargo.toml").write_text('[package]\nversion = "0.7.0"\n')
            with self.assertRaisesRegex(release.ReleaseError, "workspace.package"):
                release.check(root, None, False)

    def test_repository_check_passes(self) -> None:
        version, _ = release.check(release.ROOT, None, False)
        self.assertRegex(version, release.STABLE)


class CollectTests(unittest.TestCase):
    def test_collects_every_target_with_stable_names(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            out = root / "out"
            names = release.collect("aarch64-apple-darwin", bundle_for(root, "aarch64-apple-darwin"), V, out, True)
            self.assertEqual(names, [f"Reins_{V}_aarch64.dmg", f"Reins_{V}_aarch64.app.tar.gz", f"Reins_{V}_aarch64.app.tar.gz.sig"])
            names = release.collect("x86_64-pc-windows-msvc", bundle_for(root, "x86_64-pc-windows-msvc"), V, out, True)
            self.assertIn(f"Reins_{V}_x64-setup.exe.sig", names)
            self.assertIn(f"Reins_{V}_x64_en-US.msi.sig", names, "la firma del MSI es opcional pero se copia")
            names = release.collect("x86_64-unknown-linux-gnu", bundle_for(root, "x86_64-unknown-linux-gnu"), V, out, True)
            self.assertEqual(names, [f"Reins_{V}_amd64.AppImage", f"Reins_{V}_amd64.AppImage.sig", f"Reins_{V}_amd64.deb"])

    def test_unsigned_builds_skip_updater_only_artifacts(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            names = release.collect("x86_64-apple-darwin", bundle_for(root, "x86_64-apple-darwin", signed=False), V, root / "out", False)
            self.assertEqual(names, [f"Reins_{V}_x64.dmg"])

    def test_missing_signature_or_artifact_fails(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            bundle = bundle_for(root, "x86_64-unknown-linux-gnu")
            next(bundle.glob("appimage/*.sig")).unlink()
            with self.assertRaisesRegex(release.ReleaseError, "Falta la firma"):
                release.collect("x86_64-unknown-linux-gnu", bundle, V, root / "out", True)
            next(bundle.glob("deb/*.deb")).unlink()
            with self.assertRaisesRegex(release.ReleaseError, "Falta el artefacto"):
                release.collect("x86_64-unknown-linux-gnu", bundle, V, root / "out2", False)
            with self.assertRaisesRegex(release.ReleaseError, "no soportado"):
                release.collect("riscv64gc-unknown-linux-gnu", bundle, V, root / "out3", False)

    def test_mac_bundle_must_carry_the_cli(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            bundle = bundle_for(root, "aarch64-apple-darwin")
            (bundle / "macos/Reins.app/Contents/MacOS/reins").unlink()
            with self.assertRaisesRegex(release.ReleaseError, "Contents/MacOS/reins"):
                release.collect("aarch64-apple-darwin", bundle, V, root / "out", True)
            (bundle / "macos/Reins.app/Contents/MacOS/reins").write_bytes(b"cli")
            app_tarball(bundle / "macos/Reins.app.tar.gz", sidecar=False)
            with self.assertRaisesRegex(release.ReleaseError, "no incluye"):
                release.collect("aarch64-apple-darwin", bundle, V, root / "out", True)

    def test_never_overwrites_and_rejects_ambiguous_artifacts(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            bundle = bundle_for(root, "x86_64-unknown-linux-gnu")
            out = root / "out"
            release.collect("x86_64-unknown-linux-gnu", bundle, V, out, True)
            with self.assertRaisesRegex(release.ReleaseError, "no se sobrescribe"):
                release.collect("x86_64-unknown-linux-gnu", bundle, V, out, True)
            (bundle / "deb/otro.deb").write_bytes(b"x")
            with self.assertRaisesRegex(release.ReleaseError, "varios"):
                release.collect("x86_64-unknown-linux-gnu", bundle, V, root / "o2", True)


class AssembleTests(unittest.TestCase):
    def test_release_notes_take_the_version_section(self) -> None:
        self.assertEqual(release.release_notes(CHANGELOG, V), "### Novedades\n\n- Actualizaciones desde la app.")
        self.assertEqual(release.release_notes(CHANGELOG, "0.6.0"), "- Anterior.")
        with self.assertRaisesRegex(release.ReleaseError, "no tiene"):
            release.release_notes(CHANGELOG, "0.8.0")
        with self.assertRaisesRegex(release.ReleaseError, "vacía"):
            release.release_notes("## 0.9.0\n\n## 0.8.0\n- x\n", "0.9.0")
        # 0.7.0 no confunde 0.7.01 ni 0.7.0-algo.
        self.assertEqual(release.release_notes("## 0.7.01\n- no\n## 0.7.0\n- sí\n", V), "- sí")

    def test_assemble_composes_the_manifest_and_checksums(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            out = full_release(root)
            changelog = root / "CHANGELOG.md"
            changelog.write_text(CHANGELOG, encoding="utf-8")
            release.assemble(out, V, REPO, changelog, COMMIT, "2026-12-10T09:30:00Z", True)
            latest = json.loads((out / "latest.json").read_text(encoding="utf-8"))
            self.assertEqual(latest["version"], V)
            self.assertEqual(latest["pub_date"], "2026-12-10T09:30:00Z")
            self.assertIn("Actualizaciones desde la app", latest["notes"])
            self.assertEqual(
                set(latest["platforms"]),
                {"darwin-aarch64", "darwin-x86_64", "windows-x86_64", "linux-x86_64", "windows-x86_64-msi"},
            )
            win = latest["platforms"]["windows-x86_64"]
            self.assertEqual(win["url"], f"https://github.com/{REPO}/releases/download/v{V}/Reins_{V}_x64-setup.exe")
            self.assertEqual(win["signature"], f"sig-Reins_{V}_x64-setup.exe")
            self.assertEqual(latest["platforms"]["darwin-aarch64"]["signature"], "sig-mac")
            self.assertTrue((out / "RELEASE_NOTES.md").read_text().startswith(f"# Reins {V}\n"))
            info = json.loads((out / "build-info.json").read_text())
            self.assertEqual((info["version"], info["commit"], info["signed"]), (V, COMMIT, True))
            sums = (out / "SHA256SUMS.txt").read_text().splitlines()
            listed = {line.split("  ", 1)[1] for line in sums}
            self.assertEqual(listed, {p.name for p in out.iterdir()} - {"SHA256SUMS.txt"})
            first = sums[0].split("  ")
            self.assertEqual(first[0], release.digest(out / first[1]))
            # Nunca se recompone encima.
            with self.assertRaisesRegex(release.ReleaseError, "no se sobrescribe"):
                release.assemble(out, V, REPO, changelog, COMMIT, "2026-12-10T09:30:00Z", True)

    def test_unsigned_release_has_no_manifest(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            out = full_release(root, signed=False)
            changelog = root / "CHANGELOG.md"
            changelog.write_text(CHANGELOG, encoding="utf-8")
            release.assemble(out, V, REPO, changelog, COMMIT, "2026-12-10T09:30:00Z", False)
            self.assertFalse((out / "latest.json").exists())
            self.assertFalse(json.loads((out / "build-info.json").read_text())["signed"])

    def test_assemble_rejects_incomplete_or_invalid_input(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            out = full_release(root)
            changelog = root / "CHANGELOG.md"
            changelog.write_text(CHANGELOG, encoding="utf-8")
            with self.assertRaisesRegex(release.ReleaseError, "SHA completo"):
                release.assemble(out, V, REPO, changelog, "abc", "2026-12-10T09:30:00Z", True)
            with self.assertRaisesRegex(release.ReleaseError, "RFC 3339"):
                release.assemble(out, V, REPO, changelog, COMMIT, "10/12/2026", True)
            (out / "latest.json").unlink(missing_ok=True)
            (out / "RELEASE_NOTES.md").unlink(missing_ok=True)
            (out / "reins-aarch64-linux").unlink()
            with self.assertRaisesRegex(release.ReleaseError, "reins-aarch64-linux"):
                release.assemble(out, V, REPO, changelog, COMMIT, "2026-12-10T09:30:00Z", True)
            (out / "reins-aarch64-linux").write_bytes(b"elf")
            (out / f"Reins_{V}_amd64.AppImage.sig").write_text("  \n")
            with self.assertRaisesRegex(release.ReleaseError, "vacía"):
                release.assemble(out, V, REPO, changelog, COMMIT, "2026-12-10T09:30:00Z", True)

    def test_assemble_rejects_symlinks(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            out = full_release(root)
            (out / "extra").symlink_to(out / "reins-x86_64-linux")
            changelog = root / "CHANGELOG.md"
            changelog.write_text(CHANGELOG, encoding="utf-8")
            with self.assertRaisesRegex(release.ReleaseError, "enlaces"):
                release.assemble(out, V, REPO, changelog, COMMIT, "2026-12-10T09:30:00Z", True)


class CliTests(unittest.TestCase):
    def run_cli(self, *argv: str) -> tuple[int, str, str]:
        out, err = io.StringIO(), io.StringIO()
        with redirect_stdout(out), redirect_stderr(err):
            code = release.main(list(argv))
        return code, out.getvalue(), err.getvalue()

    def test_cli_runs_each_step(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = project(Path(tmp), pubkey=release.PUBKEY_PLACEHOLDER)
            code, out, err = self.run_cli("check", "--root", str(root))
            self.assertEqual((code, out.strip()), (0, V))
            self.assertIn("aviso", err)
            code, _, err = self.run_cli("check", "--root", str(root), "--tag", f"v{V}", "--require-pubkey")
            self.assertEqual(code, 1)
            self.assertIn("error:", err)

            bundle = bundle_for(root, "x86_64-unknown-linux-gnu")
            code, out, _ = self.run_cli("collect", "--target", "x86_64-unknown-linux-gnu", "--bundle", str(bundle),
                                        "--version", V, "--output", str(root / "rel"))
            self.assertEqual(code, 0)
            self.assertIn(f"Reins_{V}_amd64.AppImage.sig", out)

            out_dir = full_release(root / "full")
            changelog = root / "CHANGELOG.md"
            changelog.write_text(CHANGELOG, encoding="utf-8")
            code, out, _ = self.run_cli("assemble", "--dir", str(out_dir), "--version", V, "--repository", REPO,
                                        "--changelog", str(changelog), "--commit", COMMIT, "--pub-date", "2026-12-10T09:30:00Z")
            self.assertEqual(code, 0)
            self.assertTrue((out_dir / "latest.json").is_file())


if __name__ == "__main__":
    unittest.main()
