#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""题库覆盖度报告：抓取缺口 / 解析缺口 / 各科目题量。

为什么要有这个：题库要「持续壮大覆盖量」，但扩大之前得先知道
    · 哪些材料还没抓下来（抓取缺口）
    · 哪些材料抓下来了却还没变成题（解析缺口）
否则只能凭感觉补，重复劳动多、缺口看不见。

数据来源（都是本地已有的，脚本只汇总，不编数据）：
    crawl/attach-manifest-new.json   公开附件清单（题库要覆盖的"材料全集"）
    crawl/attach/<subject>/           已下载的附件文件
    banks/*.json                      已入库的题

用法：
    python3 scripts/coverage_report.py            # 人看
    python3 scripts/coverage_report.py --strict   # 有缺口就 exit 1（给流水线用）
"""
import argparse
import collections
import glob
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
MANIFEST = os.path.join(ROOT, "crawl", "attach-manifest-new.json")
ATTACH = os.path.join(ROOT, "crawl", "attach")
BANKS = os.path.join(ROOT, "banks")


def load_manifest():
    if not os.path.exists(MANIFEST):
        return []
    try:
        with open(MANIFEST, encoding="utf-8") as f:
            return json.load(f)
    except Exception as e:
        print("附件清单读不了：%s" % e, file=sys.stderr)
        return []


def downloaded():
    """已下载附件：{subject: {文件名}}"""
    out = collections.defaultdict(set)
    if not os.path.isdir(ATTACH):
        return out
    for p in glob.glob(os.path.join(ATTACH, "*", "*")):
        sub = os.path.basename(os.path.dirname(p))
        out[sub].add(os.path.basename(p))
    return out


def banks():
    """题库：[(库名, 题数, topic 集合, srcBank 集合)]"""
    out = []
    for p in sorted(glob.glob(os.path.join(BANKS, "*.json"))):
        try:
            with open(p, encoding="utf-8") as f:
                d = json.load(f)
        except Exception:
            continue
        qs = d.get("questions", [])
        if not qs:
            continue
        topics = collections.Counter(str(q.get("topic") or "") for q in qs)
        out.append((os.path.basename(p), len(qs), topics, d.get("meta") or {}))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--strict", action="store_true", help="有缺口就 exit 1")
    args = ap.parse_args()

    man = load_manifest()
    dl = downloaded()
    bks = banks()

    total_q = sum(n for _, n, _, _ in bks)
    print("题库覆盖度报告  （%s）" % time_str())
    print("=" * 78)
    print("已入库：%d 套题库 / %d 道题" % (len(bks), total_q))
    for name, n, topics, meta in bks:
        t = "、".join("%s×%d" % (k, v) for k, v in topics.most_common(3) if k)
        print("   %-34s %4d 题   %s" % (name[:34], n, t[:34]))

    if not man:
        print("\n（没有 %s，跳过抓取/解析缺口统计）" % os.path.relpath(MANIFEST, ROOT))
        return 0

    by_subject = collections.defaultdict(list)
    for x in man:
        by_subject[x.get("subject") or "?"].append(x)

    print("\n按科目看覆盖（应抓附件 = 公开清单里这个科目的附件数）")
    print("-" * 78)
    print("   %-26s %8s %8s %8s" % ("科目", "应抓", "已抓", "缺口"))
    tot_man = tot_dl = 0
    gaps = []
    for sub in sorted(by_subject, key=lambda s: -len(by_subject[s])):
        items = by_subject[sub]
        want = {i.get("filename") or i.get("name") for i in items if i.get("filename") or i.get("name")}
        have = dl.get(sub, set())
        # 文件名对不上时退化成按数量估算（下载器可能改过名）
        got = len(want & have)
        if not got:
            got = min(len(have), len(want))
        tot_man += len(items)
        tot_dl += got
        gap = len(items) - got
        if gap > 0:
            gaps.append((gap, sub, len(items), got))
        print("   %-26s %8d %8d %8d" % (sub[:26], len(items), got, gap))

    print("-" * 78)
    print("   %-26s %8d %8d %8d" % ("合计", tot_man, tot_dl, tot_man - tot_dl))
    rate = (100.0 * tot_dl / tot_man) if tot_man else 0.0
    print("附件抓取覆盖率：%.1f%%（%d / %d）" % (rate, tot_dl, tot_man))

    if gaps:
        print("\n缺口最大的科目（先补这些 = 覆盖量涨得最快）")
        for gap, sub, want, got in sorted(gaps, reverse=True)[:8]:
            print("   %-26s 缺 %3d / %3d" % (sub[:26], gap, want))

    # ── 第二层：材料 → 出题（靠题条里的 source 字段；scripts/backfill_sources.py 回填）──
    src_by_q = {}
    for name, n, topics, meta in bks:
        bp = os.path.join(BANKS, name)
        try:
            with open(bp, encoding="utf-8") as f:
                d = json.load(f)
        except Exception:
            continue
        for q in d.get("questions", []):
            if q.get("source"):
                src_by_q[q["source"]] = src_by_q.get(q["source"], 0) + 1
    if src_by_q:
        print("\n材料 → 出题（题条 source 字段回填；能定位的 %d 题 / %d 份材料）"
              % (sum(src_by_q.values()), len(src_by_q)))
        zero = []
        for sub in sorted(dl):
            for fn in sorted(dl[sub]):
                rel = os.path.join("crawl", "attach", sub, fn)
                if rel not in src_by_q:
                    zero.append((sub, fn))
        print("   已抓但**一道题都没出**的材料：%d 份（= 下一步该解析哪一份）" % len(zero))
        for sub, fn in zero[:8]:
            print("      %-22s %s" % (sub[:22], fn[:44]))
        print("\n注意：公开题库（保密公开题/公开题-*）的出处**在站点上、不在本地材料里** ⇒ "
              "对它们来说 source 应记站点+分类，不是附件；本地材料覆盖只对附件/教材型题库有意义。")
    return 1 if (args.strict and (tot_man - tot_dl) > 0) else 0


def time_str():
    import time
    return time.strftime("%Y-%m-%d %H:%M")


if __name__ == "__main__":
    sys.exit(main())
