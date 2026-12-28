#!/bin/sh
# Start the local example with Ollama. Reuse its database and the existing owner's sign-in.
set -eu
cd "$(dirname "$0")/.."
# Keep the example's encryption key across restarts, outside the example database.
if [ -z "${WIKI_AI_MASTER_KEY:-}" ]; then
  mkdir -p data/assistant
  master=data/assistant/example-master.key
  if [ ! -e "$master" ]; then
    (umask 077; set -C; openssl rand -base64 32 > "$master")
  fi
  WIKI_AI_MASTER_KEY=$(cat "$master")
  export WIKI_AI_MASTER_KEY
fi
export WIKI_MCP_ENABLED=${WIKI_MCP_ENABLED:-1}
export WIKI_CHAT_ENABLED=${WIKI_CHAT_ENABLED:-1}
# Do not start Ollama or download a model when the example runs without chat.
case "$(printf '%s' "$WIKI_CHAT_ENABLED" | tr '[:upper:]' '[:lower:]' | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')" in
  1|true|on)
    export WIKI_AI_OLLAMA_MODEL=${WIKI_AI_OLLAMA_MODEL:-qwen3:4b-instruct}
    export WIKI_AI_OLLAMA_URL=http://127.0.0.1:11434
    export OLLAMA_HOST=127.0.0.1:11434
    ollama=${OLLAMA_BIN:-ollama}
    if [ -x data/assistant/runtime/ollama ] && [ -z "${OLLAMA_BIN:-}" ]; then
      ollama="$PWD/data/assistant/runtime/ollama"
      export OLLAMA_MODELS="$PWD/data/assistant/models"
    fi
    if ! command -v "$ollama" >/dev/null; then
      echo "Install Ollama or set OLLAMA_BIN to its executable." >&2
      exit 1
    fi
    if ! curl -fsS "$WIKI_AI_OLLAMA_URL/api/version" >/dev/null 2>&1; then
      mkdir -p data/assistant
      OLLAMA_NO_CLOUD=1 "$ollama" serve >data/assistant/ollama.log 2>&1 &
      pid=$!
      trap 'kill "$pid" 2>/dev/null || true' EXIT
      attempts=0
      until curl -fsS "$WIKI_AI_OLLAMA_URL/api/version" >/dev/null 2>&1; do
        attempts=$((attempts + 1))
        if [ "$attempts" -ge 30 ] || ! kill -0 "$pid" 2>/dev/null; then
          echo "Ollama did not start. See data/assistant/ollama.log." >&2
          exit 1
        fi
        sleep 1
      done
    fi
    "$ollama" show "$WIKI_AI_OLLAMA_MODEL" >/dev/null 2>&1 || "$ollama" pull "$WIKI_AI_OLLAMA_MODEL"
    ;;
esac
pnpm build
pnpm bundles
cargo build -p lonely-wiki-server
tools/local-db.sh example target/debug/lonely-wiki --example
