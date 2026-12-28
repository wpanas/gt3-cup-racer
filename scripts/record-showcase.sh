#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
source "$SCRIPT_DIR/env.sh"

cd "$REPO_ROOT"

if ! command -v ffmpeg >/dev/null 2>&1; then
    echo "Error: ffmpeg is required. Install with: brew install ffmpeg" >&2
    exit 1
fi
if ! command -v ffprobe >/dev/null 2>&1; then
    echo "Error: ffprobe is required. Install with: brew install ffmpeg" >&2
    exit 1
fi

WIDTH=1920
HEIGHT=1080
FPS=60
CRF=18
CLIP_CRF=16
OUT_PATH=""
KEEP_CLIPS=0

print_usage() {
    cat <<'EOF'
Usage: ./scripts/record-showcase.sh [OPTIONS]

Renders a multi-shot 1080p60 gameplay showcase video with crossfades and title cards.

Options:
  --out <path>       Output MP4 path (default: proofs/showcase_<timestamp>.mp4)
  --width <px>       Video width, clamped 320..=1920 (default: 1920)
  --height <px>      Video height, clamped 180..=1080 (default: 1080)
  --fps <n>          Frame rate, 10..=60 (default: 60)
  --crf <n>          Final master H.264 CRF quality (default: 18)
  --quick            Fast 1280x720 @ 30 fps preview (CRF 22)
  --keep-clips       Keep intermediate per-shot MP4 clips in proofs/showcase_clips/
  -h, --help         Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --out)
            OUT_PATH="$2"
            shift 2
            ;;
        --width)
            WIDTH="$2"
            shift 2
            ;;
        --height)
            HEIGHT="$2"
            shift 2
            ;;
        --fps)
            FPS="$2"
            shift 2
            ;;
        --crf)
            CRF="$2"
            shift 2
            ;;
        --quick)
            WIDTH=1280
            HEIGHT=720
            FPS=30
            CRF=22
            CLIP_CRF=20
            shift
            ;;
        --keep-clips)
            KEEP_CLIPS=1
            shift
            ;;
        -h|--help)
            print_usage
            exit 0
            ;;
        *)
            echo "Error: unknown argument '$1'" >&2
            print_usage >&2
            exit 2
            ;;
    esac
done

if [[ -z "$OUT_PATH" ]]; then
    timestamp="$(date +%Y%m%d-%H%M%S)"
    OUT_PATH="proofs/showcase_${timestamp}.mp4"
fi

mkdir -p "$(dirname "$OUT_PATH")"

if [[ "$KEEP_CLIPS" -eq 1 ]]; then
    CLIP_DIR="$REPO_ROOT/proofs/showcase_clips"
    mkdir -p "$CLIP_DIR"
else
    CLIP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/gt3_showcase_XXXXXX")"
    trap 'rm -rf "$CLIP_DIR"' EXIT
fi

echo "==> Building record-proof (dev-play, dev-fast)..."
cargo build --profile dev-play -p game --bin record-proof --features dev-fast

capture_shot() {
    local idx="$1"
    local name="$2"
    shift 2
    local out_clip="$CLIP_DIR/${idx}_${name}.mp4"
    echo "==> [$idx/8] Rendering $name (${WIDTH}x${HEIGHT} @ ${FPS}fps)..."
    cargo run --profile dev-play -p game --bin record-proof --features dev-fast -- \
        --width "$WIDTH" \
        --height "$HEIGHT" \
        --fps "$FPS" \
        --crf "$CLIP_CRF" \
        --out "$out_clip" \
        "$@"
    CLIPS+=("$out_clip")
}

CLIPS=()
ICON_JPG="$CLIP_DIR/icon.jpg"
ffmpeg -y -hide_banner -loglevel error -i "$REPO_ROOT/assets/web/icon-512.png" -q:v 1 "$ICON_JPG"

# 1. Opening Reveal: Stuttgart Cup Ring (Night Rain) aerial push-in + title card + #94 emblem
capture_shot "01" "stuttgart_reveal" \
    --scenario aerial-live --track stuttgart_cup_ring --atmosphere night_rain \
    --duration 4.5 --skip 2.0 --no-hud \
    --overlay-title "GT3 CUP RACER" \
    --overlay-subtitle "STUTTGART CUP RING  |  NIGHT RAIN" \
    --overlay-style center \
    --overlay-icon "$ICON_JPG"

# 2. Floodlit Main Straight: Stuttgart race (no overlapping ghost on grid)
capture_shot "02" "stuttgart_straight" \
    --scenario race --track stuttgart_cup_ring --atmosphere night_rain \
    --camera wide --duration 6.5 --skip 0.0 --no-ghost

# 3. Forest Hairpin & Esses: elevated overview
capture_shot "03" "stuttgart_esses" \
    --scenario race --track stuttgart_cup_ring --atmosphere night_rain \
    --camera overview --duration 6.5 --skip 14.0

# 4. Coastal Circuit Reveal: Zandvoort (Golden Morning) aerial push-in + title card
capture_shot "04" "zandvoort_reveal" \
    --scenario aerial-live --track zandvoort --atmosphere golden_morning \
    --duration 4.5 --skip 52.0 --no-hud \
    --overlay-title "CIRCUIT ZANDVOORT" \
    --overlay-subtitle "GOLDEN MORNING  |  NORTH SEA COAST" \
    --overlay-style center

