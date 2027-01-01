#!/usr/bin/env bash
# Injected by the VM test harness only. No diagnostic service ships in the ISO.
set -Eeuo pipefail
report_failure() {
    echo "NOVA_LIVE_FAILED line=$1"
    systemctl --failed --no-pager
    ps -fu nova || true
    if [[ -f /home/nova/.local/state/nova-session.log ]]; then
        tail -60 /home/nova/.local/state/nova-session.log
    fi
    if [[ -c /dev/vcs1 ]]; then cat /dev/vcs1; echo; fi
    journalctl -b -u getty@tty1.service --no-pager -n 30
    systemctl poweroff --no-block
}
main_pid=$BASHPID
trap 'if [[ $BASHPID == "$main_pid" ]]; then report_failure "$LINENO"; fi' ERR
[[ -d /sys/firmware/efi ]]
case $(cat /etc/hostname) in
    nova-linux)
        source /etc/os-release
        [[ $NAME == nova-linux && $ID == nova-linux ]]
        ;;
    nova-live)
        [[ ${NOVA_EXPECT_WALLPAPER:-} != 1 ]]
        ;;
    *) false ;;
esac
[[ $(cat /proc/1/comm) == systemd ]]
systemctl is-active NetworkManager
nm-online -q -t 60
interface=$(ip -4 route show default | awk 'NR==1 {print $5}')
[[ -n $interface ]]
nmcli -g DHCP4.OPTION device show "$interface" | grep 'dhcp_server_identifier'
ip -4 -brief address show dev "$interface"
getent ahostsv4 archlinux.org
[[ $(id -u nova) == 1000 ]]
[[ $(passwd -S root | awk '{print $2}') == L ]]
for attempt in {1..40}; do
    session=$(loginctl show-user nova -p Display --value 2>/dev/null || true)
    if [[ -n $session && $(loginctl show-session "$session" -p TTY --value) == tty1 ]]; then
        break
    fi
    sleep 1
done
[[ -n $session ]]
loginctl show-session "$session" -p TTY -p Name -p Active -p User
[[ $(loginctl show-session "$session" -p TTY --value) == tty1 ]]
[[ $(loginctl show-session "$session" -p User --value) == 1000 ]]
[[ $(loginctl show-session "$session" -p Active --value) == yes ]]
[[ $(systemctl is-system-running --wait) == running ]]
[[ -z $(systemctl list-units --failed --no-legend --plain) ]]
if [[ ${NOVA_EXPECT_DESKTOP:-} == 1 ]]; then
    session_log=/home/nova/.local/state/nova-session.log
    for attempt in {1..60}; do
        if pgrep -u nova -x nova-compositor >/dev/null && pgrep -u nova -x foot >/dev/null \
            && grep -q '^nova-window-mapped$' "$session_log" 2>/dev/null; then
            if { [[ ${NOVA_EXPECT_LOCAL_CURSOR:-} != 1 ]] || grep -q '^nova-themed-cursor default$' "$session_log"; } \
                && { [[ ${NOVA_EXPECT_WALLPAPER:-} != 1 ]] || grep -q '^nova-wallpaper loaded$' "$session_log"; } \
                && { [[ ${NOVA_EXPECT_TWO_APPS:-} != 1 ]] || [[ $(grep -cx 'nova-window-mapped' "$session_log") -ge 2 ]]; }; then
                break
            fi
        fi
        sleep 1
    done
    pgrep -u nova -x nova-compositor
    pgrep -u nova -x foot
    grep -q '^nova-window-mapped$' "$session_log"
    if [[ ${NOVA_EXPECT_LOCAL_CURSOR:-} == 1 ]]; then
        [[ -f /usr/share/icons/NovaLocal/index.theme ]]
        grep '^nova-themed-cursor default$' "$session_log"
    fi
    if [[ ${NOVA_EXPECT_WALLPAPER:-} == 1 ]]; then
        [[ -f /usr/share/nova-linux/wallpaper.png ]]
        grep '^nova-wallpaper loaded$' "$session_log"
    fi
    if [[ ${NOVA_EXPECT_TWO_APPS:-} == 1 ]]; then
        pgrep -u nova -x galculator
        [[ $(grep -cx 'nova-window-mapped' "$session_log") -ge 2 ]]
    fi
    if [[ ${NOVA_EXPECT_GPU:-} == 1 ]]; then
        grep '^nova-renderer gles-gbm: ' "$session_log"
    fi
    echo NOVA_TERMINAL_READY
    for attempt in {1..60}; do
        [[ -f /home/nova/nova-proof ]] && break
        sleep 1
    done
    [[ $(cat /home/nova/nova-proof) == nova-terminal-ok ]]
    [[ $(stat -c %U /home/nova/nova-proof) == nova ]]
    echo NOVA_TERMINAL_OK
fi
echo "NOVA_LIVE_OK $(cat /proc/sys/kernel/random/boot_id)"
systemctl poweroff --no-block
