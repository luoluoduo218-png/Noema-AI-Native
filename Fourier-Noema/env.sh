cd "$(dirname "${BASH_SOURCE[0]}")"
export PATH="$PWD/.venv/bin:$HOME/.cargo/bin:$PATH"
export PYTHONDONTWRITEBYTECODE=1
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/.build}"
