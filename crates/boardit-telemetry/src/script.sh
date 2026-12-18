echo @model; tr -d '\0' < /proc/device-tree/model 2>/dev/null; echo
echo @compatible; tr '\0' '\n' < /proc/device-tree/compatible 2>/dev/null
echo @cmds; for c in vcgencmd raspi-config rpi-eeprom-update rpicam-hello pinctrl gpioinfo tegrastats nvpmodel jetson_clocks docker wayvnc x11vnc tmux; do command -v $c >/dev/null 2>&1 && echo $c; done
echo @session; for c in labwc wayfire sway weston Xorg Xwayland gnome-shell kwin_x11 kwin_wayland; do pgrep -x $c >/dev/null 2>&1 && echo $c; done
echo @features; [ -e /sys/class/rtc/rtc0 ] && echo rtc; [ -d /sys/devices/platform/cooling_fan ] && echo pi5_fan; [ -d /proc/device-tree/hat ] && echo hat; ls /sys/bus/pci/devices 2>/dev/null | grep -q . && echo pcie
echo @os; ( . /etc/os-release 2>/dev/null; echo "$PRETTY_NAME" )
echo @kernel; uname -r
echo @arch; uname -m
echo @hostname; hostname
echo @uptime; cut -d' ' -f1 /proc/uptime
echo @temp; cat /sys/class/thermal/thermal_zone0/temp 2>/dev/null
echo @thermal; for z in /sys/class/thermal/thermal_zone*; do [ -r $z/temp ] && echo "$(cat $z/type 2>/dev/null) $(cat $z/temp 2>/dev/null)"; done
echo @throttled; vcgencmd get_throttled 2>/dev/null
echo @freq; cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq 2>/dev/null
echo @ncpu; nproc
echo @load; cat /proc/loadavg
echo @stat1; head -1 /proc/stat; sleep 0.5
echo @stat2; head -1 /proc/stat
echo @mem; grep -E '^(MemTotal|MemAvailable|SwapTotal|SwapFree):' /proc/meminfo
echo @disk; df -kP / | tail -1
echo @wifi; awk 'NR>2' /proc/net/wireless | head -1
w=$(awk 'NR>2{sub(":","",$1);print $1;exit}' /proc/net/wireless)
echo @ssid; [ -n "$w" ] && { nmcli -t -g GENERAL.CONNECTION dev show "$w" 2>/dev/null || iwgetid -r 2>/dev/null; }
echo @ip; hostname -I
echo @fan; cat /sys/devices/platform/cooling_fan/hwmon/*/fan1_input 2>/dev/null
echo @tegra; command -v tegrastats >/dev/null 2>&1 && timeout 3 tegrastats --interval 500 2>/dev/null | head -1
echo @nvp; command -v nvpmodel >/dev/null 2>&1 && nvpmodel -q 2>/dev/null | head -2
echo @end
