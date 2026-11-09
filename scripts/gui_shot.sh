#!/bin/zsh
# 用法: gui_shot.sh <out.png> [VIEW]
# 重启 GUI（可带 XVD_GUI_VIEW=settings|history），等窗口真的出来并置前，再按窗口 bounds 裁剪截图。
set -u
OUT="$1"; VIEW="${2:-}"
APP="target/debug/x-video-downloader"
cd /Users/hgxszhj/x_videos-dowloads || exit 1

pkill -9 -f "$APP" 2>/dev/null
sleep 1
if [ -n "$VIEW" ]; then
  (XVD_GUI_VIEW="$VIEW" ./$APP --gui > /tmp/xvd_gui.log 2>&1 &)
else
  (./$APP --gui > /tmp/xvd_gui.log 2>&1 &)
fi

# 1) 等窗口出现（最多 30s），拿真实 bounds
BOUNDS=$(python3 - <<'PY'
import time, Quartz
deadline = time.time() + 30
while time.time() < deadline:
    for w in Quartz.CGWindowListCopyWindowInfo(Quartz.kCGWindowListOptionAll, Quartz.kCGNullWindowID):
        b = w.get('kCGWindowBounds') or {}
        if (w.get('kCGWindowOwnerName') == 'x-video-downloader'
                and w.get('kCGWindowLayer') == 0 and (b.get('Width') or 0) >= 800):
            print(int(b['X']), int(b['Y']), int(b['Width']), int(b['Height']))
            raise SystemExit
    time.sleep(0.5)
PY
)
if [ -z "${BOUNDS:-}" ]; then echo "窗口未出现"; tail -5 /tmp/x-video-downloader.log; exit 1; fi
read -r X Y W H <<< "$BOUNDS"

# 2) 置前并确认真的在最前（否则会截到别的 App）
PID=$(pgrep -f "$APP" | head -1)
FRONT=""
for _ in 1 2 3 4 5; do
  osascript -e "tell application \"System Events\" to set frontmost of (first process whose unix id is $PID) to true" >/dev/null 2>&1
  sleep 1
  FRONT=$(osascript -e 'tell application "System Events" to name of first process whose frontmost is true' 2>/dev/null)
  [ "$FRONT" = "x-video-downloader" ] && break
done
if [ "$FRONT" != "x-video-downloader" ]; then
  echo "置前失败(当前最前: $FRONT)，不截图以免张冠李戴"; exit 2
fi

# 3) 全屏截 → 按窗口 bounds 裁（Retina 2x）
screencapture -x /tmp/_shot_full.png || exit 1
python3 - "$OUT" "$X" "$Y" "$W" "$H" <<'PY'
import sys
from PIL import Image
out, x, y, w, h = sys.argv[1], *map(int, sys.argv[2:6])
im = Image.open('/tmp/_shot_full.png')
scale = im.width / 2048.0
crop = im.crop((int(x*scale), int(y*scale), int((x+w)*scale), int((y+h)*scale)))
crop.save(out)
print('saved', out, crop.size, 'scale', scale)
PY
