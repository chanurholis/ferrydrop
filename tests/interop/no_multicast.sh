#!/usr/bin/env bash
# Checks that devices find each other in a network without multicast. iOS does not let apps use it
# without a permission from Apple, and some Wi-Fi networks block it.
#
# Usage: no_multicast.sh <ferrydrop program>
#
# It needs root, because it creates two small networks inside this computer.
set -euo pipefail

ferrydrop=$(realpath "$1")
folder=$(mktemp --directory)

clean_up() {
  ip netns pids left 2>/dev/null | xargs --no-run-if-empty kill || true
  ip netns pids right 2>/dev/null | xargs --no-run-if-empty kill || true
  ip netns delete left 2>/dev/null || true
  ip netns delete right 2>/dev/null || true
  rm --recursive --force "$folder"
}
trap clean_up EXIT

ip netns add left
ip netns add right
ip link add to-right netns left type veth peer name to-left netns right
ip -n left address add 10.53.0.1/24 dev to-right
ip -n right address add 10.53.0.2/24 dev to-left
for side in left right; do
  ip -n "$side" link set lo up
  ip netns exec "$side" iptables --append OUTPUT --destination 224.0.0.0/4 --jump DROP
  ip netns exec "$side" ip6tables --append OUTPUT --jump DROP
done
ip -n left link set to-right up
ip -n right link set to-left up

ip netns exec right "$ferrydrop" receive --yes --name Right --config-dir "$folder/right" --dir "$folder/inbox" &
sleep 2
found=$(ip netns exec left "$ferrydrop" list --wait 15 --name Left --config-dir "$folder/left")
echo "$found"
grep --quiet '^Right ' <<<"$found" || { echo "Failed: the other device was not found"; exit 1; }
echo "OK: found the other device without multicast"
