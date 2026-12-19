#!/usr/bin/env bash
# The live proof of the Message Nexus 0.3.0: the Message pair, the Capsule pair
# and the Codex Harness pair in one place, the Capsule on a Herdr of its own
# and the Codex Harness on a Codex app-server of its own. It is run by hand.
#
#   proof/live-message.sh <message-dir> <capsule-dir> <codex-dir> <herdr-path> [<directory>]
#
# <message-dir>, <capsule-dir> and <codex-dir> are the packages of the pinned
# revs (`nix build --no-link --print-out-paths .#message` here;
# `github:LiGoldragon/capsule-nexus/<rev>#default`;
# `github:LiGoldragon/codex-harness-nexus/<rev>#default`): each bin/ holds its
# commands, and each package's *-pair takes the place alone. <herdr-path> is
# the herdr the Capsule is configured with and the one this script runs.
# <directory> is where the threads work (a temporary directory when not given).
# Claude asks first whether it trusts a folder, and nothing here presses past
# that dialog, so a directory Claude already trusts is given.
#
# The whole transcript is also written to MESSAGE_PROOF_LOG (a file of
# /tmp named after the session when not given).
#
# The session is four random lowercase letters, never `default`, a name no
# session of this herdr holds, and the herdr configuration is the one of this
# run: no session of the user's is touched, no existing pane is read. The
# Codex app-server listens on a Unix socket of the temporary directory with a
# Codex home of its own; with CODEX_LOGIN_FROM naming a Codex home, its
# auth.json alone is copied into it (removed with it on exit). The Claude pane
# is started as it is: if its login has expired it will not answer, but its
# pane receives the prompts.
#
# The steps: (1) a Codex thread started through codex-harness, (2) a Claude
# pane started through capsule, (3) `message List` lists both names, (4) a
# Notice sent to the Codex thread is answered Sent with a four-character id
# and Codex runs a turn, (5) a Question of several lines sent to the Claude
# thread arrives in its pane as one prompt, (6) a Send to a name not running
# is Down, (7) a Result carrying a known id is Sent with that same id.
# On exit, whatever happened, the three pairs, the app-server, the herdr
# session and the temporary directory are gone.
set -uo pipefail

message=${1:?usage: live-message.sh <message-dir> <capsule-dir> <codex-dir> <herdr-path> [<directory>]}
capsule=${2:?capsule package dir}
codex=${3:?codex-harness package dir}
herdr=${4:?herdr path}
base=$(mktemp -d)
directory=${5:-$base/work}
mkdir -p "$directory"
herdr_milliseconds=${CAPSULE_HERDR_MILLISECONDS:-60000}
call_milliseconds=${CODEX_CALL_MILLISECONDS:-60000}
follow_milliseconds=${CODEX_FOLLOW_MILLISECONDS:-600000}

export XDG_RUNTIME_DIR=$base/run
export XDG_STATE_HOME=$base/state
export XDG_CONFIG_HOME=$base/config
mkdir -p "$XDG_RUNTIME_DIR" "$XDG_STATE_HOME" "$XDG_CONFIG_HOME/nexus"
export CODEX_HOME=$base/codex-home
mkdir -p "$CODEX_HOME"
if [[ -n ${CODEX_LOGIN_FROM:-} ]]; then
  install -m 600 "$CODEX_LOGIN_FROM/auth.json" "$CODEX_HOME/auth.json"
fi

# A session name no session holds: four random lowercase letters, never
# `default`, and one whose server is not running.
session=
for _ in $(seq 1 20); do
  candidate=$(LC_ALL=C tr -dc 'a-z' </dev/urandom | head -c 4 || true)
  [[ $candidate != default ]] || continue
  if [[ $("$herdr" --session "$candidate" status server) == *'status: not running'* ]]; then
    session=$candidate
    break
  fi
done
[[ -n $session ]] || { echo "no free session name" >&2; exit 1; }

log=${MESSAGE_PROOF_LOG:-/tmp/live-message-$session.log}
exec > >(tee "$log") 2>&1

runtime_place=$XDG_RUNTIME_DIR/nexus/$session
state_place=$XDG_STATE_HOME/nexus/$session
mkdir -p "$runtime_place" "$state_place"
for component in capsule codex-harness message; do
  printf '{ %s }\n' "$session" >"$XDG_CONFIG_HOME/nexus/$component.datom"
done

