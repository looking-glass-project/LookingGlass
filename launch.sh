#!/usr/bin/env bash
# Also installed as AppRun. Never write into the read-only AppImage mount.
set -euo pipefail
root=$(cd -- "$(dirname -- "$0")" && pwd -P)
caller=$PWD
if [[ $(basename -- "$0") == AppRun ]]; then
    bin=$root/usr/bin/looking-glass
    data_home=${XDG_DATA_HOME:-}
    [[ $data_home == /* ]] || data_home=$HOME/.local/share
    state=$data_home/looking-glass
    mkdir -p -- "$state"
    cd -- "$state"
else
    cd -- "$root"
    target=${CARGO_TARGET_DIR:-target}
    bin=$target/release/looking-glass
    if [[ ! -x $bin ]]; then
        command -v cargo >/dev/null || { echo "Install Rust to build from source. See docs/INSTALL.md." >&2; exit 1; }
        cargo build --release --locked
    fi
fi

fail() {
    echo "$1" >&2
    if [[ -n ${DISPLAY:-} && ! -t 2 ]]; then
        if command -v zenity >/dev/null; then zenity --error --text="$1" || true
        elif command -v kdialog >/dev/null; then kdialog --error "$1" || true
        fi
    fi
    exit 1
}

config=private/data-path.txt
setup=false
if [[ ${1:-} == --setup ]]; then
    setup=true
    shift
fi
if ! $setup && (( $# == 0 )); then
    saved=
    if [[ -f $config ]]; then IFS= read -r saved < "$config" || true; fi
    saved=${saved%$'\r'}
    if [[ -z $saved || ! -d $saved ]]; then setup=true; fi
fi
if $setup; then
    if (( $# )); then
        folder=$1
        shift
        [[ -n $folder ]] || fail "Choose the folder containing your PK3 files."
        [[ $folder == /* ]] || folder=$caller/$folder
    elif [[ -n ${DISPLAY:-} ]] && command -v zenity >/dev/null; then
        folder=$(zenity --file-selection --directory --title="Choose your Alice1/bin/base folder") || exit 0
    elif [[ -n ${DISPLAY:-} ]] && command -v kdialog >/dev/null; then
        folder=$(kdialog --getexistingdirectory "$HOME" --title "Choose your Alice1/bin/base folder") || exit 0
    elif [[ -t 0 ]]; then
        read -r -p "Path to your Alice1/bin/base folder: " folder
        [[ $folder == /* ]] || folder=$caller/$folder
    else
        fail "Run with --setup /path/to/Alice1/bin/base or install Zenity or KDialog to choose the folder."
    fi
    folder=$(realpath -e -- "$folder") || fail "The selected folder does not exist."
    [[ $folder != *$'\n'* && $folder != *$'\r'* ]] || fail "Choose a folder without line breaks."
    if ! "$bin" --data "$folder" --list | grep -Fx skool1 >/dev/null; then
        fail "Cannot find the starting level. Select the base folder containing your compatible PK3 files."
    fi
    mkdir -p private
    tmp=$(mktemp private/data-path.XXXXXXXX)
    trap 'rm -f -- "$tmp"' EXIT
    printf '%s\n' "$folder" > "$tmp"
    mv -fT -- "$tmp" "$config"
    trap - EXIT
    echo "Game folder saved in $PWD/$config"
fi

# Keep explicit paths relative to the caller even after changing directory.
args=("$@")
for ((i=0; i+1<$#; i++)); do
    case ${args[i]} in
        --data|--save-dir|--capture|--audio-capture)
            i=$((i+1))
            [[ ${args[i]} == /* ]] || args[i]=$caller/${args[i]}
            ;;
    esac
done
exec "$bin" "${args[@]}"
