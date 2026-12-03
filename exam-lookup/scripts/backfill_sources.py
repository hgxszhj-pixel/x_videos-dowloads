#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""给题库里的每道题回填 `source`（它出自哪份已下载材料）。

为什么要有：题库要持续扩大覆盖量，但「这份材料出没出题」判不了——
题条只有 topic/srcBank/analysis 里的零散线索，没有指向原始附件的字段。
回填出 source 之后，覆盖度报告才能从「抓了多少材料」走到「材料出了多少题」。

做法：把已下载材料（txt/md/html/pdf/pptx）抽成纯文本，规范化后用**题面子串匹配**
定位；只有**唯一命中**才回填（多份材料都含同样题干 → 宁可留空也不猜）。

用法：
    python3 scripts/backfill_sources.py            # 只报告，不写
    python3 scripts/backfill_sources.py --write    # 真写回 banks/*.json（先备份）
"""
import argparse
import glob
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
ATTACH = os.path.join(ROOT, "crawl", "attach")
BANKS = os.path.join(ROOT, "banks")
CACHE = os.path.join(tempfile.gettempdir(), "exam_attach_text")

_PUNC = re.compile(r"[\s，。、；：！？（）《》【】<>,.;:!?()\[\]\"'’‘“”\-—_/\\|]+")


def norm(s):
    """题干/正文归一：去掉标点空白，只留可比的字。"""
    return _PUNC.sub("", s or "")


def _pdf_text(path):
    try:
        r = subprocess.run(["pdftotext", "-layout", path, "-"], capture_output=True, timeout=120)
        return r.stdout.decode("utf-8", "ignore")
    except Exception:
        return ""


def _html_text(path):
    raw = open(path, encoding="utf-8", errors="ignore").read()
    raw = re.sub(r"(?is)<(script|style).*?</\1>", " ", raw)
    return re.sub(r"<[^>]+>", " ", raw)


def _pptx_text(path):
    try:
        import zipfile
        out = []
        with zipfile.ZipFile(path) as z:
            for n in z.namelist():
                if n.startswith("ppt/slides/slide") and n.endswith(".xml"):
                    x = z.read(n).decode("utf-8", "ignore")
                    out.append(" ".join(re.findall(r"<a:t>(.*?)</a:t>", x)))
        return " ".join(out)
    except Exception:
        return ""


def material_text(path):
    """材料 → 纯文本（PDF/HTML/PPTX 走各自解析；文本缓存到 tmp，重复跑不重抽）。"""
    os.makedirs(CACHE, exist_ok=True)
    key = os.path.join(CACHE, "%s.txt" % hashlib_sha1(path))
    if os.path.exists(key):
        return open(key, encoding="utf-8", errors="ignore").read()
    ext = os.path.splitext(path)[1].lower()
    if ext == ".pdf":
        txt = _pdf_text(path)
    elif ext in (".html", ".htm"):
        txt = _html_text(path)
    elif ext == ".pptx":
        txt = _pptx_text(path)
    else:
        try:
            txt = open(path, encoding="utf-8", errors="ignore").read()
        except Exception:
            txt = ""
    try:
        with open(key, "w", encoding="utf-8") as f:
            f.write(txt)
    except Exception:
        pass
    return txt


def hashlib_sha1(s):
    import hashlib
    return hashlib.sha1(s.encode("utf-8")).hexdigest()[:16]


# 材料来源不止 crawl/attach（那是公开附件）：大部分题的原文在 jr/out 下的
# 官方原件/法规/课件文本里 —— 只扫 attach 会把命中率压到 2%
ROOTS = [
    os.path.join(ATTACH, "*", "*"),          # 公开附件（pdf/txt/html/pptx）
    os.path.join(ROOT, "jr/out/官方原件/*"),   # 官方原件（txt 为主）
    os.path.join(ROOT, "jr/out/baomi/法规/*"),
    os.path.join(ROOT, "jr/out/docs_new_text/*"),
]
MAX_BYTES = 8 * 1024 * 1024                 # 超大文件跳过（PDF 课件动辄几十 MB）


def materials():
    """[(相对路径, 规范化文本)]"""
    out = []
    seen = set()
    for pat in ROOTS:
        for p in sorted(glob.glob(pat)):
            if not os.path.isfile(p) or p in seen:
                continue
            seen.add(p)
            try:
                if os.path.getsize(p) > MAX_BYTES and not p.lower().endswith((".txt", ".md")):
                    continue
            except OSError:
                continue
            t = norm(material_text(p))
            if len(t) >= 40:
                out.append((os.path.relpath(p, ROOT), t))
    return out


_EVID = re.compile(r"依据[：:]\s*(.*)")


def _probes(q):
    """这道题在材料里可能长什么样 —— 按可靠性从高到低。

    题库里的题干是**清理过的短句**（"使用脚扣时，下列说法正确的是"），
    原文在 PDF 里是"题干 + A. … B. …"，所以光拿题干去子串匹配是匹配不上的（实测命中率 <2%）。
    真正能定位的是两样：
      1) analysis 里「依据：」后面引的那段**原文**（最可靠）
      2) 题干 + 选项文字拼接（原文里的连续片段）
    """
    out = []
    an = q.get("analysis") or ""
    m = _EVID.search(an)
    if m:
        quote = norm(m.group(1))
        if len(quote) >= 20:
            out.append(quote[:40])
            if len(quote) > 60:
                out.append(quote[20:80])
    stem = norm(q.get("question") or "")
    opts = "".join(norm(o.get("text") or "") for o in (q.get("options") or [])[:2])
    if opts and len(stem) >= 6:
        out.append(stem + opts)
    if len(stem) >= 12:
        out.append(stem)
    return [x for x in out if len(x) >= 10]


def _locate(q, mats):
    """返回候选材料名列表（空 = 找不到；>1 = 多份都含，判不了）。"""
    probes = _probes(q)
    if not probes:
        return []
    cands = set()
    for pr in probes:
        for name, txt in mats:
            if pr in txt:
                cands.add(name)
                break
    return sorted(cands)

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--write", action="store_true", help="真写回 banks/*.json（先备份）")
    args = ap.parse_args()

    mats = materials()
    print("已下载材料：%d 份（可解析出文本的）" % len(mats))
    if not mats:
        print("没有材料可匹配")
        return 0

    stats = {"total": 0, "matched": 0, "ambiguous": 0, "none": 0}
    per_bank = {}
    for bp in sorted(glob.glob(os.path.join(BANKS, "*.json"))):
        try:
            with open(bp, encoding="utf-8") as f:
                data = json.load(f)
        except Exception:
            continue
        qs = data.get("questions") or []
        if not qs:
            continue
        hit = 0
        for q in qs:
            stats["total"] += 1
            cands = _locate(q, mats)
            if len(cands) == 1:
                q["source"] = cands[0]          # 唯一命中才写
                hit += 1
                stats["matched"] += 1
            elif len(cands) > 1:
                stats["ambiguous"] += 1
            else:
                stats["none"] += 1
        if hit:
            per_bank[os.path.basename(bp)] = hit
        if args.write and hit:
            bak = bp + ".bak"
            if not os.path.exists(bak):
                shutil.copy2(bp, bak)
            tmp = bp + ".tmp"
            with open(tmp, "w", encoding="utf-8") as f:
                json.dump(data, f, ensure_ascii=False, indent=1)
            os.replace(tmp, bp)

    print("题 %d 道：唯一命中 %d，多份材料都含 %d，找不到来源 %d"
          % (stats["total"], stats["matched"], stats["ambiguous"], stats["none"]))
    for name, n in sorted(per_bank.items(), key=lambda kv: -kv[1]):
        print("   %-34s %4d 题可定位来源" % (name[:34], n))
    if args.write:
        print("已写回 banks/*.json（原文件备份为 *.bak）")
    else:
        print("（只报告，没写。要写回加 --write）")
    return 0


if __name__ == "__main__":
    sys.exit(main())