herdr_pid=
server_pid=
capsule_pid=
codex_pid=
message_pid=
subscribe_pid=
cleanup() {
  status=$?
  set +e
  for pid in "$subscribe_pid" "$message_pid" "$codex_pid" "$capsule_pid" "$server_pid"; do
    [[ -z $pid ]] || { kill "$pid" 2>/dev/null; wait "$pid" 2>/dev/null; }
  done
  "$herdr" session stop "$session" >/dev/null 2>&1
  [[ -z $herdr_pid ]] || wait "$herdr_pid" 2>/dev/null
  "$herdr" session delete "$session" >/dev/null 2>&1
  for log_file in capsule codex message; do
    [[ -s $base/$log_file.log ]] && { echo "--- $log_file pair log"; cat "$base/$log_file.log"; }
  done
  rm -rf "$base"
  echo "cleaned: pairs, app-server, herdr session $session"
  exit "$status"
}
trap cleanup EXIT

say() { printf '%s\n' "$*"; }
fail() { say "FAIL: $*"; exit 1; }
ask() { # ask <package-dir> <command> <datom>: runs it, prints the datom and its answer, keeps the answer
  reply=$("$1/bin/$2" "$3")
  say "$2 '$3'"
  say "$reply" | sed 's/^/  /'
  # What was said, its whitespace made single spaces, is what the steps compare.
  reply=$(tr -s '[:space:]' ' ' <<<"$reply")
  reply=${reply% }
}
waits() { # waits <tries> <command...>: until the command succeeds, every .1 second
  local tries=$1
  shift
  for _ in $(seq 1 "$tries"); do
    "$@" && return 0
    sleep .1
  done
  return 1
}
socket_open() { [[ -S $1 ]]; }

# The Herdr of its own.
"$herdr" --session "$session" server >"$base/herdr.log" 2>&1 &
herdr_pid=$!
server_running() {
  [[ $("$herdr" --session "$session" status server 2>/dev/null) == *'status: running'* ]]
}
waits 100 server_running || { cat "$base/herdr.log" >&2; fail "the herdr server did not start"; }

# The Codex app-server of its own.
codex_socket=$base/codex.sock
codex app-server --listen "unix://$codex_socket" >"$base/server.log" 2>&1 &
server_pid=$!
waits 100 socket_open "$codex_socket" || { cat "$base/server.log" >&2; fail "the app-server did not start"; }

# The Latest vector, every Model's id, is written once, in the Capsule tests'
# checks/latest.datom, beside the Capsule proof; its path is
# MESSAGE_PROOF_LATEST. The same vector is the Codex Harness's.
latest=$(<"${MESSAGE_PROOF_LATEST:?MESSAGE_PROOF_LATEST names the Latest vector file}")

# Each pair's first Matrix file, then the pair, in the one place.
"$capsule/bin/capsule-configuration" "$state_place/capsule-configuration.signal" \
  "{ { $herdr $herdr_milliseconds } $latest }" || fail "the Capsule configuration"
"$codex/bin/codex-harness-configuration" "$state_place/codex-harness-matrix.signal" \
  "{ { $codex_socket $call_milliseconds } $CODEX_HOME/sessions $latest $follow_milliseconds }" \
  || fail "the Codex Harness configuration"
"$message/bin/message-configuration" "$state_place/message-matrix.signal" "{ [ $session ] }" \
  || fail "the Message configuration"
place="{ $session $runtime_place $state_place }"
"$capsule/bin/capsule-pair" "$place" >"$base/capsule.log" 2>&1 &
capsule_pid=$!
"$codex/bin/codex-harness-pair" "$place" >"$base/codex.log" 2>&1 &
codex_pid=$!
waits 200 socket_open "$runtime_place/capsule.sock" || fail "the Capsule socket did not open"
waits 200 socket_open "$runtime_place/codex-harness.sock" || fail "the Codex Harness socket did not open"
"$message/bin/message-pair" "$place" >"$base/message.log" 2>&1 &
message_pid=$!
waits 200 socket_open "$runtime_place/message.sock" || fail "the Message socket did not open"
say "one place: $(ls "$runtime_place" | tr '\n' ' ')"

"$codex/bin/codex-harness" Subscribe >"$base/subscribe.log" 2>&1 &
subscribe_pid=$!

codex_name='{ Proof Somatic.Code }'
claude_name='{ Proof Spiritual.Design }'
sender='{ Proof Spiritual.Higher }'
absent_name='{ Proof Somatic.Absent }'

