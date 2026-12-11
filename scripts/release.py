#!/usr/bin/env python3
"""Composición y validación de las releases de Reins (spec 22).

Solo biblioteca estándar y sin red: no crea etiquetas, no publica ni instala nada. Lo usan los
jobs sin permisos de `.github/workflows/release.yml`; el job que publica no ejecuta este código
(repite sus comprobaciones esenciales en el propio workflow).

Subcomandos:

- ``check``: la versión de ``Cargo.toml``, ``tauri.conf.json`` y ``app/package.json`` coincide
  (y con la etiqueta, si se da) y la clave pública del actualizador no es el marcador.
- ``collect``: copia los artefactos de ``tauri build`` de un destino con nombres estables y
  comprueba que están todos (y sus firmas ``.sig``).
- ``assemble``: con los artefactos de todas las plataformas, compone ``latest.json``,
  ``RELEASE_NOTES.md`` (sección de la versión en ``CHANGELOG.md``), ``build-info.json`` y
  ``SHA256SUMS.txt``.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import shutil
import sys
import tarfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
STABLE = re.compile(r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\Z")
REPOSITORY = re.compile(r"[A-Za-z0-9][A-Za-z0-9-]*/[A-Za-z0-9][A-Za-z0-9._-]*\Z")
# Marcador de `plugins.updater.pubkey` hasta que se genere el par de claves (docs/DISTRIBUCION.md).
PUBKEY_PLACEHOLDER = "REINS_UPDATER_PUBKEY_PENDIENTE"
PRODUCT = "Reins"

# Destinos de la app: clave del manifiesto del actualizador y artefactos de cada uno.
# `required`: (patrón de origen en el directorio `bundle`, nombre estable con {v}, necesita .sig).
TARGETS: dict[str, dict] = {
    "aarch64-apple-darwin": {
        "platform": "darwin-aarch64",
        "updater": "Reins_{v}_aarch64.app.tar.gz",
        "files": [
            ("dmg/*.dmg", "Reins_{v}_aarch64.dmg", False),
            ("macos/*.app.tar.gz", "Reins_{v}_aarch64.app.tar.gz", True),
        ],
        "optional": [],
    },
    "x86_64-apple-darwin": {
        "platform": "darwin-x86_64",
        "updater": "Reins_{v}_x64.app.tar.gz",
        "files": [
            ("dmg/*.dmg", "Reins_{v}_x64.dmg", False),
            ("macos/*.app.tar.gz", "Reins_{v}_x64.app.tar.gz", True),
        ],
        "optional": [],
    },
    "x86_64-pc-windows-msvc": {
        "platform": "windows-x86_64",
        "updater": "Reins_{v}_x64-setup.exe",
        "files": [
            ("nsis/*-setup.exe", "Reins_{v}_x64-setup.exe", True),
            ("msi/*.msi", "Reins_{v}_x64_en-US.msi", False),
        ],
        # Si hay firma del MSI, quien instaló con MSI se actualiza con MSI.
        "optional": [("msi/*.msi.sig", "Reins_{v}_x64_en-US.msi.sig", "windows-x86_64-msi", "Reins_{v}_x64_en-US.msi")],
    },
    "x86_64-unknown-linux-gnu": {
        "platform": "linux-x86_64",
        "updater": "Reins_{v}_amd64.AppImage",
        "files": [
            ("appimage/*.AppImage", "Reins_{v}_amd64.AppImage", True),
            ("deb/*.deb", "Reins_{v}_amd64.deb", False),
        ],
        # Si el bundler firma el .deb, quien lo instaló se actualiza con .deb; si no, a mano.
        "optional": [("deb/*.deb.sig", "Reins_{v}_amd64.deb.sig", "linux-x86_64-deb", "Reins_{v}_amd64.deb")],
    },
}
# Binarios estáticos del CLI de Linux para WSL (spec 21): van sueltos en la release y dentro del
# instalador de Windows.
LINUX_CLI = ("reins-x86_64-linux", "reins-aarch64-linux")


class ReleaseError(Exception):
    """Fallo de validación: el mensaje explica qué falta o no cuadra."""


def validate_version(value: str) -> str:
    """Devuelve ``value`` si es una versión estable ``X.Y.Z`` (sin ``v`` ni ceros iniciales)."""
    if not STABLE.fullmatch(value):
        raise ReleaseError(f"Versión no válida: {value!r}. Usa X.Y.Z, sin v ni ceros iniciales.")
    return value


def validate_repository(value: str) -> str:
    """Devuelve ``value`` si tiene la forma ``OWNER/REPO`` (sin URL, ``.git`` ni credenciales)."""
    if not REPOSITORY.fullmatch(value) or value.endswith(".git"):
        raise ReleaseError("Repositorio no válido: usa OWNER/REPO, sin URL, .git ni credenciales.")
    return value


def project_versions(root: Path) -> dict[str, str]:
    """Versión declarada en cada manifiesto del proyecto."""
    cargo = (root / "Cargo.toml").read_text(encoding="utf-8")
    section = re.search(r"^\[workspace\.package\]\s*$(.*?)(?=^\[|\Z)", cargo, re.M | re.S)
    match = section and re.search(r'^version\s*=\s*"([^"]+)"', section.group(1), re.M)
    if not match:
        raise ReleaseError("Cargo.toml no declara [workspace.package] version.")
    tauri = json.loads((root / "app/src-tauri/tauri.conf.json").read_text(encoding="utf-8"))
    package = json.loads((root / "app/package.json").read_text(encoding="utf-8"))
    return {
        "Cargo.toml": match.group(1),
        "app/src-tauri/tauri.conf.json": str(tauri.get("version", "")),
        "app/package.json": str(package.get("version", "")),
    }


def check(root: Path, tag: str | None, require_pubkey: bool) -> tuple[str, list[str]]:
    """Comprueba versiones, etiqueta y clave pública. Devuelve la versión y los avisos."""
    versions = project_versions(root)
    distinct = set(versions.values())
    if len(distinct) != 1:
        detail = ", ".join(f"{k}={v}" for k, v in versions.items())
        raise ReleaseError(f"Las versiones no coinciden: {detail}.")
    version = validate_version(distinct.pop())
    if tag is not None and tag != f"v{version}":
        raise ReleaseError(f"La etiqueta {tag} no corresponde a la versión {version} (se esperaba v{version}).")
    tauri = json.loads((root / "app/src-tauri/tauri.conf.json").read_text(encoding="utf-8"))
    updater = tauri.get("plugins", {}).get("updater", {})
    warnings: list[str] = []
    pubkey = str(updater.get("pubkey", ""))
    if not pubkey or PUBKEY_PLACEHOLDER in pubkey:
        message = ("plugins.updater.pubkey sigue siendo el marcador: genera el par con "
                   "`tauri signer generate` (docs/DISTRIBUCION.md).")
        if require_pubkey:
            raise ReleaseError(message)
        warnings.append(message)
    endpoints = updater.get("endpoints", [])
    if not endpoints or not all(str(e).startswith("https://") for e in endpoints):
        raise ReleaseError("plugins.updater.endpoints debe tener al menos una URL https.")
    return version, warnings


def digest(path: Path) -> str:
    """SHA-256 en hexadecimal del archivo ``path``."""
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(block)
    return h.hexdigest()


def _single(bundle: Path, pattern: str) -> Path | None:
    """Único archivo de ``bundle`` que cumple ``pattern``; error si hay varios."""
    found = sorted(p for p in bundle.glob(pattern) if p.is_file() and not p.is_symlink())
    if len(found) > 1:
        raise ReleaseError(f"Hay varios artefactos para {pattern}: {', '.join(p.name for p in found)}.")
    return found[0] if found else None


def _copy_new(source: Path, destination: Path) -> None:
    """Copia sin sobrescribir nunca un archivo existente."""
    if destination.exists():
        raise ReleaseError(f"Ya existe {destination.name}: no se sobrescribe.")
    shutil.copyfile(source, destination)


def updater_only(pattern: str) -> bool:
    """El artefacto solo existe con ``createUpdaterArtifacts`` (el ``.app.tar.gz`` de macOS)."""
    return pattern.endswith(".app.tar.gz")


def check_app_bundle(bundle: Path) -> None:
    """Comprueba que el ``.app`` de macOS lleva el CLI junto al ejecutable."""
    apps = sorted(bundle.glob("macos/*.app"))
    if len(apps) != 1 or not (apps[0] / "Contents/MacOS/reins").is_file():
        raise ReleaseError("El .app no incluye Contents/MacOS/reins (bundle.externalBin).")


def check_sidecar(archive: Path) -> None:
    """Comprueba que el ``.app.tar.gz`` lleva el CLI junto al ejecutable (``Contents/MacOS/reins``)."""
    with tarfile.open(archive, "r:gz") as tar:
        names = tar.getnames()
    if not any(n.endswith(".app/Contents/MacOS/reins") for n in names):
        raise ReleaseError(f"{archive.name} no incluye Contents/MacOS/reins (bundle.externalBin).")


def collect(target: str, bundle: Path, version: str, output: Path, signed: bool) -> list[str]:
    """Copia los artefactos de ``target`` desde ``bundle`` a ``output`` con nombres estables.

    Con ``signed``, cada artefacto del actualizador debe tener su ``.sig``. Devuelve los nombres.
    """
    if target not in TARGETS:
        raise ReleaseError(f"Destino no soportado: {target}.")
    validate_version(version)
    spec = TARGETS[target]
    output.mkdir(parents=True, exist_ok=True)
    if target.endswith("apple-darwin"):
        check_app_bundle(bundle)
    copied: list[str] = []
    for pattern, name, needs_sig in spec["files"]:
        if updater_only(pattern) and not signed:
            continue
        name = name.format(v=version)
        source = _single(bundle, pattern)
        if source is None:
            raise ReleaseError(f"Falta el artefacto {pattern} en {bundle}.")
        if pattern.endswith(".app.tar.gz"):
            check_sidecar(source)
        _copy_new(source, output / name)
        copied.append(name)
        if needs_sig and signed:
            sig = source.with_name(source.name + ".sig")
            if not sig.is_file():
                raise ReleaseError(f"Falta la firma {sig.name}: ¿TAURI_SIGNING_PRIVATE_KEY?")
            _copy_new(sig, output / f"{name}.sig")
            copied.append(f"{name}.sig")
    if signed:
        for pattern, name, _key, _url in spec["optional"]:
            source = _single(bundle, pattern)
            if source is not None:
                _copy_new(source, output / name.format(v=version))
                copied.append(name.format(v=version))
    return copied


def release_notes(changelog: str, version: str) -> str:
    """Sección ``## {version}`` del CHANGELOG (sin el título), o error si falta o está vacía."""
    lines = changelog.splitlines()
    heading = re.compile(rf"^## {re.escape(version)}(?:\s|$)")
    start = next((i for i, line in enumerate(lines) if heading.match(line)), None)
    if start is None:
        raise ReleaseError(f"CHANGELOG.md no tiene la sección «## {version}».")
    end = next((i for i in range(start + 1, len(lines)) if lines[i].startswith("## ")), len(lines))
    body = "\n".join(lines[start + 1:end]).strip()
    if not body:
        raise ReleaseError(f"La sección «## {version}» del CHANGELOG está vacía.")
    return body


