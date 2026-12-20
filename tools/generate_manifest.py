#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
CobbleMMO Network — Generador de manifests inteligente
======================================================
Escanea un perfil de Modrinth App, consulta la API de Modrinth por SHA-1 para
enlazar los mods de terceros directo al CDN oficial de Modrinth (sin gastar
almacenamiento de GitHub Releases), separa los dos jars cliente propios
(`cobblemmo-client` y `cobblemmo-ruleta-client`) a `client_mods.json`, y genera
el script `upload_extras.ps1` solo para los pocos jars que no están en Modrinth.

Uso:
  python tools/generate_manifest.py
  python tools/generate_manifest.py --profile "C:/ruta/al/perfil" --version 1.1.1
"""

import argparse
import hashlib
import json
import os
import sys
import urllib.request
from datetime import datetime, timezone
from pathlib import Path

if sys.stdout.encoding and sys.stdout.encoding.lower() != "utf-8":
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    except AttributeError:
        pass

GITHUB_OWNER = "DropsIZI"
MODPACK_REPO = "cobblemmo-modpack"
EXTRAS_TAG = "modpack-extras"
CLIENT_TAG = "client-latest"

DEFAULT_PROFILE = (
    Path(os.environ.get("APPDATA", Path.home()))
    / "ModrinthApp"
    / "profiles"
    / "CobbleMMO 1.1.1"
)

# Slots gestionados automáticamente por GitHub Actions de cada repo de mod
AUTO_CLIENT_SLOTS = {
    "cobblemmo-client": "cobblemmo-client-",
    "cobblemmo-ruleta-client": "cobblemmo-ruleta-client-",
}

# Excluir SIEMPRE cualquier jar del lado servidor si alguna vez aparece por error
SERVER_JAR_MARKERS = ("-server", "ruleta-server")


def file_hashes(path: Path) -> tuple[str, str]:
    s1 = hashlib.sha1()
    s256 = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            s1.update(chunk)
            s256.update(chunk)
    return s1.hexdigest(), s256.hexdigest()


def lookup_modrinth_sha1(hashes: list[str]) -> dict[str, dict]:
    if not hashes:
        return {}
    found: dict[str, dict] = {}
    # Batch in chunks of 100
    for i in range(0, len(hashes), 100):
        chunk = hashes[i : i + 100]
        req = urllib.request.Request(
            "https://api.modrinth.com/v2/version_files",
            data=json.dumps({"hashes": chunk, "algorithm": "sha1"}).encode("utf-8"),
            headers={
                "Content-Type": "application/json",
                "User-Agent": "CobbleMMO-Launcher-ManifestGen/2.0",
            },
        )
        with urllib.request.urlopen(req, timeout=30) as resp:
            batch = json.loads(resp.read().decode("utf-8"))
            found.update(batch)
    return found


def detect_client_slot(filename: str) -> str | None:
    lower = filename.lower()
    for slot, prefix in AUTO_CLIENT_SLOTS.items():
        if lower.startswith(prefix) and lower.endswith(".jar"):
            return slot
    return None


def release_url(tag: str, filename: str) -> str:
    return f"https://github.com/{GITHUB_OWNER}/{MODPACK_REPO}/releases/download/{tag}/{filename}"


def fmt_bytes(b: int) -> str:
    val = float(b)
    for unit in ("B", "KB", "MB", "GB"):
        if val < 1024.0:
            return f"{val:.1f} {unit}" if unit != "B" else f"{int(val)} B"
        val /= 1024.0
    return f"{val:.1f} GB"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--profile", type=Path, default=DEFAULT_PROFILE)
    parser.add_argument("--version", default="1.1.1")
    parser.add_argument("--config-version", type=int, default=1)
    parser.add_argument("--mc-version", default="1.21.1")
    parser.add_argument("--fabric-loader", default="0.20.1")
    parser.add_argument("--server-host", default="")
    parser.add_argument("--server-port", type=int, default=25565)
    parser.add_argument(
        "--out-dir",
        type=Path,
        default=Path(__file__).resolve().parent.parent
        / "distribution-templates"
        / "modpack-manifests",
    )
    args = parser.parse_args()

    profile: Path = args.profile
    if not profile.exists():
        print(f"ERROR: No se encontró el perfil: {profile}")
        sys.exit(1)

    print(f"Escaneando perfil: {profile}")
    now_iso = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

    # Gather mods + resourcepacks
    candidates: list[tuple[Path, str]] = []
    mods_dir = profile / "mods"
    if mods_dir.is_dir():
        for p in sorted(mods_dir.glob("*.jar")):
            lower = p.name.lower()
            if any(m in lower for m in SERVER_JAR_MARKERS):
                print(f"  [OMITIDO - SERVER] {p.name}")
                continue
            candidates.append((p, f"mods/{p.name}"))

    rp_dir = profile / "resourcepacks"
    if rp_dir.is_dir():
        for p in sorted(rp_dir.glob("*.zip")):
            candidates.append((p, f"resourcepacks/{p.name}"))

    # Hash all candidates
    print(f"Calculando SHA-1 / SHA-256 de {len(candidates)} archivos...")
    records = []
    non_client_sha1 = []
    for fp, rel in candidates:
        s1, s256 = file_hashes(fp)
        size = fp.stat().st_size
        slot = detect_client_slot(fp.name) if rel.startswith("mods/") else None
        records.append(
            {"path": fp, "rel": rel, "sha1": s1, "sha256": s256, "size": size, "slot": slot}
        )
        if not slot:
            non_client_sha1.append(s1)

    print("Consultando Modrinth CDN por SHA-1...")
    modrinth_map = lookup_modrinth_sha1(non_client_sha1)

    base_files = []
    client_mods = []
    extras_to_upload = []
    modrinth_count = 0

    for rec in records:
        fp: Path = rec["path"]
        if rec["slot"]:
            entry = {
                "id": rec["slot"],
                "path": rec["rel"],
                "url": release_url(CLIENT_TAG, fp.name),
                "sha256": rec["sha256"],
                "size": rec["size"],
                "source": "client",
                "version": args.version,
                "updated_at": now_iso,
            }
            client_mods.append(entry)
            continue

        mr = modrinth_map.get(rec["sha1"])
        if mr:
            # Find matching file by sha1 or primary
            mr_file = next(
                (f for f in mr.get("files", []) if f.get("hashes", {}).get("sha1") == rec["sha1"]),
                mr.get("files", [{}])[0],
            )
            url = mr_file.get("url", "")
            if url:
                base_files.append(
                    {
                        "path": rec["rel"],
                        "url": url,
                        "sha256": rec["sha256"],
                        "size": rec["size"],
                        "source": "modrinth",
                    }
                )
                modrinth_count += 1
                continue

        # Fallback: host in GitHub Releases `modpack-extras`
        asset_name = fp.name.replace(" ", ".")
        base_files.append(
            {
                "path": rec["rel"],
                "url": release_url(EXTRAS_TAG, asset_name),
                "sha256": rec["sha256"],
                "size": rec["size"],
                "source": "release",
            }
        )
        extras_to_upload.append((fp, asset_name))

    args.out_dir.mkdir(parents=True, exist_ok=True)
    legacy_manifest = {
        "version": args.version,
        "config_version": args.config_version,
        "name": "CobbleMMO Legacy",
        "minecraft_version": args.mc_version,
        "fabric_loader": args.fabric_loader,
        "server_host": args.server_host,
        "server_port": args.server_port,
        "updated_at": now_iso,
        "files": base_files,
    }
    client_manifest = {
        "updated_at": now_iso,
        "mods": client_mods,
    }

    legacy_path = args.out_dir / "legacy.json"
    client_path = args.out_dir / "client_mods.json"
    legacy_path.write_text(
        json.dumps(legacy_manifest, indent=2, ensure_ascii=False), encoding="utf-8"
    )
    client_path.write_text(
        json.dumps(client_manifest, indent=2, ensure_ascii=False), encoding="utf-8"
    )

    # Generate upload script for extras + initial client jars
    ps_lines = [
        "# Sube los mods no-Modrinth y los 2 jars cliente iniciales a GitHub Releases.",
        "# Requisito: gh auth login",
        f'$REPO = "{GITHUB_OWNER}/{MODPACK_REPO}"',
        "",
        f'gh release create "{EXTRAS_TAG}" --title "Modpack Extras" --notes "Mods y recursos no disponibles en Modrinth CDN" --repo $REPO 2>$null',
        f'gh release create "{CLIENT_TAG}" --title "Client Mods (Latest)" --notes "Jars cliente auto-actualizados por GitHub Actions" --repo $REPO 2>$null',
        "",
        f'Write-Host "Subiendo {len(extras_to_upload)} archivo(s) a {EXTRAS_TAG}..."',
    ]
    for fp, asset_name in extras_to_upload:
        ps_lines.append(
            f'gh release upload "{EXTRAS_TAG}" "{fp}" --clobber --repo $REPO'
        )
    ps_lines.append("")
    ps_lines.append(f'Write-Host "Subiendo {len(client_mods)} jar(s) cliente a {CLIENT_TAG}..."')
    for rec in records:
        if rec["slot"]:
            ps_lines.append(
                f'gh release upload "{CLIENT_TAG}" "{rec["path"]}" --clobber --repo $REPO'
            )
    ps_lines.append('Write-Host "Listo!"')

    upload_script = args.out_dir / "upload_extras.ps1"
    upload_script.write_text("\r\n".join(ps_lines) + "\r\n", encoding="utf-8")

    total_bytes = sum(r["size"] for r in records)
    print()
    print(f"[OK] Total archivos       : {len(records)} ({fmt_bytes(total_bytes)})")
    print(f"[OK] Directo Modrinth CDN : {modrinth_count}")
    print(f"[OK] Release extras       : {len(extras_to_upload)}")
    print(f"[OK] Client auto-update   : {len(client_mods)}")
    print(f"[OK] legacy.json          : {legacy_path}")
    print(f"[OK] client_mods.json     : {client_path}")
    print(f"[OK] upload_extras.ps1    : {upload_script}")


if __name__ == "__main__":
    main()
