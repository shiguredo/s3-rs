import argparse
import re
import subprocess


# 4 クレートは常に同じバージョンで同時にリリースする
CRATE_MANIFESTS: list[str] = [
    "s3/Cargo.toml",
    "s3-crc/Cargo.toml",
    "s3tables/Cargo.toml",
    "tokio-s3/Cargo.toml",
]

# バージョンの基準にする Cargo.toml
#
# 4 クレートは [workspace.package] のバージョンを継承しているため、
# ルートの Cargo.toml を基準にする。
VERSION_SOURCE_MANIFEST: str = "Cargo.toml"

# ワークスペースの依存でバージョンを固定している Cargo.toml
WORKSPACE_MANIFEST: str = "Cargo.toml"

# バージョンを更新したあとに lockfile を同期する workspace とクレート
#
# ルートと fuzz は別々の workspace で lockfile も別にある。
# fuzz は shiguredo_s3 と shiguredo_s3_crc に依存するため、両方を更新する。
WORKSPACE_LOCKFILES: list[tuple[str, list[str]]] = [
    (
        "Cargo.toml",
        [
            "shiguredo_s3",
            "shiguredo_s3_crc",
            "shiguredo_s3tables",
            "shiguredo_tokio_s3",
        ],
    ),
    ("fuzz/Cargo.toml", ["shiguredo_s3", "shiguredo_s3_crc"]),
]

# lockfile のパス
LOCKFILE_PATHS: list[str] = [
    "Cargo.lock",
    "fuzz/Cargo.lock",
]

# バージョン更新のコミットに含めるファイル (lockfile は cargo update で更新される)
COMMIT_PATHS: list[str] = [WORKSPACE_MANIFEST, *LOCKFILE_PATHS]


# バージョン文字列を受け取り、次の canary バージョンを返す純粋関数。
def next_canary_version(version: str) -> str:
    """次の canary バージョンを返す。

    >>> next_canary_version("2026.1.0-canary.3")
    '2026.1.0-canary.4'
    >>> next_canary_version("2026.1.0-canary.99")
    '2026.1.0-canary.100'
    >>> next_canary_version("2026.0.0")
    '2026.1.0-canary.0'
    >>> next_canary_version("2026.1.0")
    '2026.2.0-canary.0'
    >>> next_canary_version("abc")
    Traceback (most recent call last):
        ...
    ValueError: Invalid version format: abc
    """
    # -canary.N が含まれる場合は N をインクリメントする
    canary_match = re.fullmatch(r"(\d+\.\d+\.\d+-canary\.)(\d+)", version)
    if canary_match:
        return f"{canary_match.group(1)}{int(canary_match.group(2)) + 1}"

    # -canary.X がない場合は次のマイナーバージョンの canary にする
    plain_match = re.fullmatch(r"(\d+)\.(\d+)\.(\d+)", version)
    if plain_match:
        return f"{plain_match.group(1)}.{int(plain_match.group(2)) + 1}.0-canary.0"

    raise ValueError(f"Invalid version format: {version}")


# バージョン文字列を受け取り、正式リリースのバージョンを返す純粋関数。
def release_version(version: str) -> str:
    """canary バージョンから正式リリースのバージョンを返す。

    >>> release_version("2026.1.0-canary.3")
    '2026.1.0'
    >>> release_version("2026.1.0")
    Traceback (most recent call last):
        ...
    ValueError: Not a canary version: 2026.1.0
    """
    canary_match = re.fullmatch(r"(\d+\.\d+\.\d+)-canary\.\d+", version)
    if not canary_match:
        raise ValueError(f"Not a canary version: {version}")

    return canary_match.group(1)


# 指定したセクションとその前後を分離する純粋関数。
def split_section(content: str, header: str) -> tuple[str, str, str]:
    """Cargo.toml 全体から指定したセクションと前後を分離する。

    >>> split_section(
    ...     '[workspace.package]\\nversion = "1.0.0"\\n\\n[workspace.dependencies]',
    ...     "[workspace.package]",
    ... )
    ('[workspace.package]\\nversion = "1.0.0"\\n', '', '\\n[workspace.dependencies]')
    """
    section_start = content.find(header)
    if section_start == -1:
        raise ValueError(f"{header} section not found in Cargo.toml")

    # 後続の [dependencies] などは対象セクションに含めない。
    # 対象セクション自身の直後の改行 + [ だけを区切りとする。
    next_section = re.search(r"\n\[", content[section_start + len(header) :])
    if next_section:
        section_end = section_start + len(header) + next_section.start()
        return (
            content[section_start:section_end],
            content[:section_start],
            content[section_end:],
        )

    return content[section_start:], content[:section_start], ""