# 5. Banked Dune Corners: Zandvoort wide chase (no overlapping ghost)
capture_shot "05" "zandvoort_dunes" \
    --scenario race --track zandvoort --atmosphere golden_morning \
    --camera wide --duration 6.5 --skip 3.0 --no-ghost

# 6. North Sea Surf Run: Kumhobocht & banked Luyendykbocht along the coast
capture_shot "06" "zandvoort_surf" \
    --scenario race --track zandvoort --atmosphere golden_morning \
    --camera overview --duration 6.5 --skip 53.0

# 7. Ghost Pass: overtaking the ghost for NEW BEST LAP!
capture_shot "07" "ghost_finish" \
    --scenario ghost-finish --track stuttgart_cup_ring --atmosphere night_rain \
    --camera wide --duration 5.5 --skip 0.5

# 8. Closing Card: Stuttgart night aerial push-in + outro card + #94 emblem
capture_shot "08" "outro" \
    --scenario aerial-live --track stuttgart_cup_ring --atmosphere night_rain \
    --duration 3.0 --skip 22.0 --no-hud \
    --overlay-title "GT3 CUP RACER" \
    --overlay-subtitle "RUST + BEVY  |  NATIVE & WEB" \
    --overlay-style center \
    --overlay-icon "$ICON_JPG"

echo "==> Stitching ${#CLIPS[@]} clips with crossfades and loudness normalization..."

XFADE_DUR=0.5
DURATIONS=()
for clip in "${CLIPS[@]}"; do
    d="$(ffprobe -v error -show_entries format=duration -of default=noprint_wrappers=1:nokey=1 "$clip")"
    DURATIONS+=("$d")
done

FFMPEG_INPUTS=()
FILTER_PARTS=()
for i in "${!CLIPS[@]}"; do
    FFMPEG_INPUTS+=(-i "${CLIPS[$i]}")
    FILTER_PARTS+=("[$i:v]fps=${FPS},settb=AVTB,setpts=PTS-STARTPTS,format=yuv420p[v${i}]")
    FILTER_PARTS+=("[$i:a]aformat=sample_rates=44100:channel_layouts=stereo,asetpts=PTS-STARTPTS[a${i}]")
done

prev_v="v0"
prev_a="a0"
offset="0"
for ((i = 1; i < ${#CLIPS[@]}; i++)); do
    prev_dur="${DURATIONS[$((i - 1))]}"
    offset="$(awk -v o="$offset" -v d="$prev_dur" -v t="$XFADE_DUR" 'BEGIN { printf "%.6f", o + d - t }')"
    out_v="vx${i}"
    out_a="ax${i}"
    FILTER_PARTS+=("[${prev_v}][v${i}]xfade=transition=fade:duration=${XFADE_DUR}:offset=${offset}[${out_v}]")
    FILTER_PARTS+=("[${prev_a}][a${i}]acrossfade=d=${XFADE_DUR}:c1=tri:c2=tri[${out_a}]")
    prev_v="$out_v"
    prev_a="$out_a"
done

last_dur="${DURATIONS[$((${#CLIPS[@]} - 1))]}"
total_dur="$(awk -v o="$offset" -v d="$last_dur" 'BEGIN { printf "%.6f", o + d }')"
fade_out_v="$(awk -v tot="$total_dur" 'BEGIN { v = tot - 0.7; if (v < 0) v = 0; printf "%.6f", v }')"
fade_out_a="$(awk -v tot="$total_dur" 'BEGIN { v = tot - 0.8; if (v < 0) v = 0; printf "%.6f", v }')"

FILTER_PARTS+=("[${prev_v}]fade=t=in:st=0:d=0.4,fade=t=out:st=${fade_out_v}:d=0.7[vout]")
FILTER_PARTS+=("[${prev_a}]afade=t=in:st=0:d=0.3,afade=t=out:st=${fade_out_a}:d=0.8,loudnorm=I=-16:TP=-1.5:LRA=11[aout]")

FILTER_COMPLEX="$(IFS=';'; echo "${FILTER_PARTS[*]}")"

ffmpeg -y -hide_banner -loglevel error \
    "${FFMPEG_INPUTS[@]}" \
    -filter_complex "$FILTER_COMPLEX" \
    -map "[vout]" \
    -map "[aout]" \
    -c:v libx264 \
    -profile:v high \
    -level 4.2 \
    -pix_fmt yuv420p \
    -crf "$CRF" \
    -preset medium \
    -c:a aac \
    -b:a 192k \
    -movflags +faststart \
    "$OUT_PATH"

size_bytes="$(wc -c < "$OUT_PATH" | tr -d ' ')"
size_mb="$(awk -v b="$size_bytes" 'BEGIN { printf "%.2f MB", b / (1024 * 1024) }')"
final_dur="$(ffprobe -v error -show_entries format=duration -of default=noprint_wrappers=1:nokey=1 "$OUT_PATH")"

echo "Showcase rendered: $OUT_PATH | ${WIDTH}x${HEIGHT} @ ${FPS} fps | ${final_dur}s | ${size_mb}"