def download_url(repository: str, version: str, name: str) -> str:
    """URL pública de un archivo de la release ``v{version}``."""
    return f"https://github.com/{repository}/releases/download/v{version}/{name}"


def manifest(directory: Path, version: str, notes: str, pub_date: str, repository: str) -> dict:
    """Manifiesto ``latest.json`` del actualizador de Tauri 2 (formato estático)."""
    platforms: dict[str, dict[str, str]] = {}

    def add(key: str, artifact: str) -> None:
        sig = directory / f"{artifact}.sig"
        if not (directory / artifact).is_file() or not sig.is_file():
            raise ReleaseError(f"Falta {artifact} o su firma para {key}.")
        signature = sig.read_text(encoding="utf-8").strip()
        if not signature:
            raise ReleaseError(f"La firma {sig.name} está vacía.")
        platforms[key] = {"signature": signature, "url": download_url(repository, version, artifact)}

    for spec in TARGETS.values():
        add(spec["platform"], spec["updater"].format(v=version))
        for _pattern, sig_name, key, artifact in spec["optional"]:
            if (directory / sig_name.format(v=version)).is_file():
                add(key, artifact.format(v=version))
    if not re.fullmatch(r"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:Z|[+-]\d{2}:\d{2})", pub_date):
        raise ReleaseError(f"Fecha RFC 3339 no válida: {pub_date!r}.")
    return {"version": version, "notes": notes, "pub_date": pub_date, "platforms": platforms}