# Cargo.toml 全体から [workspace.package] のバージョンを読み取る純粋関数。
def read_workspace_version(content: str) -> str:
    """Cargo.toml の `[workspace.package]` のバージョンを返す。

    >>> read_workspace_version('[workspace.package]\\nversion = "2026.1.0-canary.0"')
    '2026.1.0-canary.0'
    >>> read_workspace_version('[workspace.package]\\nname = "x"')
    Traceback (most recent call last):
        ...
    ValueError: Version not found in [workspace.package] section of Cargo.toml
    """
    section, _, _ = split_section(content, "[workspace.package]")
    version_match = re.search(
        r'(?m)^[ \t]*version\s*=\s*"([\d\.\w-]+)"', section
    )
    if not version_match:
        raise ValueError(
            "Version not found in [workspace.package] section of Cargo.toml"
        )

    return version_match.group(1)


# Cargo.toml 全体の [workspace.package] のバージョンだけを置き換える純粋関数。
def replace_workspace_version(content: str, new_version: str) -> str:
    """`[workspace.package]` のバージョンを置き換えた Cargo.toml を返す。

    >>> replace_workspace_version(
    ...     '[workspace.package]\\nversion = "2026.1.0-canary.0"', "2026.1.0-canary.1"
    ... )
    '[workspace.package]\\nversion = "2026.1.0-canary.1"'
    """
    section, before, after = split_section(content, "[workspace.package]")
    version_match = re.search(
        r'(?m)^[ \t]*version\s*=\s*"([\d\.\w-]+)"', section
    )
    if not version_match:
        raise ValueError(
            "Version not found in [workspace.package] section of Cargo.toml"
        )

    # マッチした値の範囲だけを置き換え、行の書式は変えない
    value_start, value_end = version_match.span(1)
    updated_section = section[:value_start] + new_version + section[value_end:]

    return before + updated_section + after


# [workspace.dependencies] の 4 クレートのバージョンを置き換える純粋関数。
def replace_workspace_dependency_versions(
    content: str, new_version: str
) -> str:
    r"""`[workspace.dependencies]` のクレートのバージョンを置き換える。

    4 クレートすべてのバージョンが同じであることを前提とする。

    >>> content = (
    ...     '[workspace.dependencies]\n'
    ...     'shiguredo_s3 = { version = "1" }\n'
    ...     'shiguredo_s3_crc = { version = "1" }\n'
    ...     'shiguredo_s3tables = { version = "1" }\n'
    ...     'shiguredo_tokio_s3 = { version = "1" }'
    ... )
    >>> print(replace_workspace_dependency_versions(content, "2"))
    [workspace.dependencies]
    shiguredo_s3 = { version = "2" }
    shiguredo_s3_crc = { version = "2" }
    shiguredo_s3tables = { version = "2" }
    shiguredo_tokio_s3 = { version = "2" }
    """
    section, before, after = split_section(content, "[workspace.dependencies]")
    pattern = re.compile(
        r'(?m)^([ \t]*(?:shiguredo_s3_crc|shiguredo_s3tables|shiguredo_tokio_s3|shiguredo_s3)'
        r'[ \t]*=[ \t]*\{[^\n]*?version[ \t]*=[ \t]*")([^"]+)(")'
    )
    updated_section, count = pattern.subn(
        lambda match: f"{match.group(1)}{new_version}{match.group(3)}",
        section,
    )
    if count != 4:
        raise ValueError(
            "Expected 4 shiguredo_s3 workspace dependencies in "
            f"{WORKSPACE_MANIFEST}, found {count}"
        )

    return before + updated_section + after


# ファイルを読み込む
def read_file(file_path: str) -> str:
    with open(file_path, "r", encoding="utf-8") as f:
        return f.read()


# ファイルに書き込む
def write_file(file_path: str, content: str) -> None:
    with open(file_path, "w", encoding="utf-8") as f:
        f.write(content)


# 4 クレートがルートのバージョンを継承していることを確認して返す
def read_current_version() -> str:
    current_version: str = read_workspace_version(read_file(VERSION_SOURCE_MANIFEST))

    inheritance_pattern = re.compile(
        r"(?m)^[ \t]*version\.workspace[ \t]*=[ \t]*true[ \t]*$"
    )
    for manifest_path in CRATE_MANIFESTS:
        content: str = read_file(manifest_path)
        if not inheritance_pattern.search(content):
            raise SystemExit(
                f"{manifest_path} does not inherit version.workspace = true"
            )

    return current_version


# ルート Cargo.toml のバージョンを new_version に更新する
def update_versions(current_version: str, new_version: str, dry_run: bool) -> None:
    content: str = read_file(WORKSPACE_MANIFEST)
    updated: str = replace_workspace_version(content, new_version)
    updated = replace_workspace_dependency_versions(updated, new_version)
    if read_workspace_version(updated) != new_version:
        raise SystemExit(f"Failed to update version in {WORKSPACE_MANIFEST}")

    if dry_run:
        print(f"Dry-run: Would update {WORKSPACE_MANIFEST} to {new_version}")
        print(
            "Dry-run: Would update [workspace.dependencies] of "
            f"{WORKSPACE_MANIFEST} to {new_version}"
        )
    else:
        write_file(WORKSPACE_MANIFEST, updated)
        print(f"{WORKSPACE_MANIFEST} updated to {new_version}")
        print(
            f"[workspace.dependencies] of {WORKSPACE_MANIFEST} updated to {new_version}"
        )


