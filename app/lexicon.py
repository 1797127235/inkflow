"""Read explicit local lexicons. Import plain rows only, never YAML or scripts."""

from pathlib import Path
import json, re

ROOT = Path(__file__).resolve().parent
PACKS = {"计算机与开发": "technology", "医学与健康": "health", "游戏与电竞": "gaming"}
KINDS = ("pinyin", "english", "quick")
MAX_ROWS = 10000
MAX_BYTES = 8 * 1024 * 1024


def vocabulary(text):
    table = {}
    for i, line in enumerate(text.splitlines(), 1):
        if not line.strip():
            continue
        cells = line.split(None, 1)
        if (
            len(cells) != 2
            or not re.fullmatch("[a-z]{1,32}", cells[0])
            or "|" in line
            or len(cells[1].encode()) > 160
            or not cells[1].isprintable()
        ):
            raise ValueError(f"第 {i} 行请用小写字母、空格和词条，不含竖线。")
        if cells[0] in table:
            raise ValueError(f"第 {i} 行编码重复。")
        table[cells[0]] = cells[1].strip()
    if len(table) > 500:
        raise ValueError("最多 500 条。")
    return "".join(f"{k} {v}\n" for k, v in table.items())


def identity(row):
    return (
        row["kind"],
        "'".join(row["key"].lower().replace("'", " ").split()),
        row["value"],
    )


def row_from_text(line):
    fields = [v.strip() for v in line.split("\t")]
    if fields[0] in KINDS and len(fields) == 3:
        return dict(kind=fields[0], key=fields[1], value=fields[2])
    if len(fields) not in (2, 3):
        return None
    word, code = fields[:2]
    if code and all("\u3400" <= c <= "\u9fff" for c in code):
        code, word = word, code
    if not re.fullmatch("[A-Za-züÜ' ]+", code):
        return None
    key = " ".join(code.lower().replace("ü", "v").replace("'", " ").split())
    item = dict(kind="pinyin", key=key, value=word)
    if len(fields) == 3 and fields[2].isdecimal() and len(fields[2]) <= 9:
        item["weight"] = max(1, min(100000000, int(fields[2])))
    return item


def load_words(path, existing):
    if not path.is_file() or path.stat().st_size > MAX_BYTES:
        raise ValueError("请选择小于 8 MiB 的本地词库。")
    text = path.read_text(encoding="utf-8-sig")
    if text.lstrip().startswith("["):
        rows = json.loads(text)
    else:
        lines = text.splitlines()
        if text.lstrip().startswith("---") or path.name.endswith(".dict.yaml"):
            try:
                lines = lines[lines.index("...") + 1 :]
            except ValueError:
                raise ValueError("词表缺少 YAML 头结束行 ...") from None
        rows = [
            row_from_text(line)
            for line in lines
            if line.strip() and not line.lstrip().startswith("#")
        ]
    if not isinstance(rows, list) or len(rows) > MAX_ROWS:
        raise ValueError("每次最多导入 10000 条，请拆分词库。")
    seen = {identity(v) for v in existing}
    result = []
    for row in rows:
        if (
            not isinstance(row, dict)
            or row.get("kind") not in KINDS
            or not all(
                isinstance(row.get(k), str) and row[k].strip() for k in ("key", "value")
            )
        ):
            continue
        key = identity(row)
        if key in seen:
            continue
        seen.add(key)
        result.append(
            {k: row[k] for k in ("kind", "key", "value", "weight") if k in row}
        )
    return result, len(rows) - len(result)
