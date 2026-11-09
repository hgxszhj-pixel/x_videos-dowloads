#!/bin/zsh
# 用法: gui_shot.sh <out.png> [VIEW]
# 重启 GUI（VIEW=settings|history|course），按**窗口号**截图（screencapture -l <id>）。
#
# 为什么按窗口号而不是「置前 + 全屏截 + 裁剪」：这台机器上会有微信聊天窗等浮层
# 盖在应用上，置前校验通过也没用 —— 截到的是浮层，before/after 全是假差异（实测过
# 1.8M / 10M px 的假差）。-l 直接渲染该窗口本身，被遮挡也照截。
set -u
OUT="$1"; VIEW="${2:-}"
APP="target/debug/x-video-downloader"
cd /Users/hgxszhj/x_videos-dowloads || exit 1

pkill -9 -f "$APP" 2>/dev/null
sleep 1
# 单实例锁在 kill -9 后是陈旧锁（内含已死 pid）。首次启动能自动接管，但僵尸进程
# 短暂存活时 kill -0 仍返回成功会误判，脚本里直接清掉，保证每次都能起来。
rm -f "$HOME/Library/Application Support/com.x-video-downloader.x-video-downloader/gui.lock" 2>/dev/null
if [ -n "$VIEW" ]; then
  (XVD_GUI_VIEW="$VIEW" ./$APP --gui > /tmp/xvd_gui.log 2>&1 &)
else
  (./$APP --gui > /tmp/xvd_gui.log 2>&1 &)
fi

# 1) 等主窗口出现并拿窗口号（宽 >=1200 且高 >=400，排除菜单条/辅助窗）
WID=$(python3 - <<'PY'
import time, Quartz
deadline = time.time() + 30
while time.time() < deadline:
    for w in Quartz.CGWindowListCopyWindowInfo(Quartz.kCGWindowListOptionAll, Quartz.kCGNullWindowID):
        b = w.get('kCGWindowBounds') or {}
        if (w.get('kCGWindowOwnerName') == 'x-video-downloader'
                and w.get('kCGWindowLayer') == 0
                and (b.get('Width') or 0) >= 1200 and (b.get('Height') or 0) >= 400):
            print(w.get('kCGWindowNumber'))
            raise SystemExit
    time.sleep(0.5)
PY
)
if [ -z "${WID:-}" ]; then echo "窗口未出现"; tail -5 /tmp/x-video-downloader.log; exit 1; fi

# 2) 等首帧画出来（窗口先出现、页面后到；2s 会截到空窗口）
sleep 6

# 3) 按窗口号截图
screencapture -x -o -l "$WID" "$OUT" || { echo "窗口截图失败 (wid=$WID)"; exit 2; }
python3 - "$OUT" <<'PY'
import sys
from PIL import Image
im = Image.open(sys.argv[1])
print('saved', sys.argv[1], im.size)
PY
