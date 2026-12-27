"""Version and publish the Windows files produced by this Actions run."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess

from verify import EXE, PREFIX, ZIP, verify

VERSION_FILE = Path(__file__).resolve().parents[1] / "version.json"
ASSETS = (EXE, ZIP, f"{PREFIX}-SHA256.txt", f"{PREFIX}-manifest.json")
NUMBER = r"(?:0|[1-9][0-9]*)"
IDENTIFIERS = r"[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*"
TAG = re.compile(rf"v({NUMBER}\.{NUMBER}\.{NUMBER})(?:-({IDENTIFIERS}))?(?:\+{IDENTIFIERS})?")


def parse_tag(tag):
    match = TAG.fullmatch(tag)
    if not match:
        raise ValueError(f"Expected a version tag such as v1.2.3 or v1.2.3-rc.1, got {tag!r}")
    core, suffix = match.groups()
    parts = suffix.split(".") if suffix else []
    if any(p.isdigit() and len(p) > 1 and p.startswith("0") for p in parts):
        raise ValueError("Numeric prerelease identifiers cannot have leading zeros")
    revision = parts[-1] if parts and parts[-1].isdigit() else "0"
    file_version = f"{core}.{revision}"
    if any(int(n) > 65535 for n in file_version.split(".")):
        raise ValueError("Windows file version components must be in 0..65535")
    return {"version": tag[1:], "fileVersion": file_version}, bool(suffix)


def release_command(root, tag, repo, run_id):
    version, prerelease = parse_tag(tag)
    manifest = verify(root)
    if (manifest["version"] != version["version"] or manifest["build_tests"] is not True
            or manifest["target"] != "x86_64-pc-windows-msvc" or manifest["signature"] != "unsigned"):
        raise ValueError("Expected the tested unsigned MSVC package for this tag")
    url = f"https://github.com/{repo}"
    kind = "预发布版" if prerelease else "正式版"
    notes = f"""**[下载 Windows 11 x64 安装包]({url}/releases/download/{tag}/{EXE})**

本次构建**未签名**，Windows 可能提示发布者未知。建议先在可还原的环境中测试。
[自动化测试]({url}/actions/runs/{run_id}) 在 Windows Server 上执行，Windows 11 真实应用中的输入体验仍需实机验证。

1. 确认已添加中文（简体，中国）语言，先卸载旧版 InkFlow。
2. 以管理员权限运行 `{EXE}`，安装后从开始菜单打开 InkFlow。
3. 按 **Win + 空格** 切换输入法，在记事本中输入 `nihao` 并按空格，检查能否提交“你好”。

安装包 SHA-256 为 `{manifest["sha256"][EXE]}`。

[安装与测试指南]({url}/blob/{tag}/source/windows/README.md) · [反馈问题]({url}/issues)
"""
    command = ["gh", "release", "create", tag, "--repo", repo, "--verify-tag",
               "--title", f"InkFlow {version['version']} · Windows 11 x64 {kind}", "--notes", notes]
    if prerelease:
        command.extend(["--prerelease", "--latest=false"])
    return command + [str(root / name) for name in ASSETS]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("action", choices=("prepare", "check", "publish"))
    parser.add_argument("directory", nargs="?", type=Path)
    args = parser.parse_args()
    tag_push = os.getenv("GITHUB_EVENT_NAME") == "push" and os.getenv("GITHUB_REF_TYPE") == "tag"
    if tag_push:
        tag = os.environ["GITHUB_REF_NAME"]
    elif args.action == "check":
        tag = "v" + json.loads(VERSION_FILE.read_text(encoding="utf-8"))["version"]
    else:
        parser.error("Only a tag push can set the build version or publish a release")
    if args.action == "prepare":
        version, _ = parse_tag(tag)
        VERSION_FILE.write_text(json.dumps(version, indent=2) + "\n", encoding="utf-8")
        print(version)
        return
    if not args.directory:
        parser.error("A package directory is required")
    repo = os.environ["GITHUB_REPOSITORY"]
    command = release_command(args.directory, tag, repo, os.environ["GITHUB_RUN_ID"])
    if args.action == "check":
        print(command[command.index("--notes") + 1])
        return
    # Resolve lightweight and annotated tags to the commit before publishing.
    commit = subprocess.check_output(
        ["gh", "api", f"repos/{repo}/commits/refs/tags/{tag}", "--jq", ".sha"], text=True)
    if commit.strip() != os.environ["GITHUB_SHA"]:
        raise RuntimeError("The tag no longer points to the tested commit")
    subprocess.run(command, check=True)


if __name__ == "__main__":
    main()