def write_checksums(directory: Path) -> None:
    """Escribe ``SHA256SUMS.txt`` con todos los archivos de ``directory`` (orden estable)."""
    items = sorted(p for p in directory.iterdir() if p.is_file() and p.name != "SHA256SUMS.txt")
    text = "".join(f"{digest(p)}  {p.name}\n" for p in items)
    (directory / "SHA256SUMS.txt").write_text(text, encoding="utf-8")


def expected_files(version: str, signed: bool) -> set[str]:
    """Archivos que debe tener una release completa (sin los opcionales)."""
    names = set(LINUX_CLI)
    for spec in TARGETS.values():
        for pattern, name, needs_sig in spec["files"]:
            if updater_only(pattern) and not signed:
                continue
            names.add(name.format(v=version))
            if needs_sig and signed:
                names.add(f"{name.format(v=version)}.sig")
    return names


def assemble(directory: Path, version: str, repository: str, changelog: Path, commit: str,
             pub_date: str, signed: bool) -> None:
    """Compone los metadatos de la release en ``directory`` (con todos los artefactos ya dentro)."""
    validate_version(version)
    validate_repository(repository)
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise ReleaseError("El commit debe ser un SHA completo de 40 caracteres.")
    present = {p.name for p in directory.iterdir() if p.is_file()}
    missing = sorted(expected_files(version, signed) - present)
    if missing:
        raise ReleaseError(f"Faltan artefactos: {', '.join(missing)}.")
    for generated in ("latest.json", "RELEASE_NOTES.md", "build-info.json", "SHA256SUMS.txt"):
        if generated in present:
            raise ReleaseError(f"{generated} ya existe: no se sobrescribe.")
    for symlink in (p for p in directory.iterdir() if p.is_symlink()):
        raise ReleaseError(f"No se publican enlaces: {symlink.name}.")
    notes = release_notes(changelog.read_text(encoding="utf-8"), version)
    (directory / "RELEASE_NOTES.md").write_text(f"# {PRODUCT} {version}\n\n{notes}\n", encoding="utf-8")
    if signed:
        data = manifest(directory, version, notes, pub_date, repository)
        (directory / "latest.json").write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    info = {
        "version": version,
        "commit": commit,
        "repository": repository,
        "signed": signed,
        "targets": sorted(TARGETS),
        "linux_cli": list(LINUX_CLI),
    }
    (directory / "build-info.json").write_text(json.dumps(info, indent=2) + "\n", encoding="utf-8")
    write_checksums(directory)


