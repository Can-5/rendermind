#!/usr/bin/env bash
# Throwaway experiment. KWin's virtual display hangs now and then; gamescope --backend headless did not (docs/MEASUREMENTS.md).
# Usage: render.sh <profile> <out.mp4> <runtime>   (the .pck must sit beside the runtime under the same name:
# official 4.8 templates refuse --main-pack)
set -u
here=$(cd "$(dirname "$0")" && pwd); profile=$1; out=$(realpath -m "$2"); RT=$(realpath "$3")
case $profile in draft) s=640x360;; standard) s=1280x720;; uhd) s=3840x2160;; *) s=1920x1080;; esac
port=$((20000 + RANDOM % 20000)); log="$out.log"
ffmpeg -y -v error -f rawvideo -pix_fmt rgba -s $s -r 30 -i "tcp://127.0.0.1:$port?listen=1" \
  -c:v "${ENC:-libopenh264}" -b:v 12M -pix_fmt yuv420p -movflags +faststart "$out" & enc=$!
sleep 0.4
inner=$(mktemp); trap 'rm -f "$inner"' EXIT
# The engine fails if it connects before the virtual display has announced its outputs, so it tries again.
cat >"$inner" <<IN
#!/usr/bin/env bash
for try in 1 2 3 4 5; do
  sleep 0.5
  /usr/bin/time -f 'RSS_KB=%M' $(printf %q "$RT") --display-driver wayland --audio-driver Dummy --gpu-index ${GPU:-0} --disable-vsync -- scene=$(printf %q "$here/scene/apple.scene.json") profile=$profile port=$port still=$(printf %q "${out%.mp4}.png") && break
  echo "TRY \$try failed"
done
echo WORKER_DONE
IN
chmod +x "$inner"
timeout 80 dbus-run-session -- kwin_wayland --virtual --width 640 --height 480 --no-lockscreen --socket "rm-$port" --exit-with-session "$inner" >"$log" 2>&1 & k=$!
while kill -0 $k 2>/dev/null; do grep -q WORKER_DONE "$log" && { sleep 0.3; kill $k 2>/dev/null; break; }; sleep 0.2; done
wait $k 2>/dev/null
grep -E 'RESULT|RSS_KB|TRY|ERR |SCRIPT|Vulkan' "$log" | grep -v kwin
grep -q RESULT "$log" || { kill $enc 2>/dev/null; tail -20 "$log"; exit 1; }
wait $enc; ffprobe -v error -show_entries stream=codec_name,width,height,nb_frames,duration -of csv=p=0 "$out"; ls -la "$out"