# カレントブランチと作業ツリーがリリース可能な状態かどうかを確認する
def verify_release_state() -> None:
    branch = subprocess.run(
        ["git", "rev-parse", "--abbrev-ref", "HEAD"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout.strip()
    if not (branch == "develop" or branch.startswith("release/")):
        raise SystemExit(
            f"Release must be executed on develop or release/* branch (current: {branch})"
        )

    # 作業ツリーがクリーンであることを確認する。
    # 汚れているとリリースと無関係な変更をコミットしてしまう。
    status = subprocess.run(
        ["git", "status", "--porcelain"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout.strip()
    if status:
        raise SystemExit("Working tree is not clean. Commit or stash changes first")

    print(f"Branch: {branch}")


# 各 workspace の lockfile を同期する
def run_cargo_update(current_version: str, new_version: str, dry_run: bool) -> None:
    for manifest_path, crate_names in WORKSPACE_LOCKFILES:
        command: list[str] = ["cargo", "update", "--manifest-path", manifest_path]
        for crate_name in crate_names:
            command.extend(["-p", crate_name])
        if dry_run:
            print(f"Dry-run: Would run '{' '.join(command)}'")
        else:
            subprocess.run(command, check=True)
            print(f"cargo update executed for {manifest_path}")

    if not dry_run:
        verify_lockfiles(current_version, new_version)


# lockfile のバージョンが更新されていることを確認する
def verify_lockfiles(current_version: str, new_version: str) -> None:
    old_entry: str = f'version = "{current_version}"'
    new_entry: str = f'version = "{new_version}"'
    for lockfile_path in LOCKFILE_PATHS:
        content: str = read_file(lockfile_path)
        if old_entry in content:
            raise SystemExit(
                f"{lockfile_path} still contains version {current_version}"
            )
        if new_entry not in content:
            raise SystemExit(f"{lockfile_path} does not contain version {new_version}")
        print(f"{lockfile_path} synced to {new_version}")


# バージョン更新をコミットする
def git_commit_version(
    new_version: str, release: bool, dry_run: bool, paths: list[str]
) -> None:
    message: str = (
        f"バージョンを {new_version} に更新する"
        if release
        else f"canary バージョンを {new_version} に更新する"
    )
    if dry_run:
        print(f"Dry-run: Would run 'git add {' '.join(paths)}'")
        print(f"Dry-run: Would commit '{message}'")
    else:
        subprocess.run(["git", "add", *paths], check=True)
        subprocess.run(["git", "commit", "-m", message], check=True)
        print(f"Version bumped and committed: {new_version}")


# タグ付けとプッシュを実行する
def git_tag_and_push(new_version: str, dry_run: bool) -> None:
    if dry_run:
        print(f"Dry-run: Would run 'git tag {new_version}'")
        print("Dry-run: Would run 'git push'")
        print(f"Dry-run: Would run 'git push origin {new_version}'")
    else:
        subprocess.run(["git", "tag", new_version], check=True)
        subprocess.run(["git", "push"], check=True)
        subprocess.run(["git", "push", "origin", new_version], check=True)
        print(f"Tagged and pushed: {new_version}")


# メイン処理
def main() -> None:
    parser = argparse.ArgumentParser(
        description="Update the version of the four crates and release them."
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Run in dry-run mode without making actual changes",
    )
    parser.add_argument(
        "--release",
        action="store_true",
        help=(
            "Convert the current canary version to a release version "
            "(e.g. 2026.1.0-canary.2 -> 2026.1.0)"
        ),
    )
    args = parser.parse_args()

    current_version: str = read_current_version()
    new_version: str = (
        release_version(current_version)
        if args.release
        else next_canary_version(current_version)
    )

    print(f"Current version: {current_version}")
    print(f"New version: {new_version}")

    if args.dry_run:
        # dry-run は非対話モードのため、確認プロンプトを挟まずに進める
        print("Dry-run: Version would be updated")
    else:
        confirmation: str = (
            input("Do you want to update the version? (Y/n): ").strip().lower()
        )
        # (Y/n) 慣例に従い、空入力 / y / yes を Yes として扱う
        if confirmation not in ("", "y", "yes"):
            print("Version update canceled.")
            return

        # タグを打つ前にブランチと作業ツリーを確認する
        verify_release_state()

    # CODEBASE.md の指示により、CHANGES.md はリリース時に更新しない。
    update_versions(current_version, new_version, args.dry_run)

    run_cargo_update(current_version, new_version, args.dry_run)

    git_commit_version(new_version, args.release, args.dry_run, COMMIT_PATHS)
    git_tag_and_push(new_version, args.dry_run)


if __name__ == "__main__":
    main()