def main(argv: list[str] | None = None) -> int:
    """Punto de entrada del CLI; devuelve el código de salida."""
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)

    p_check = sub.add_parser("check", help="Versiones, etiqueta y clave pública")
    p_check.add_argument("--tag", help="Etiqueta vX.Y.Z que se publica")
    p_check.add_argument("--require-pubkey", action="store_true", help="Falla si la clave pública es el marcador")
    p_check.add_argument("--root", type=Path, default=ROOT)

    p_collect = sub.add_parser("collect", help="Artefactos de un destino con nombres estables")
    p_collect.add_argument("--target", required=True, choices=sorted(TARGETS))
    p_collect.add_argument("--bundle", type=Path, required=True, help="Directorio bundle de tauri build")
    p_collect.add_argument("--version", required=True)
    p_collect.add_argument("--output", type=Path, required=True)
    p_collect.add_argument("--unsigned", action="store_true", help="Sin firmas del actualizador (solo validación)")

    p_assemble = sub.add_parser("assemble", help="latest.json, notas, build-info y SHA256SUMS")
    p_assemble.add_argument("--dir", type=Path, required=True)
    p_assemble.add_argument("--version", required=True)
    p_assemble.add_argument("--repository", required=True)
    p_assemble.add_argument("--changelog", type=Path, default=ROOT / "CHANGELOG.md")
    p_assemble.add_argument("--commit", required=True)
    p_assemble.add_argument("--pub-date", required=True, help="Fecha RFC 3339 de la publicación")
    p_assemble.add_argument("--unsigned", action="store_true")

    args = parser.parse_args(argv)
    try:
        if args.command == "check":
            version, warnings = check(args.root, args.tag, args.require_pubkey)
            for warning in warnings:
                print(f"aviso: {warning}", file=sys.stderr)
            print(version)
        elif args.command == "collect":
            for name in collect(args.target, args.bundle, args.version, args.output, not args.unsigned):
                print(name)
        else:
            assemble(args.dir, args.version, args.repository, args.changelog, args.commit,
                     args.pub_date, not args.unsigned)
            print(f"Release compuesta en {args.dir}")
    except (ReleaseError, OSError, ValueError, tarfile.TarError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