say "== 1. Start a Codex session with Luna"
ask "$codex" codex-harness "Start.{ $codex_name Luna.Medium $directory }"
[[ $reply == Started.* ]] || fail "no Codex thread started"
codex_session=${reply#Started.}

say "== 2. Start a Claude pane through capsule"
ask "$capsule" capsule "Start.{ $session $claude_name Claude Haiku.Medium $directory None }"
[[ $reply == Started.* ]] || fail "no Claude pane started"
pane=${reply#Started.}
pane_id=$(sed -E 's/^\{ *[^ ]+ +(.*[^ ]) *\}$/\1/' <<<"$pane" | sed 's/«//g; s/»//g')
sleep "${MESSAGE_PROOF_SETTLE_SECONDS:-5}"

say "== 3. message List lists both names"
ask "$message" message List
[[ $reply == *"Proof Somatic.Code"* && $reply == *"Proof Spiritual.Design"* ]] || fail "List does not hold both names"

say "== 4. Send a Notice to the Codex thread"
ask "$message" message "Send.{ $sender $codex_name Notice.«The fix is landed. Answer with the one word: ready» }"
[[ $reply =~ ^Sent\.[A-Za-z0-9]{4}$ ]] || fail "the Send was not Sent with a four-character id"
notice_id=${reply#Sent.}
rested=
for _ in $(seq 1 "${CODEX_TURN_SECONDS:-180}"); do
  grep -q 'Flowing.Rested' "$base/subscribe.log" && { rested=yes; break; }
  sleep 1
done
say "Subscribe saw:"
sed 's/^/  /' "$base/subscribe.log"
rollout=$(grep -rl 'The fix is landed' "$CODEX_HOME/sessions" 2>/dev/null | head -n 1)
[[ -n $rollout ]] || fail "no Codex rollout holds the Notice"
say "the Codex rollout holds the Notice: $(basename "$rollout")"
say "the rollout's turn events: $(grep -o '"type":"task_[a-z_]*"' "$rollout" | sort | uniq -c | tr '\n' ' ')"
say "the Codex turn ended (Flowing.Rested): ${rested:-no}"
ask "$codex" codex-harness List

say "== 5. Send a Question of several lines to the Claude thread"
question=$'Which piece is next?\nFirst line two.\nLine three: \"quoted\".\n\nLine five after a blank line.'
ask "$message" message "Send.{ $sender $claude_name Question.«$question» }"
[[ $reply =~ ^Sent\.[A-Za-z0-9]{4}$ ]] || fail "the Question was not Sent with a four-character id"
sleep "${MESSAGE_PROOF_SETTLE_SECONDS:-5}"
say "the pane's screen, read from herdr:"
screen=$("$herdr" --session "$session" pane read "$pane_id")
printf '%s\n' "$screen" | grep -v '^[[:space:]]*$' | sed 's/^/  | /'
for line in 'Which piece is next?' 'First line two.' 'Line five after a blank line.' 'Question'; do
  [[ $screen == *"$line"* ]] || fail "the pane does not show: $line"
done
# One prompt: the Message's head is on one prompt line of the pane, the first
# line of the text once, and no later line of the text began a prompt of its
# own.
[[ $(grep -c '^[^A-Za-z]*Question\.{' <<<"$screen") -eq 1 ]] || fail "the Message's head is not shown once"
[[ $(grep -c 'Which piece is next?' <<<"$screen") -eq 1 ]] || fail "the first line is shown more than once"
if grep -q '^[^A-Za-z]*\(First line two\|Line three\|Line five\)' <<<"$screen" \
  && grep -q '❯ *\(First line two\|Line three\|Line five\)' <<<"$screen"; then
  fail "a later line of the text began a prompt of its own"
fi
say "the whole Message datom is shown in the pane as one prompt, its head and first line once"

say "== 6. A Send to a name not running"
ask "$message" message "Send.{ $sender $absent_name Notice.«Anybody there?» }"
[[ $reply == "Down.$absent_name" ]] || fail "the Send to a name not running was not Down"

say "== 7. A Result carrying a known id"
ask "$message" message "Send.{ $claude_name $codex_name Result.{ $notice_id «ready» } }"
[[ $reply == "Sent.$notice_id" ]] || fail "the Result was not Sent with the id it carries"

say "LIVE_MESSAGE_PROOF_OK"
