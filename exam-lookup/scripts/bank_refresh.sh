#!/usr/bin/env bash
# 题库刷新链：把「校验 → 入库 → 重建索引 → 同步刷题端 → 双向哨兵 → 覆盖度报告」串成一条命令。
#
# 为什么要有：题库有 17 套、写入路径有 15 条（2 条在 UI 里、13 条是脚本），
# 而**脚本那 13 条写完都不重建派生件** ⇒ 索引/刷题端会静默过期，
# 只有人记得手敲三条命令时才一致。这条脚本把顺序固化下来，幂等、可反复跑。
#
# 用法：
#   bash scripts/bank_refresh.sh            # 刷新 + 校验 + 出覆盖度报告
#   bash scripts/bank_refresh.sh --check    # 只跑两个哨兵，不写任何东西
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2

step() { printf '\n\033[1m▸ %s\033[0m\n' "$*"; }
fail=0

if [ "${1:-}" = "--check" ]; then
  step "questions 表 ↔ banks/*.json"; python3 kb_db.py check-banks || fail=1
  step "刷题端 data/ ↔ banks/*.json"; python3 sync_banks.py --check || fail=1
  exit $fail
fi

step "1/6 校验题库格式（kb_db.py validate-banks）"
python3 kb_db.py validate-banks || fail=1

step "2/6 灌 questions 表（kb_db.py import-banks --prune）"
# --prune 很关键：题库里删掉的题必须从 questions 表里清掉，否则查题/刷题还会命中残行
python3 kb_db.py import-banks --prune || fail=1

step "3/6 重建查题索引（solve.py build）"
python3 solve.py build || fail=1

step "4/6 同步刷题端（sync_banks.py）"
python3 sync_banks.py || fail=1

step "5/6 一致性哨兵"
python3 kb_db.py check-banks || fail=1
python3 sync_banks.py --check || fail=1

step "6/6 覆盖度报告（scripts/coverage_report.py）"
python3 scripts/coverage_report.py || true

if [ "$fail" -ne 0 ]; then
  printf '\n✗ 有步骤失败，别当成刷新成功\n'
  exit 1
fi
printf '\n✓ 题库已刷新且两处一致\n'
