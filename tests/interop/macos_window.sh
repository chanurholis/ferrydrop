#!/usr/bin/env bash
# Closes the window of the installed app, opens it again like the Dock does, and quits like the menu does.
#
# Usage: macos_window.sh <ferrydrop program>
#
# It runs after installed_app.py, which sets the port of the app.
set -euo pipefail

ferrydrop=$1
app=/Applications/FerryDrop.app
port=53340
config=$(mktemp -d)

# Prints how many windows of the app are visible.
count_windows() {
  osascript -e 'tell application "System Events" to count windows of process "ferrydrop-app"'
}

# Waits until the app has this many windows.
expect_windows() {
  for _ in {1..20}; do
    if [ "$(count_windows)" = "$1" ]; then return; fi
    sleep 0.5
  done
  echo "Failed: the app has $(count_windows) windows instead of $1"
  exit 1
}

while pgrep -x ferrydrop-app > /dev/null; do sleep 0.5; done
open -a "$app"
for _ in {1..60}; do
  if nc -z 127.0.0.1 "$port"; then break; fi
  sleep 0.5
done
expect_windows 1

osascript -e 'tell application "System Events" to tell window 1 of process "ferrydrop-app"
  click (first button whose subrole is "AXCloseButton")
end tell'
expect_windows 0
open -a "$app"
expect_windows 1
echo "OK: the closed window opened again"

# The app does not trust this new sender, so it asks the user. Quitting must answer the sender.
"$ferrydrop" --config-dir "$config" --name Stranger --port 0 send --to "127.0.0.1:$port" README.md &
sender=$!
sleep 5
osascript -e 'quit app id "io.github.chanurholis.ferrydrop"'
code=0
wait "$sender" || code=$?
if [ "$code" != 3 ]; then
  echo "Failed: the sender ended with $code instead of 3, which means refused"
  exit 1
fi
echo "OK: the app answered the sender before it ended"
