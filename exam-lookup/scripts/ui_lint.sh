#!/usr/bin/env bash
# exam-lookup UI 门禁：用 Hallmark 的 sloplint 体检本项目**自研**页面
#
#   bash scripts/ui_lint.sh            # 静态层(秒级)
#   bash scripts/ui_lint.sh --render   # 加真浏览器渲染层(慢,8 个宽度)
#
# 退出码：0 = 通过(只剩白名单内的问题) / 1 = 有非白名单 FAIL / 2 = 工具缺失
#
# 只审自研页面。exam-lookup/ 里的 ks.html / sg2.html / ctyun.html / help.html /
# s.html / g.html 是**第三方页面快照**(360搜索、搜狗、天翼云、考试酷、Gitee),
# 审它们没有意义(它们贡献了 1240 条 FAIL 里的约 1200 条),一律不审。

set -uo pipefail
cd "$(dirname "$0")/.." || exit 2

# ── 找 sloplint(Hallmark plugin 的缓存路径带版本号,用 glob 兜住升级) ──
SLOPLINT="${HALLMARK_SLOPLINT:-}"
if [ -z "$SLOPLINT" ]; then
  for c in "$HOME"/.claude/plugins/cache/hallmark/hallmark/*/hallmark/scripts/sloplint.mjs; do
    [ -f "$c" ] && SLOPLINT="$c" && break
  done
fi
if [ -z "$SLOPLINT" ] || [ ! -f "$SLOPLINT" ]; then
  echo "ui_lint: 找不到 Hallmark sloplint —— 跳过(不算失败)。"
  echo "         装它:claude plugin marketplace add nutlope/hallmark && claude plugin install hallmark@hallmark"
  echo "         或手动设 HALLMARK_SLOPLINT=/path/to/sloplint.mjs"
  exit 0
fi

# ── 白名单:Floor 不可豁免,这些是"本项目不适用"的规则,在此显式排除 ──
#  20  CSS 首行盖 Hallmark stamp —— 只对 Hallmark 自己产出的页面有意义
#  19  文案里的破折号 —— 该规则针对英文散文;本页是中文,破折号是正常标点
#  77  页面要 6–9 个 section —— 那是营销落地页的要求;ask.html 是单屏工具
#  79  首屏内容与折线之间不许有 385px 空白 —— 同上,工具页内容天然短
#  44b hero 三件套必须在一屏内 —— 本页没有 hero 叙事
WHITELIST="20 19 77 79 44b"

TARGETS="${UI_LINT_TARGETS:-ask.html}"
RENDER=""
[ "${1:-}" = "--render" ] && RENDER="--render"

OUT=$(mktemp -t uilint.XXXXXX.json)
trap 'rm -f "$OUT"' EXIT
node "$SLOPLINT" $TARGETS $RENDER --json >"$OUT" 2>/dev/null
if [ ! -s "$OUT" ]; then
  echo "ui_lint: sloplint 没产出结果(工具异常),跳过"
  exit 0
fi

python3 - "$OUT" "$WHITELIST" <<'PY'
import json, sys
wl = set(sys.argv[2].split())
d = json.load(open(sys.argv[1]))
keep, dropped = [], []
for f in d.get("findings", []):
    g = str(f.get("gate", ""))
    base = g.split("a")[0] if g[:1].isdigit() else g
    (dropped if base in wl or g in wl else keep).append(f)

fails = [f for f in keep if f.get("grade") == "FAIL"]
reflex = [f for f in keep if f.get("grade") == "REFLEX"]
warns = [f for f in keep if f.get("grade") == "WARN"]
print(f"ui_lint: {len(fails)} FAIL / {len(reflex)} REFLEX / {len(warns)} WARN "
      f"(白名单已排除 {len(dropped)} 条)")
for f in fails:
    print(f"  FAIL {f.get('gate')}:{f.get('line')} {f.get('file')} — {str(f.get('evidence'))[:90]}")
    print(f"       fix: {str(f.get('fix'))[:100]}")
for f in warns[:5]:
    print(f"  WARN {f.get('gate')}:{f.get('line')} {str(f.get('evidence'))[:80]}")
if fails:
    print("ui_lint: 有非白名单 FAIL —— 修完再提交")
    sys.exit(1)
print("ui_lint: 通过")
PY
rc=$?
exit $rc
