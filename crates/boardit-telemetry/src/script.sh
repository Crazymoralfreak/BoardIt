echo @model; tr -d '\0' < /proc/device-tree/model 2>/dev/null; echo
echo @os; ( . /etc/os-release 2>/dev/null; echo "$PRETTY_NAME" )
echo @kernel; uname -r
echo @arch; uname -m
echo @hostname; hostname
echo @uptime; cut -d' ' -f1 /proc/uptime
echo @temp; cat /sys/class/thermal/thermal_zone0/temp 2>/dev/null
echo @throttled; vcgencmd get_throttled 2>/dev/null
echo @freq; cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq 2>/dev/null
echo @ncpu; nproc
echo @load; cat /proc/loadavg
echo @stat1; head -1 /proc/stat; sleep 0.5
echo @stat2; head -1 /proc/stat
echo @mem; grep -E '^(MemTotal|MemAvailable|SwapTotal|SwapFree):' /proc/meminfo
echo @disk; df -kP / | tail -1
echo @wifi; grep wlan0 /proc/net/wireless
echo @ssid; nmcli -t -g GENERAL.CONNECTION dev show wlan0 2>/dev/null || iwgetid -r 2>/dev/null
echo @ip; hostname -I
echo @fan; cat /sys/devices/platform/cooling_fan/hwmon/*/fan1_input 2>/dev/null
echo @end
